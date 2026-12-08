//! Storage of template maps: Cloudflare Workers KV first (key `template:<designId>`, value = map JSON),
//! so a map approved on one machine is used by every machine, with a write-through local cache
//! (`<templates_dir>/<designId>.json`). When KV is disabled or fails, the local cache is used and
//! [`sharing_status`] tells the UI that sharing is off.
//!
//! First use: maps of the former web app (`.data/templates` of the repository) are copied into the
//! local cache when missing, and when KV is enabled but still empty every local map is uploaded once.
//! Local files are never deleted.
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};

use anyhow::Context;
use futures::StreamExt;
use regex::Regex;

use super::kv_store::KvStore;
use super::map::{TemplateMap, loose_text};
use crate::config;

pub const KV_PREFIX: &str = "template:";
/// Template maps of the former web app, relative to this crate.
pub const LEGACY_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.data/templates");
const PARALLEL_KV_READS: usize = 8;

static SAFE_DESIGN_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{6,40}$").expect("valid regex"));

/// Whether approved maps are shared with the other machines right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingStatus {
    /// Maps are read from and written to Cloudflare KV.
    Shared,
    /// No Cloudflare KV token in this build: maps stay on this machine.
    LocalOnly,
    /// KV is configured but the last call failed (message in Vietnamese); the local cache was used.
    Error(String),
}

pub fn is_valid_design_id(id: &str) -> bool {
    SAFE_DESIGN_ID.is_match(id)
}

pub fn kv_key(design_id: &str) -> String {
    format!("{KV_PREFIX}{design_id}")
}

/// ISO timestamp in the format of JavaScript `Date.toISOString()`.
pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Map JSON belonging to `design_id`, or None when unreadable or for another template.
fn parse_map(json: &str, design_id: &str) -> Option<TemplateMap> {
    serde_json::from_str::<TemplateMap>(json).ok().filter(|m| m.design_id == design_id)
}

/// Sorted like the former `localeCompare(…, 'vi')`: accents and case only break ties.
fn by_title(a: &TemplateMap, b: &TemplateMap) -> Ordering {
    loose_text(&a.title).cmp(&loose_text(&b.title)).then_with(|| a.title.cmp(&b.title)).then_with(|| a.design_id.cmp(&b.design_id))
}

pub struct TemplateStore {
    kv: KvStore,
    local_dir: PathBuf,
    legacy_dirs: Vec<PathBuf>,
    status: Mutex<SharingStatus>,
    prepared: tokio::sync::OnceCell<()>,
}

impl TemplateStore {
    /// A store using `kv` (a disabled KvStore = local only), caching in `local_dir` and importing
    /// maps found in `legacy_dirs` on first use.
    pub fn new(kv: KvStore, local_dir: PathBuf, legacy_dirs: Vec<PathBuf>) -> Self {
        let status = if kv.is_enabled() { SharingStatus::Shared } else { SharingStatus::LocalOnly };
        Self { kv, local_dir, legacy_dirs, status: Mutex::new(status), prepared: tokio::sync::OnceCell::new() }
    }

    /// The app's store: configured KV namespace, data-dir cache, former web app folder.
    pub fn from_config() -> Self {
        Self::new(KvStore::from_config(), config::templates_dir(), vec![PathBuf::from(LEGACY_DIR)])
    }

