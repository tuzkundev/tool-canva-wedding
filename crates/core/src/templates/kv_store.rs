//! Cloudflare Workers KV accessed through the Cloudflare REST API (no Worker). Generic string API;
//! without a token every call is a no-op so template maps simply stay on this machine.
use std::sync::OnceLock;

use anyhow::{Context, anyhow};
use serde::Deserialize;

use crate::config;

pub const CLOUDFLARE_API_BASE: &str = "https://api.cloudflare.com/client/v4";

/// One Workers KV namespace.
#[derive(Debug, Clone)]
pub struct KvStore {
    base: String,
    token: String,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct KeysPage {
    #[serde(default)]
    result: Vec<KeyEntry>,
    #[serde(default)]
    result_info: Option<ResultInfo>,
}

#[derive(Deserialize)]
struct KeyEntry {
    name: String,
}

#[derive(Deserialize)]
struct ResultInfo {
    #[serde(default)]
    cursor: Option<String>,
}

/// Namespace base URL: `{api}/accounts/{account}/storage/kv/namespaces/{namespace}`.
pub fn namespace_url(api_base: &str, account_id: &str, namespace_id: &str) -> String {
    format!("{api_base}/accounts/{account_id}/storage/kv/namespaces/{namespace_id}")
}

/// URL of one value; the key is percent-encoded (including `/`), as the API requires.
pub fn value_url(namespace_url: &str, key: &str) -> String {
    format!("{namespace_url}/values/{}", urlencoding::encode(key))
}

/// URL of one page of the key listing.
pub fn keys_url(namespace_url: &str, prefix: &str, cursor: Option<&str>) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("prefix", prefix);
    if let Some(cursor) = cursor.filter(|c| !c.is_empty()) {
        query.append_pair("cursor", cursor);
    }
    format!("{namespace_url}/keys?{}", query.finish())
}

impl KvStore {
    /// The app's namespace from the build-time configuration.
    pub fn from_config() -> Self {
        Self::new(
            namespace_url(CLOUDFLARE_API_BASE, config::CLOUDFLARE_ACCOUNT_ID, config::CLOUDFLARE_KV_NAMESPACE_ID),
            config::CLOUDFLARE_KV_TOKEN,
        )
    }

    /// A namespace at `namespace_url` (see [`namespace_url`]) using a bearer `token` (empty = disabled).
    pub fn new(namespace_url: impl Into<String>, token: impl Into<String>) -> Self {
        Self { base: namespace_url.into(), token: token.into(), http: reqwest::Client::new() }
    }

    pub fn is_enabled(&self) -> bool {
        !self.token.is_empty()
    }

    async fn send(&self, request: reqwest::RequestBuilder, what: &str) -> anyhow::Result<reqwest::Response> {
        request
            .bearer_auth(&self.token)
            .send()
            .await
            .with_context(|| format!("Không kết nối được Cloudflare KV ({what})"))
    }

    async fn fail(res: reqwest::Response, what: &str) -> anyhow::Error {
        let status = res.status().as_u16();
        let body: String = res.text().await.unwrap_or_default().chars().take(200).collect();
        anyhow!("Cloudflare KV lỗi {status} ({what}): {body}")
    }

    /// Value of `key`, or None when the key does not exist (or KV is disabled).
    pub async fn get(&self, key: &str) -> anyhow::Result<Option<String>> {
        if !self.is_enabled() {
            return Ok(None);
        }
        let res = self.send(self.http.get(value_url(&self.base, key)), key).await?;
        match res.status().as_u16() {
            404 => Ok(None),
            s if (200..300).contains(&s) => Ok(Some(res.text().await.context("Không đọc được dữ liệu Cloudflare KV")?)),
            _ => Err(Self::fail(res, key).await),
        }
    }

    /// Stores `value` under `key` (no-op when KV is disabled).
    pub async fn put(&self, key: &str, value: &str) -> anyhow::Result<()> {
        if !self.is_enabled() {
            return Ok(());
        }
        let request = self.http.put(value_url(&self.base, key)).header("Content-Type", "text/plain; charset=utf-8").body(value.to_string());
        let res = self.send(request, key).await?;
        if !res.status().is_success() {
            return Err(Self::fail(res, key).await);
        }
        Ok(())
    }

    /// Every key starting with `prefix` (all pages; empty when KV is disabled).
    pub async fn list(&self, prefix: &str) -> anyhow::Result<Vec<String>> {
        if !self.is_enabled() {
            return Ok(Vec::new());
        }
        let mut keys = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let res = self.send(self.http.get(keys_url(&self.base, prefix, cursor.as_deref())), "keys").await?;
            if !res.status().is_success() {
                return Err(Self::fail(res, "keys").await);
            }
            let page: KeysPage = res.json().await.context("Cloudflare KV trả về danh sách khóa không đọc được")?;
            let count = page.result.len();
            keys.extend(page.result.into_iter().map(|k| k.name));
            cursor = page.result_info.and_then(|info| info.cursor).filter(|c| !c.is_empty());
            if cursor.is_none() || count == 0 {
                return Ok(keys);
            }
        }
    }
}

fn store() -> &'static KvStore {
    static STORE: OnceLock<KvStore> = OnceLock::new();
    STORE.get_or_init(KvStore::from_config)
}

/// True when a Cloudflare KV token is configured, i.e. template maps are shared across machines.
pub fn is_enabled() -> bool {
    store().is_enabled()
}

pub async fn get(key: &str) -> anyhow::Result<Option<String>> {
    store().get(key).await
}

pub async fn put(key: &str, value: &str) -> anyhow::Result<()> {
    store().put(key, value).await
}

pub async fn list(prefix: &str) -> anyhow::Result<Vec<String>> {
    store().list(prefix).await
}
