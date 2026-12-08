//! Canva Connect REST API: dataset, asset upload, page export and autofill (port of `canva-api.ts`).
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::oauth::get_access_token;
use crate::config;
use crate::fields::{AutofillValue, Dataset};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignUrls {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_url: Option<String>,
}

/// The design created by an autofill job.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedDesign {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urls: Option<DesignUrls>,
}

const JOB_TIMEOUT: Duration = Duration::from_secs(120);
const POLL_INTERVAL: Duration = Duration::from_millis(1500);
const MAX_RETRIES: u32 = 5;

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

enum Body {
    None,
    Json(Value),
    Upload { metadata: String, bytes: Vec<u8> },
}

/// Calls the REST API with the user's token: 401 refreshes the token once; rate limits, and temporary
/// server errors on read-only requests (job polling), are retried with Retry-After or exponential back-off.
async fn canva_fetch(method: reqwest::Method, path: &str, body: Body) -> anyhow::Result<Value> {
    let mut attempt = 0;
    let mut refreshed = false;
    loop {
        let token = get_access_token(refreshed).await?;
        let mut request = http().request(method.clone(), format!("{}{path}", config::CANVA_API_BASE)).bearer_auth(&token);
        request = match &body {
            Body::None => request,
            Body::Json(value) => request.json(value),
            Body::Upload { metadata, bytes } => request
                .header("Content-Type", "application/octet-stream")
                .header("Asset-Upload-Metadata", metadata)
                .body(bytes.clone()),
        };
        let res = request.send().await.with_context(|| format!("Không gọi được Canva API ({path})"))?;
        let status = res.status().as_u16();
        if status == 401 && !refreshed {
            refreshed = true;
            continue;
        }
        let retriable = status == 429 || ([500, 502, 503, 504].contains(&status) && method == reqwest::Method::GET);
        if retriable && attempt < MAX_RETRIES {
            let retry_after = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|s| *s > 0.0)
                .unwrap_or_else(|| f64::from(2u32.pow(attempt) * 2));
            tokio::time::sleep(Duration::from_secs_f64(retry_after)).await;
            attempt += 1;
            refreshed = false;
            continue;
        }
        let json: Value = res.json().await.unwrap_or_else(|_| json!({}));
        if !(200..300).contains(&status) {
            let reason = ["message", "code"]
                .iter()
                .find_map(|k| json.get(*k).filter(|v| !v.is_null()))
                .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                .unwrap_or_else(|| "không rõ".to_string());
            anyhow::bail!("Canva API lỗi {status} ({path}): {reason}");
        }
        return Ok(json);
    }
}

fn job_of(response: Value, path: &str) -> anyhow::Result<Value> {
    match response {
        Value::Object(mut map) => map.remove("job").ok_or_else(|| anyhow!("Canva API ({path}) không trả về job")),
        _ => Err(anyhow!("Canva API ({path}) không trả về job")),
    }
}

fn job_status(job: &Value) -> &str {
    job.get("status").and_then(Value::as_str).unwrap_or_default()
}

async fn poll_job(path: &str) -> anyhow::Result<Value> {
    let started = Instant::now();
    while started.elapsed() < JOB_TIMEOUT {
        let job = job_of(canva_fetch(reqwest::Method::GET, path, Body::None).await?, path)?;
        match job_status(&job) {
            "success" => return Ok(job),
            "failed" => {
                let error = job.get("error");
                let reason = ["message", "code"]
                    .iter()
                    .find_map(|k| error.and_then(|e| e.get(*k)).and_then(Value::as_str))
                    .unwrap_or("không rõ");
                anyhow::bail!("Canva xử lý thất bại: {reason}");
            }
            _ => tokio::time::sleep(POLL_INTERVAL).await,
        }
    }
    anyhow::bail!("Canva xử lý quá lâu (quá 2 phút). Hãy thử lại.")
}