    pub fn sharing_status(&self) -> SharingStatus {
        self.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn set_status(&self, status: SharingStatus) {
        *self.status.lock().unwrap_or_else(|p| p.into_inner()) = status;
    }

    /// Records the outcome of a KV call and returns its value, or None (status Error) when it failed.
    fn track<T>(&self, result: anyhow::Result<T>) -> Option<T> {
        match result {
            Ok(value) => {
                self.set_status(SharingStatus::Shared);
                Some(value)
            }
            Err(error) => {
                self.set_status(SharingStatus::Error(format!("{error:#}")));
                None
            }
        }
    }

    fn local_path(&self, design_id: &str) -> PathBuf {
        self.local_dir.join(format!("{design_id}.json"))
    }

    async fn read_local(&self, design_id: &str) -> Option<TemplateMap> {
        let text = tokio::fs::read_to_string(self.local_path(design_id)).await.ok()?;
        parse_map(&text, design_id)
    }

    async fn write_local(&self, map: &TemplateMap) -> anyhow::Result<()> {
        tokio::fs::create_dir_all(&self.local_dir)
            .await
            .with_context(|| format!("Không tạo được thư mục {}", self.local_dir.display()))?;
        let json = serde_json::to_string_pretty(map).context("Không ghi được bản đồ mẫu")?;
        let path = self.local_path(&map.design_id);
        let tmp = path.with_extension("json.tmp");
        tokio::fs::write(&tmp, json).await.with_context(|| format!("Không lưu được {}", tmp.display()))?;
        tokio::fs::rename(&tmp, &path).await.with_context(|| format!("Không lưu được {}", path.display()))
    }

    /// Every readable map in `dir` (missing folder = none).
    async fn read_dir_maps(dir: &Path) -> Vec<TemplateMap> {
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else { return Vec::new() };
        let mut maps = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".json").filter(|id| is_valid_design_id(id)) else { continue };
            if let Ok(text) = tokio::fs::read_to_string(entry.path()).await {
                maps.extend(parse_map(&text, id));
            }
        }
        maps
    }

    async fn put_kv(&self, map: &TemplateMap) -> anyhow::Result<()> {
        let json = serde_json::to_string(map).context("Không ghi được bản đồ mẫu")?;
        self.kv.put(&kv_key(&map.design_id), &json).await
    }

    /// One-time preparation: import legacy maps into the cache, then seed an empty KV namespace.
    async fn prepare(&self) {
        let _ = self
            .prepared
            .get_or_try_init(|| async {
                for dir in &self.legacy_dirs {
                    for map in Self::read_dir_maps(dir).await {
                        if self.read_local(&map.design_id).await.is_none() {
                            self.write_local(&map).await?;
                        }
                    }
                }
                if !self.kv.is_enabled() {
                    return Ok(());
                }
                let keys = self.kv.list(KV_PREFIX).await;
                let Some(keys) = self.track(keys) else { anyhow::bail!("kv unavailable") };
                if keys.is_empty() {
                    for map in Self::read_dir_maps(&self.local_dir).await {
                        let uploaded = self.put_kv(&map).await;
                        if self.track(uploaded).is_none() {
                            anyhow::bail!("kv upload failed"); // retried on next use
                        }
                    }
                }
                anyhow::Ok(())
            })
            .await;
    }

    /// The map of a template, or None when there is none. KV wins over the local cache; a map that only
    /// exists locally (saved while KV was unreachable) is uploaded so other machines get it.
    pub async fn load(&self, design_id: &str) -> anyhow::Result<Option<TemplateMap>> {
        if !is_valid_design_id(design_id) {
            anyhow::bail!("Mã template không hợp lệ.");
        }
        self.prepare().await;
        let local = self.read_local(design_id).await;
        if !self.kv.is_enabled() {
            return Ok(local);
        }
        let remote = self.kv.get(&kv_key(design_id)).await;
        match self.track(remote) {
            Some(Some(json)) => match parse_map(&json, design_id) {
                Some(map) => {
                    if local.as_ref() != Some(&map) {
                        let _ = self.write_local(&map).await; // cache only; KV holds the map
                    }
                    Ok(Some(map))
                }
                None => Ok(local),
            },
            Some(None) => {
                if let Some(map) = &local {
                    let uploaded = self.put_kv(map).await;
                    self.track(uploaded);
                }
                Ok(local)
            }
            None => Ok(local),
        }
    }

    /// Saves a map (stamping `updated_at`) to the local cache, then to KV when sharing is on. A KV failure
    /// does not fail the save: the map stays local and [`Self::sharing_status`] reports the error.
    pub async fn save(&self, map: &mut TemplateMap) -> anyhow::Result<()> {
        if !is_valid_design_id(&map.design_id) {
            anyhow::bail!("Mã template không hợp lệ.");
        }
        self.prepare().await;
        map.updated_at = now_iso();
        self.write_local(map).await?;
        if self.kv.is_enabled() {
            let uploaded = self.put_kv(map).await;
            self.track(uploaded);
        }
        Ok(())
    }

    /// Every known map (KV plus maps only cached on this machine), sorted by title.
    pub async fn list(&self) -> anyhow::Result<Vec<TemplateMap>> {
        self.prepare().await;
        let mut maps: BTreeMap<String, TemplateMap> = Self::read_dir_maps(&self.local_dir).await.into_iter().map(|m| (m.design_id.clone(), m)).collect();
        if self.kv.is_enabled() {
            let keys = self.kv.list(KV_PREFIX).await;
            if let Some(keys) = self.track(keys) {
                let ids: Vec<String> = keys.iter().filter_map(|k| k.strip_prefix(KV_PREFIX)).filter(|id| is_valid_design_id(id)).map(str::to_string).collect();
                let fetched: Vec<(String, anyhow::Result<Option<String>>)> = futures::stream::iter(ids)
                    .map(|id| async move {
                        let value = self.kv.get(&kv_key(&id)).await;
                        (id, value)
                    })
                    .buffer_unordered(PARALLEL_KV_READS)
                    .collect()
                    .await;
                let mut failure = None;
                for (id, value) in fetched {
                    let json = match value {
                        Ok(Some(json)) => json,
                        Ok(None) => continue,
                        Err(error) => {
                            failure.get_or_insert(error);
                            continue;
                        }
                    };
                    if let Some(map) = parse_map(&json, &id) {
                        if maps.get(&id) != Some(&map) {
                            let _ = self.write_local(&map).await;
                        }
                        maps.insert(id, map);
                    }
                }
                if let Some(error) = failure {
                    self.track::<()>(Err(error));
                }
            }
        }
        let mut list: Vec<TemplateMap> = maps.into_values().collect();
        list.sort_by(by_title);
        Ok(list)
    }
}

pub fn store() -> &'static TemplateStore {
    static STORE: OnceLock<TemplateStore> = OnceLock::new();
    STORE.get_or_init(TemplateStore::from_config)
}

/// Whether template maps are shared across machines right now (for the UI).
pub fn sharing_status() -> SharingStatus {
    store().sharing_status()
}

pub async fn load_template_map(design_id: &str) -> anyhow::Result<Option<TemplateMap>> {
    store().load(design_id).await
}

pub async fn save_template_map(map: &mut TemplateMap) -> anyhow::Result<()> {
    store().save(map).await
}

pub async fn list_template_maps() -> anyhow::Result<Vec<TemplateMap>> {
    store().list().await
}
