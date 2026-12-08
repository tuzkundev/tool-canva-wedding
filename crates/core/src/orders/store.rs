//! One folder per order under [`config::orders_dir`]: `order.json` plus the prepared photos
//! (`p{n}-thumb.jpg`, `p{n}-full.jpg`). Folders older than seven days are removed by [`cleanup_old_orders`].
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use anyhow::{Context, anyhow};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::config;
use crate::forms::drive::DriveFileRef;
use crate::photos::Orientation;
use crate::photos::slot_assignment::{ImageSlot, SlotAssignmentResult};
use crate::photos::tone::Tone;
use crate::photos::tone_assignment::ToneAssignmentResult;
use crate::templates::checks::MapStatus;
use crate::templates::fill_from_map::SideValues;

pub const ORDER_RETENTION_DAYS: u64 = 7;

static SAFE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-f0-9-]{36}$").expect("valid regex"));
static SAFE_PHOTO_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^p[0-9]+$").expect("valid regex"));

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderPhoto {
    pub id: String,
    pub original_name: String,
    pub orientation: Orientation,
    /// Colour tone measured from the thumbnail (no-label mode uses it to match sample photos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    pub theme: String,
    pub quality: i32,
    pub order: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canva_asset_id: Option<String>,
    /// Set for photos downloaded from Google Drive; the full-size original is fetched from it when filling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_ref: Option<DriveFileRef>,
}

/// "autofill": template has Data field labels; "edit": no labels, filled through the Canva MCP server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderMode {
    #[default]
    Autofill,
    Edit,
}

/// Where the photos came from: picked by the user, downloaded from Google Drive, or none at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhotoSource {
    Upload,
    Drive,
    None,
}

/// Photo placement of an order (slot assignment, plus tone mismatches in tone mode).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderAssignment {
    pub assignments: BTreeMap<String, String>,
    #[serde(default)]
    pub unused: Vec<String>,
    #[serde(default)]
    pub empty_slots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_mismatch: Option<BTreeMap<String, String>>,
}

impl From<SlotAssignmentResult> for OrderAssignment {
    fn from(r: SlotAssignmentResult) -> Self {
        Self { assignments: r.assignments, unused: r.unused, empty_slots: r.empty_slots, tone_mismatch: None }
    }
}

impl From<ToneAssignmentResult> for OrderAssignment {
    fn from(r: ToneAssignmentResult) -> Self {
        Self { assignments: r.assignments, unused: r.unused, empty_slots: r.empty_slots, tone_mismatch: Some(r.tone_mismatch) }
    }
}

/// The saved state of one order, in the same JSON shape as the former web app's `order.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub id: String,
    pub created_at: String,
    pub design_id: String,
    #[serde(default)]
    pub mode: OrderMode,
    /// No-label mode: element ID -> "Trang n: sample text", shown as the field name in the review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_labels: Option<BTreeMap<String, String>>,
    /// No-label mode: photo slot -> element IDs that show the same sample photo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_elements: Option<BTreeMap<String, Vec<String>>>,
    /// No-label mode: tone of each slot's sample photo as rendered on the page (null = not measured).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_tones: Option<BTreeMap<String, Option<Tone>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_title: Option<String>,
    /// No-label mode: whether the text came from an approved template map, or why not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_map: Option<MapStatus>,
    pub text_fields: Vec<String>,
    pub image_slots: Vec<ImageSlot>,
    pub warnings: Vec<String>,
    pub photos: Vec<OrderPhoto>,
    pub copies: Vec<SideValues>,
    pub unmatched: Vec<String>,
    /// Problems found in the customer's content, e.g. a lunar date that does not match the solar date.
    #[serde(default)]
    pub content_checks: Vec<String>,
    /// Photo links the customer shared (Google Drive / Photos) for the user to download.
    #[serde(default)]
    pub photo_links: Vec<String>,
    pub photo_source: PhotoSource,
    pub assignment: OrderAssignment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoKind {
    Thumb,
    Full,
}

pub fn is_valid_order_id(id: &str) -> bool {
    SAFE_ID.is_match(id)
}

pub fn order_dir(id: &str) -> PathBuf {
    config::orders_dir().join(id)
}

/// Creates the folder of a new order and returns its ID.
pub async fn create_order_dir() -> anyhow::Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let dir = order_dir(&id);
    tokio::fs::create_dir_all(&dir).await.with_context(|| format!("Không tạo được thư mục đơn {}", dir.display()))?;
    Ok(id)
}

pub async fn save_order(order: &Order) -> anyhow::Result<()> {
    if !is_valid_order_id(&order.id) {
        anyhow::bail!("Mã đơn không hợp lệ.");
    }
    let path = order_dir(&order.id).join("order.json");
    let json = serde_json::to_string_pretty(order).context("Không ghi được dữ liệu đơn")?;
    tokio::fs::write(&path, json).await.with_context(|| format!("Không lưu được đơn {}", path.display()))
}

pub async fn load_order(id: &str) -> anyhow::Result<Order> {
    if !is_valid_order_id(id) {
        anyhow::bail!("Mã đơn không hợp lệ.");
    }
    let not_found = || anyhow!("Không tìm thấy đơn này (có thể đã bị dọn sau 7 ngày). Hãy tạo lại.");
    let text = tokio::fs::read_to_string(order_dir(id).join("order.json")).await.map_err(|_| not_found())?;
    serde_json::from_str(&text).map_err(|_| not_found())
}

pub fn photo_path(order_id: &str, photo_id: &str, kind: PhotoKind) -> anyhow::Result<PathBuf> {
    if !is_valid_order_id(order_id) || !SAFE_PHOTO_ID.is_match(photo_id) {
        anyhow::bail!("Đường dẫn ảnh không hợp lệ.");
    }
    let kind = match kind {
        PhotoKind::Thumb => "thumb",
        PhotoKind::Full => "full",
    };
    Ok(order_dir(order_id).join(format!("{photo_id}-{kind}.jpg")))
}

/// Removes an order folder with its photos (used when an analysis fails).
pub async fn remove_order_dir(id: &str) {
    if is_valid_order_id(id) {
        let _ = tokio::fs::remove_dir_all(order_dir(id)).await;
    }
}

/// Deletes order folders (with their photos) older than the retention window to save disk space.
pub async fn cleanup_old_orders() -> anyhow::Result<usize> {
    cleanup_older_than(&config::orders_dir(), Duration::from_secs(ORDER_RETENTION_DAYS * 24 * 3600)).await
}

/// Deletes sub-folders of `root` last modified more than `age` ago; returns how many were removed.
pub async fn cleanup_older_than(root: &Path, age: Duration) -> anyhow::Result<usize> {
    tokio::fs::create_dir_all(root).await.with_context(|| format!("Không tạo được thư mục {}", root.display()))?;
    let cutoff = SystemTime::now().checked_sub(age).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut entries = tokio::fs::read_dir(root).await.with_context(|| format!("Không đọc được thư mục {}", root.display()))?;
    let mut removed = 0;
    while let Some(entry) = entries.next_entry().await? {
        let Ok(info) = entry.metadata().await else { continue };
        let old = info.modified().map(|m| m < cutoff).unwrap_or(false);
        if info.is_dir() && old && tokio::fs::remove_dir_all(entry.path()).await.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
