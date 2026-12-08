//! Use cases of the Quản lý mẫu page: AI proposal, review checks, saving and approving a template map.
//! Whether an order can rely on a map is decided by [`super::checks::resolve_map_status`].
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::checks::{DEMO_VALUES, MapView, map_view};
use super::map::{BoxAction, COMPUTED_FIELDS, FILTERS, MAP_FIELDS, MapBox, TemplateMap, TemplateMapStatus, is_map_field, text_fingerprint, validate_pattern};
use super::store::{self, SharingStatus, is_valid_design_id, now_iso};
use crate::ai::propose_template_map::propose_template_map;
use crate::canva::design_link::parse_design_id;
use crate::canva::design_structure::{TemplateText, meaningful_texts};
use crate::canva::mcp::McpSession;
use crate::orders::edit_mode::read_template;

pub use super::checks::check_box;
pub use super::store::sharing_status;

/// Fields, computed fields, filters and demo values the map editor offers (label per key).
#[derive(Debug, Clone, Copy)]
pub struct MapMeta {
    pub fields: &'static [(&'static str, &'static str)],
    pub computed_fields: &'static [(&'static str, &'static str)],
    pub filters: &'static [(&'static str, &'static str)],
    pub demo_values: &'static [(&'static str, &'static str)],
}

pub fn map_meta() -> MapMeta {
    MapMeta { fields: MAP_FIELDS, computed_fields: COMPUTED_FIELDS, filters: FILTERS, demo_values: DEMO_VALUES }
}

/// One row of the template list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSummary {
    pub design_id: String,
    pub title: String,
    pub status: TemplateMapStatus,
    pub updated_at: String,
    pub box_count: usize,
    pub fill_count: usize,
}

/// The user's edits of one box (fields as sent by the editor; unknown actions are ignored).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxEdit {
    #[serde(default)]
    pub element_id: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMapInput {
    #[serde(default)]
    pub boxes: Option<Vec<BoxEdit>>,
    #[serde(default)]
    pub sample_values: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub approve: bool,
}

/// A Canva design link, or a bare design ID.
fn require_design_id(design_link: &str) -> anyhow::Result<String> {
    let trimmed = design_link.trim();
    parse_design_id(design_link)
        .or_else(|| is_valid_design_id(trimmed).then(|| trimmed.to_string()))
        .ok_or_else(|| anyhow::anyhow!("Link Canva không hợp lệ. Dán link dạng https://www.canva.com/design/.../edit"))
}

async fn read_texts(mcp: &McpSession, design_id: &str) -> anyhow::Result<(String, Vec<TemplateText>)> {
    let read = read_template(mcp, design_id).await?;
    Ok((read.title, meaningful_texts(&read.structure.texts)))
}

fn fingerprint(texts: &[TemplateText]) -> String {
    text_fingerprint(texts.iter().map(|t| (t.element_id.as_str(), t.text.as_str())))
}

/// Reads the template, asks the AI for a draft map and saves it as a draft (replacing any earlier map).
pub async fn propose_map(design_link: &str, mcp: &McpSession) -> anyhow::Result<MapView> {
    let design_id = require_design_id(design_link)?;
    let (title, texts) = read_texts(mcp, &design_id).await?;
    if texts.is_empty() {
        anyhow::bail!("Template này không có ô chữ nào để lập bản đồ.");
    }
    let proposal = propose_template_map(&texts).await?;
    let mut map = TemplateMap {
        title: if title.is_empty() { design_id.clone() } else { title },
        design_id,
        status: TemplateMapStatus::Draft,
        fingerprint: fingerprint(&texts),
        boxes: proposal.boxes,
        sample_values: proposal.sample_values,
        updated_at: now_iso(),
    };
    store::save_template_map(&mut map).await?;
    Ok(map_view(map, Some(false)))
}