/// Waits for a job created at `create_path` (answer of the POST) to finish, polling `{poll_base}/{id}`.
async fn finish_job(created: Value, create_path: &str, poll_base: &str) -> anyhow::Result<Value> {
    let job = job_of(created, create_path)?;
    if job_status(&job) == "success" {
        return Ok(job);
    }
    let id = job.get("id").and_then(Value::as_str).ok_or_else(|| anyhow!("Canva API ({create_path}) không trả về mã job"))?;
    poll_job(&format!("{poll_base}/{id}")).await
}

pub async fn get_design_dataset(design_id: &str) -> anyhow::Result<Dataset> {
    let path = format!("/designs/{}/dataset", urlencoding::encode(design_id));
    let json = canva_fetch(reqwest::Method::GET, &path, Body::None).await?;
    match json.get("dataset") {
        Some(dataset) if !dataset.is_null() => serde_json::from_value(dataset.clone()).context("Canva trả về dataset không đọc được"),
        _ => Ok(Dataset::default()),
    }
}

/// Upload metadata header: the asset name (at most 50 characters, default "photo.jpg"), base64-encoded.
pub fn upload_metadata(name: &str) -> String {
    let safe_name: String = name.chars().take(50).collect();
    let safe_name = if safe_name.is_empty() { "photo.jpg".to_string() } else { safe_name };
    json!({ "name_base64": STANDARD.encode(safe_name.as_bytes()) }).to_string()
}

/// Uploads an image to the user's Canva asset library and returns its asset ID.
pub async fn upload_asset(name: &str, bytes: Vec<u8>) -> anyhow::Result<String> {
    let created = canva_fetch(reqwest::Method::POST, "/asset-uploads", Body::Upload { metadata: upload_metadata(name), bytes }).await?;
    let done = finish_job(created, "/asset-uploads", "/asset-uploads").await?;
    done.pointer("/asset/id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Canva không trả về mã ảnh đã tải lên"))
}

/// Renders the given pages (1-based) to PNG at the given width; returns page -> image bytes.
pub async fn export_pages_png(design_id: &str, pages: &[u32], width: u32) -> anyhow::Result<BTreeMap<u32, Vec<u8>>> {
    let body = json!({ "design_id": design_id, "format": { "type": "png", "pages": pages, "width": width } });
    let created = canva_fetch(reqwest::Method::POST, "/exports", Body::Json(body)).await?;
    let done = finish_job(created, "/exports", "/exports").await?;
    let urls: Vec<&str> = done.get("urls").and_then(Value::as_array).map(|u| u.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let mut images = BTreeMap::new();
    for (url, page) in urls.into_iter().zip(pages) {
        let res = http().get(url).send().await.context("Không tải được ảnh trang Canva đã xuất")?;
        if res.status().is_success() {
            images.insert(*page, res.bytes().await.context("Tải ảnh trang Canva bị gián đoạn")?.to_vec());
        }
    }
    Ok(images)
}

/// Request body of an autofill job (title cut to 255 characters).
pub fn autofill_body(design_id: &str, title: &str, data: &BTreeMap<String, AutofillValue>) -> Value {
    let title: String = title.chars().take(255).collect();
    json!({ "type": "create_from_design", "design_id": design_id, "title": title, "data": data })
}

/// Creates a NEW design from a tagged source design. The source design is never modified.
pub async fn create_design_autofill(design_id: &str, title: &str, data: &BTreeMap<String, AutofillValue>) -> anyhow::Result<CreatedDesign> {
    let created = canva_fetch(reqwest::Method::POST, "/autofills", Body::Json(autofill_body(design_id, title, data))).await?;
    let done = finish_job(created, "/autofills", "/autofills").await?;
    let design = done.pointer("/result/design").cloned().ok_or_else(|| anyhow!("Canva không trả về thiết kế đã tạo"))?;
    serde_json::from_value(design).context("Canva trả về thiết kế không đọc được")
}
