//! Downloads customer photos from a publicly shared Google Drive folder or file link with an API key.
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, anyhow};
use futures::{StreamExt, TryStreamExt};
use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveLinkKind {
    Folder,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveLink {
    pub kind: DriveLinkKind,
    pub id: String,
    pub resource_key: Option<String>,
}

/// Reference to the original Drive file, so the full-size image can be fetched later for upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveFileRef {
    pub id: String,
    #[serde(rename = "resourceKey", default, skip_serializing_if = "Option::is_none")]
    pub resource_key: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedPhoto {
    pub path: PathBuf,
    pub original_name: String,
    pub drive_ref: Option<DriveFileRef>,
}

#[derive(Debug, Clone, Deserialize)]
struct DriveFile {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(rename = "mimeType", default)]
    mime_type: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(rename = "resourceKey", default)]
    resource_key: Option<String>,
    #[serde(rename = "thumbnailLink", default)]
    thumbnail_link: Option<String>,
}

#[derive(Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<DriveFile>,
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
}

/// Preview size used for analysis and review. 3000px matches the size uploaded to Canva when the original is unavailable.
const PREVIEW_SIZE: u32 = 3000;
pub const DRIVE_API: &str = "https://www.googleapis.com/drive/v3/files";
pub const DRIVE_DOWNLOAD: &str = "https://drive.usercontent.google.com/download";
pub const MAX_PHOTOS: usize = 100;
const MAX_BYTES: u64 = 40 * 1024 * 1024;
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const MAX_FOLDER_DEPTH: usize = 3;
const PARALLEL_DOWNLOADS: usize = 4;

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

pub fn parse_drive_link(url: &str) -> Option<DriveLink> {
    static DRIVE: OnceLock<Regex> = OnceLock::new();
    static KEY: OnceLock<Regex> = OnceLock::new();
    static FOLDER: OnceLock<Regex> = OnceLock::new();
    static FILE: OnceLock<Regex> = OnceLock::new();
    static ID: OnceLock<Regex> = OnceLock::new();
    if !regex(&DRIVE, r"drive\.google\.com").is_match(url) {
        return None;
    }
    let capture = |re: &Regex| re.captures(url).map(|c| c[1].to_string());
    let resource_key = capture(regex(&KEY, r"(?i)[?&]resourcekey=([^&#\s]+)"));
    if let Some(id) = capture(regex(&FOLDER, r"/folders/([A-Za-z0-9_-]+)")) {
        return Some(DriveLink { kind: DriveLinkKind::Folder, id, resource_key });
    }
    let file = capture(regex(&FILE, r"/file/d/([A-Za-z0-9_-]+)")).or_else(|| capture(regex(&ID, r"[?&]id=([A-Za-z0-9_-]+)")));
    file.map(|id| DriveLink { kind: DriveLinkKind::File, id, resource_key })
}

/// Drive's thumbnail link asking for the [`PREVIEW_SIZE`] variant.
pub fn preview_url(thumbnail_link: &str) -> String {
    static SIZE: OnceLock<Regex> = OnceLock::new();
    regex(&SIZE, r"(?i)=s\d+(-[a-z0-9-]+)?$").replace(thumbnail_link, format!("=s{PREVIEW_SIZE}").as_str()).into_owned()
}

/// Lower-case extension with its dot, taken from the file name, else from the MIME type, else ".jpg".
fn extension_of(name: &str, mime_type: Option<&str>) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => format!(".{}", mime_type.and_then(|m| m.split('/').nth(1)).unwrap_or("jpg")).to_lowercase(),
    }
}