/// Loads a map; with `check_stale` the template is read again to tell whether it changed since.
pub async fn get_map(design_id: &str, check_stale: bool, mcp: &McpSession) -> anyhow::Result<MapView> {
    let Some(map) = store::load_template_map(design_id).await? else {
        anyhow::bail!("Chưa có bản đồ cho mẫu này. Dán link rồi bấm \"AI đề xuất\".");
    };
    if !check_stale {
        return Ok(map_view(map, None));
    }
    let (_, texts) = read_texts(mcp, design_id).await?;
    let stale = fingerprint(&texts) != map.fingerprint;
    Ok(map_view(map, Some(stale)))
}

/// Applies the editor's box edits and sample values to `map` (no I/O).
pub fn apply_edits(map: &mut TemplateMap, input: &SaveMapInput) {
    let edits: BTreeMap<&str, &BoxEdit> = input
        .boxes
        .iter()
        .flatten()
        .filter_map(|b| b.element_id.as_deref().filter(|id| !id.is_empty()).map(|id| (id, b)))
        .collect();
    for map_box in &mut map.boxes {
        let Some(edit) = edits.get(map_box.element_id.as_str()) else { continue };
        let action = edit.action.as_deref().and_then(BoxAction::parse).unwrap_or(map_box.action);
        let pattern = (action == BoxAction::Fill)
            .then(|| edit.pattern.clone().or_else(|| map_box.pattern.clone()).unwrap_or_else(|| map_box.sample.clone()));
        *map_box = MapBox { element_id: map_box.element_id.clone(), page: map_box.page, sample: map_box.sample.clone(), action, pattern };
    }
    if let Some(values) = &input.sample_values {
        map.sample_values = values
            .iter()
            .filter(|(f, v)| is_map_field(f) && !v.trim().is_empty())
            .map(|(f, v)| (f.clone(), v.trim().to_string()))
            .collect();
    }
}

/// Saves the user's edits. Approving requires valid patterns and an unchanged template (read again now),
/// so an approved map always matches the template it was approved against.
pub async fn save_map(design_id: &str, input: &SaveMapInput, mcp: &McpSession) -> anyhow::Result<MapView> {
    let Some(mut map) = store::load_template_map(design_id).await? else {
        anyhow::bail!("Chưa có bản đồ cho mẫu này.");
    };
    apply_edits(&mut map, input);
    if input.approve {
        let invalid: Vec<&MapBox> = map
            .boxes
            .iter()
            .filter(|b| b.action == BoxAction::Fill && !validate_pattern(b.pattern.as_deref().unwrap_or("")).is_empty())
            .collect();
        if let Some(first) = invalid.first() {
            let sample = js_slice(&first.sample, 40);
            anyhow::bail!("Còn {} ô có khuôn chữ lỗi (ví dụ trang {}: \"{}\"). Sửa rồi duyệt lại.", invalid.len(), first.page, sample);
        }
        let (_, texts) = read_texts(mcp, design_id).await?;
        if fingerprint(&texts) != map.fingerprint {
            anyhow::bail!("Mẫu trong Canva đã thay đổi so với lúc AI đề xuất. Bấm \"AI đề xuất lại\" để lập bản đồ theo mẫu mới.");
        }
        map.status = TemplateMapStatus::Approved;
    } else {
        map.status = TemplateMapStatus::Draft;
    }
    store::save_template_map(&mut map).await?;
    Ok(map_view(map, Some(false)))
}

/// Every saved map as a list row, sorted by title, plus whether maps are currently shared.
pub async fn list_maps() -> anyhow::Result<(Vec<TemplateSummary>, SharingStatus)> {
    let maps = store::list_template_maps().await?;
    let rows = maps
        .into_iter()
        .map(|m| TemplateSummary {
            box_count: m.boxes.len(),
            fill_count: m.boxes.iter().filter(|b| b.action == BoxAction::Fill).count(),
            design_id: m.design_id,
            title: m.title,
            status: m.status,
            updated_at: m.updated_at,
        })
        .collect();
    Ok((rows, sharing_status()))
}

/// First `n` UTF-16 units, like JavaScript `slice(0, n)` (a cut surrogate pair becomes U+FFFD).
fn js_slice(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<u16>>())
}