/// Compares names like Drive shows them to Vietnamese users: accents and case are secondary,
/// digit runs compare by value ("IMG_2" < "IMG_10").
pub fn compare_names(a: &str, b: &str) -> Ordering {
    fn fold(s: &str) -> Vec<char> {
        s.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).map(|c| if c == 'đ' { 'd' } else { c }).collect()
    }
    fn natural(a: &[char], b: &[char]) -> Ordering {
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
                let (si, sj) = (i, j);
                while i < a.len() && a[i].is_ascii_digit() {
                    i += 1;
                }
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                let na: String = a[si..i].iter().collect::<String>().trim_start_matches('0').to_string();
                let nb: String = b[sj..j].iter().collect::<String>().trim_start_matches('0').to_string();
                let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
                if ord != Ordering::Equal {
                    return ord;
                }
            } else {
                let ord = a[i].cmp(&b[j]);
                if ord != Ordering::Equal {
                    return ord;
                }
                i += 1;
                j += 1;
            }
        }
        (a.len() - i).cmp(&(b.len() - j))
    }
    natural(&fold(a), &fold(b)).then_with(|| a.cmp(b))
}

fn resource_keys(id: &str, resource_key: Option<&str>) -> Option<String> {
    resource_key.map(|key| format!("{id}/{key}"))
}

/// Google Drive client; [`DriveClient::from_config`] talks to Google with the configured API key.
#[derive(Debug, Clone)]
pub struct DriveClient {
    api: String,
    download: String,
    api_key: String,
    http: reqwest::Client,
}

impl DriveClient {
    pub fn from_config() -> Self {
        Self::new(DRIVE_API, DRIVE_DOWNLOAD, config::drive_api_key())
    }

    /// Client for the Drive v3 `files` endpoint at `api` and the public download endpoint at `download`.
    pub fn new(api: impl Into<String>, download: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self { api: api.into(), download: download.into(), api_key: api_key.into(), http: reqwest::Client::new() }
    }

    fn url(&self, base: &str, params: &[(&str, &str)]) -> String {
        let query = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(params).finish();
        format!("{base}?{query}")
    }

    async fn drive_fetch(&self, url: &str, resource_keys: Option<String>) -> anyhow::Result<reqwest::Response> {
        let mut request = self.http.get(url);
        if let Some(keys) = resource_keys {
            request = request.header("X-Goog-Drive-Resource-Keys", keys);
        }
        let res = request.send().await.context("Không kết nối được Google Drive")?;
        if res.status().is_success() {
            return Ok(res);
        }
        let status = res.status();
        let body: serde_json::Value = res.json().await.unwrap_or_default();
        let reason = body
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.canonical_reason().unwrap_or_default().to_string());
        match status.as_u16() {
            403 => Err(anyhow!(
                "Google Drive từ chối ({reason}). Kiểm tra: Drive API đã bật cho API key chưa, và thư mục ảnh đã chia sẻ \"Bất kỳ ai có đường liên kết\" chưa."
            )),
            404 => Err(anyhow!("Không tìm thấy thư mục/ảnh trên Google Drive, hoặc chưa được chia sẻ công khai.")),
            s => Err(anyhow!("Google Drive lỗi {s}: {reason}")),
        }
    }

    /// Lists direct children of one folder that are images or sub-folders (all pages).
    async fn list_children(&self, folder_id: &str, resource_key: Option<&str>) -> anyhow::Result<Vec<DriveFile>> {
        let q = format!("'{folder_id}' in parents and trashed = false and (mimeType contains 'image/' or mimeType = '{FOLDER_MIME}')");
        let mut children = Vec::new();
        let mut page_token = String::new();
        loop {
            let mut params = vec![
                ("q", q.as_str()),
                ("fields", "nextPageToken, files(id, name, mimeType, size, resourceKey, thumbnailLink)"),
                ("pageSize", "200"),
                ("orderBy", "name"),
                ("supportsAllDrives", "true"),
                ("includeItemsFromAllDrives", "true"),
                ("key", self.api_key.as_str()),
            ];
            if !page_token.is_empty() {
                params.push(("pageToken", page_token.as_str()));
            }
            let url = self.url(&self.api, &params);
            let list: FileList = self
                .drive_fetch(&url, resource_keys(folder_id, resource_key))
                .await?
                .json()
                .await
                .context("Google Drive trả về danh sách không đọc được")?;
            children.extend(list.files);
            page_token = list.next_page_token.unwrap_or_default();
            if page_token.is_empty() {
                return Ok(children);
            }
        }
    }

    /// Collects images from a folder and its sub-folders (up to MAX_FOLDER_DEPTH levels), breadth-first.
    /// Images in sub-folders get the folder path in their name ("Áo dài/IMG_1.jpg") so photos of one
    /// sub-folder stay together when sorted.
    async fn list_folder_images(&self, link: &DriveLink) -> anyhow::Result<Vec<DriveFile>> {
        struct Folder {
            id: String,
            resource_key: Option<String>,
            prefix: String,
        }
        let mut images = Vec::new();
        let mut visited = HashSet::new();
        let mut level = vec![Folder { id: link.id.clone(), resource_key: link.resource_key.clone(), prefix: String::new() }];
        let mut depth = 0;
        while depth <= MAX_FOLDER_DEPTH && !level.is_empty() && images.len() < MAX_PHOTOS {
            let mut next_level = Vec::new();
            for folder in &level {
                if !visited.insert(folder.id.clone()) {
                    continue;
                }
                for child in self.list_children(&folder.id, folder.resource_key.as_deref()).await? {
                    if child.mime_type == FOLDER_MIME {
                        next_level.push(Folder { prefix: format!("{}{}/", folder.prefix, child.name), id: child.id, resource_key: child.resource_key });
                    } else {
                        images.push(DriveFile { name: format!("{}{}", folder.prefix, child.name), ..child });
                    }
                }
                if images.len() >= MAX_PHOTOS {
                    break;
                }
            }
            level = next_level;
            depth += 1;
        }
        images.truncate(MAX_PHOTOS);
        Ok(images)
    }

    async fn get_file_meta(&self, link: &DriveLink) -> anyhow::Result<DriveFile> {
        let params = [("fields", "id, name, mimeType, size, resourceKey, thumbnailLink"), ("supportsAllDrives", "true"), ("key", self.api_key.as_str())];
        let url = self.url(&format!("{}/{}", self.api, link.id), &params);
        self.drive_fetch(&url, resource_keys(&link.id, link.resource_key.as_deref()))
            .await?
            .json()
            .await
            .context("Google Drive trả về thông tin ảnh không đọc được")
    }

    /// Downloads a public file's bytes. The public download endpoint is tried first because Google's
    /// anti-bot check sometimes answers the API's alt=media download with a 403 "Sorry..." page on some
    /// networks; the documented alt=media download is the fallback.
    async fn fetch_file_bytes(&self, id: &str, resource_key: Option<&str>) -> anyhow::Result<Vec<u8>> {
        let mut public_params = vec![("id", id), ("export", "download"), ("confirm", "t")];
        if let Some(key) = resource_key {
            public_params.push(("resourcekey", key));
        }
        if let Ok(res) = self.http.get(self.url(&self.download, &public_params)).send().await {
            let is_html = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().contains("text/html");
            if res.status().is_success() && !is_html {
                if let Ok(bytes) = res.bytes().await {
                    return Ok(bytes.to_vec());
                }
            }
        }
        let params = [("alt", "media"), ("supportsAllDrives", "true"), ("key", self.api_key.as_str())];
        let url = self.url(&format!("{}/{id}", self.api), &params);
        let res = self.drive_fetch(&url, resource_keys(id, resource_key)).await?;
        Ok(res.bytes().await.context("Tải ảnh từ Google Drive bị gián đoạn")?.to_vec())
    }

    /// Drive's resized JPEG preview (~0.3 MB instead of ~12 MB originals), or None when unavailable.
    async fn fetch_preview(&self, file: &DriveFile) -> Option<Vec<u8>> {
        let res = self.http.get(preview_url(file.thumbnail_link.as_deref()?)).send().await.ok()?;
        let is_image = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().starts_with("image/");
        if !res.status().is_success() || !is_image {
            return None;
        }
        res.bytes().await.ok().map(|b| b.to_vec())
    }

    /// Saves a fast preview for analysis; falls back to the full original when Drive has no preview.
    async fn download_for_analysis(&self, file: DriveFile, dest_dir: &Path) -> anyhow::Result<DownloadedPhoto> {
        let drive_ref = DriveFileRef { id: file.id.clone(), resource_key: file.resource_key.clone(), name: file.name.clone() };
        let (target, bytes) = match self.fetch_preview(&file).await {
            Some(preview) => (dest_dir.join(format!("drive-{}.jpg", uuid::Uuid::new_v4())), preview),
            None => {
                let size: u64 = file.size.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
                if size > MAX_BYTES {
                    anyhow::bail!("Ảnh \"{}\" trên Drive lớn hơn 40 MB.", file.name);
                }
                let target = dest_dir.join(format!("drive-{}{}", uuid::Uuid::new_v4(), extension_of(&file.name, Some(&file.mime_type))));
                (target, self.fetch_file_bytes(&file.id, file.resource_key.as_deref()).await?)
            }
        };
        tokio::fs::write(&target, bytes).await.with_context(|| format!("Không lưu được ảnh {}", target.display()))?;
        Ok(DownloadedPhoto { path: target, original_name: file.name, drive_ref: Some(drive_ref) })
    }

    /// Downloads the full-size original of a Drive photo into `dest_dir` and returns its path (used when filling).
    pub async fn download_original(&self, drive_ref: &DriveFileRef, dest_dir: &Path) -> anyhow::Result<PathBuf> {
        let target = dest_dir.join(format!("drive-original-{}{}", uuid::Uuid::new_v4(), extension_of(&drive_ref.name, None)));
        let bytes = self.fetch_file_bytes(&drive_ref.id, drive_ref.resource_key.as_deref()).await?;
        tokio::fs::write(&target, bytes).await.with_context(|| format!("Không lưu được ảnh {}", target.display()))?;
        Ok(target)
    }

    /// Downloads previews of all images behind the given Drive links into `dest_dir` (folders include their
    /// sub-folders), sorted by name. Each result keeps a drive_ref so the original can be fetched when used.
    pub async fn download_photos(&self, urls: &[String], dest_dir: &Path) -> anyhow::Result<Vec<DownloadedPhoto>> {
        let links: Vec<DriveLink> = urls.iter().filter_map(|u| parse_drive_link(u)).collect();
        if links.is_empty() {
            return Ok(Vec::new());
        }
        if self.api_key.is_empty() {
            anyhow::bail!("Chưa có GOOGLE_DRIVE_API_KEY (hoặc GEMINI_API_KEY) trong .env để tải ảnh từ Google Drive.");
        }
        let mut files = Vec::new();
        for link in &links {
            match link.kind {
                DriveLinkKind::Folder => files.extend(self.list_folder_images(link).await?),
                DriveLinkKind::File => files.push(DriveFile { resource_key: link.resource_key.clone(), ..self.get_file_meta(link).await? }),
            }
        }
        let images: Vec<DriveFile> = files.into_iter().filter(|f| f.mime_type.starts_with("image/")).take(MAX_PHOTOS).collect();
        if images.is_empty() {
            anyhow::bail!("Link Google Drive của khách không có ảnh nào.");
        }
        let mut downloaded: Vec<DownloadedPhoto> = futures::stream::iter(images)
            .map(|file| self.download_for_analysis(file, dest_dir))
            .buffer_unordered(PARALLEL_DOWNLOADS)
            .try_collect()
            .await?;
        // Keep Drive's name order so photo numbering matches what the customer sees.
        downloaded.sort_by(|a, b| compare_names(&a.original_name, &b.original_name));
        Ok(downloaded)
    }
}

/// See [`DriveClient::download_photos`]; uses the configured API key.
pub async fn download_drive_photos(urls: &[String], dest_dir: &Path) -> anyhow::Result<Vec<DownloadedPhoto>> {
    DriveClient::from_config().download_photos(urls, dest_dir).await
}

/// See [`DriveClient::download_original`]; uses the configured API key.
pub async fn download_drive_original(drive_ref: &DriveFileRef, dest_dir: &Path) -> anyhow::Result<PathBuf> {
    DriveClient::from_config().download_original(drive_ref, dest_dir).await
}
