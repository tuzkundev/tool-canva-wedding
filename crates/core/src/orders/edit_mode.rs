//! No-label mode: reads an unlabelled template through the Canva MCP server, finds the sample photos,
//! and writes the customer's text and photos into a copy of the template (the source is never edited).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;
use std::sync::OnceLock;

use anyhow::{Context, anyhow};
use serde_json::{Value, json};

use crate::ai::classify_template_images::{TemplateImageInfo, classify_template_images};
use crate::canva::api::export_pages_png;
use crate::canva::design_structure::{DesignStructure, PhotoSlots, TemplateImage, TemplateText, build_photo_slots, parse_design_content};
use crate::canva::mcp::McpSession;
use crate::photos::tone::{Tone, measure_tone};

use super::written_text_check::{check_written_texts, describe_uneditable};

/// Smaller frames are icons or ornaments.
const MIN_PHOTO_SIDE: f64 = 150.0;
const SUPPORTED_PAGE_TYPES: [&str; 2] = ["fixed", "concatenated_fixed"];
const OPS_PER_CALL: usize = 40;
const ASSETS_PER_CALL: usize = 10;
const RENDER_WIDTH: u32 = 600;

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateRead {
    pub title: String,
    pub owner_id: String,
    pub structure: DesignStructure,
    pub warnings: Vec<String>,
}

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

fn str_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

/// Structured element data (IDs, frames, media) is only returned inside an editing transaction, so the
/// template is opened and the transaction is cancelled right away: nothing is saved to the template.
pub async fn read_template(mcp: &McpSession, design_id: &str) -> anyhow::Result<TemplateRead> {
    let result = mcp
        .call_tool(
            "read-design",
            json!({ "design_id": design_id, "open_transaction": true, "filter": { "fields": ["design_metadata", "design_content"] } }),
            "Đọc chữ và ảnh của template thiệp cưới để điền thông tin khách (chỉ đọc, không sửa)",
        )
        .await?;
    if let Some(transaction_id) = str_at(&result, "/transaction/transaction_id") {
        let _ = mcp
            .call_tool("edit-design", json!({ "transaction_id": transaction_id, "finalize": "cancel" }), "Đóng phiên đọc template, không lưu thay đổi")
            .await;
    }
    let structure = parse_design_content(result.get("design_content").unwrap_or(&Value::Null));
    let unsupported: Vec<String> = structure
        .pages
        .iter()
        .filter(|p| !SUPPORTED_PAGE_TYPES.contains(&p.page_type.as_str()))
        .map(|p| p.index.to_string())
        .collect();
    let mut warnings = Vec::new();
    if !unsupported.is_empty() {
        warnings.push(format!("Trang {} là dạng responsive, chế độ không gắn nhãn chưa đọc được.", unsupported.join(", ")));
    }
    warnings.extend(describe_uneditable(&structure));
    Ok(TemplateRead {
        title: str_at(&result, "/design_metadata/title").unwrap_or_default().to_string(),
        owner_id: str_at(&result, "/design_metadata/owner/user_id").unwrap_or_default().to_string(),
        structure,
        warnings,
    })
}

/// Thumbnail bytes, or None when there is no URL or it cannot be fetched (the image is then skipped).
async fn fetch_thumbnail(url: Option<&str>) -> Option<Vec<u8>> {
    let res = http().get(url?).send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    res.bytes().await.ok().map(|b| b.to_vec())
}

/// Asks Gemini which template images are sample photos and turns them into photo slots.
pub async fn detect_photo_slots(mcp: &McpSession, template: &TemplateRead) -> anyhow::Result<PhotoSlots> {
    let eligible: Vec<&TemplateImage> = template
        .structure
        .images
        .iter()
        .filter(|i| i.replaceable && i.width.min(i.height) >= MIN_PHOTO_SIDE)
        .collect();
    let mut candidates: Vec<String> = Vec::new();
    for image in &eligible {
        if !candidates.contains(&image.media_id) {
            candidates.push(image.media_id.clone());
        }
    }
    let in_holder: HashSet<&str> = eligible
        .iter()
        .filter(|i| i.holder != crate::canva::design_structure::ImageHolder::Rect)
        .map(|i| i.media_id.as_str())
        .collect();
    if candidates.is_empty() {
        return Ok(PhotoSlots::default());
    }
    let mut infos = Vec::new();
    for chunk in candidates.chunks(ASSETS_PER_CALL) {
        let assets = mcp
            .call_tool_list("get-assets", json!({ "asset_ids": chunk }), "Xem ảnh mẫu trong template để phân biệt ảnh cưới và ảnh trang trí")
            .await?;
        for item in &assets {
            let Some(asset) = item.get("asset") else { continue };
            let Some(id) = asset.get("id").and_then(Value::as_str) else { continue };
            let smart_tags = asset
                .pointer("/metadata/smart_tags")
                .and_then(Value::as_array)
                .map(|tags| tags.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            infos.push(TemplateImageInfo {
                media_id: id.to_string(),
                thumbnail: fetch_thumbnail(str_at(asset, "/thumbnail/url")).await,
                smart_tags,
                own_upload: !template.owner_id.is_empty() && str_at(asset, "/owner/user_id") == Some(template.owner_id.as_str()),
                in_photo_holder: in_holder.contains(id),
            });
        }
    }
    let photos = classify_template_images(&infos).await?;
    Ok(build_photo_slots(&template.structure.images, &photos))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SlotTones {
    /// Slot -> tone of its sample photo on the rendered page; None when it could not be measured.
    pub tones: BTreeMap<String, Option<Tone>>,
    pub warnings: Vec<String>,
}

/// JavaScript `Math.round`.
fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// Mean standard deviation of the R, G and B channels.
fn rgb_spread(image: &image::RgbaImage) -> f64 {
    let n = f64::from(image.width() * image.height());
    if n == 0.0 {
        return 0.0;
    }
    let mut total = 0.0;
    for c in 0..3 {
        let (mut sum, mut sum_sq) = (0.0, 0.0);
        for p in image.pixels() {
            let v = f64::from(p[c]);
            sum += v;
            sum_sq += v * v;
        }
        let mean = sum / n;
        total += (sum_sq / n - mean * mean).max(0.0).sqrt();
    }
    total / 3.0
}

/// Tone of the inner part of `image`'s frame on a page render, or None when the crop is unusable.
fn measure_frame(render: &image::DynamicImage, image: &TemplateImage, design_width: f64) -> anyhow::Result<Option<Tone>> {
    let (rw, rh) = (i64::from(render.width()), i64::from(render.height()));
    let scale = rw as f64 / design_width;
    // Measure the inner part of the frame only: borders, polaroid edges and locket rims would skew it.
    let inset = 0.15;
    let left = js_round((image.left + image.width * inset) * scale).max(0);
    let top = js_round((image.top + image.height * inset) * scale).max(0);
    let width = js_round(image.width * (1.0 - 2.0 * inset) * scale).min(rw - left);
    let height = js_round(image.height * (1.0 - 2.0 * inset) * scale).min(rh - top);
    if width < 6 || height < 6 {
        return Ok(None);
    }
    let crop = render.crop_imm(left as u32, top as u32, width as u32, height as u32).to_rgba8();
    // A nearly flat crop means the frame position was not where we expected: no tone beats a wrong one.
    if rgb_spread(&crop) < 6.0 {
        return Ok(None);
    }
    let mut png = Vec::new();
    crop.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).context("Không nén được ảnh cắt")?;
    measure_tone(&png).map(Some)
}

/// Tone each slot shows on the rendered page (what the customer sees). Measured from a page export
/// because templates may apply Canva filters (e.g. black-and-white) that the source image lacks, and
/// those filters are not kept when a photo is replaced. Slots that cannot be measured get None.
pub async fn measure_slot_tones(design_id: &str, template: &TemplateRead, slots: &PhotoSlots) -> anyhow::Result<SlotTones> {
    let mut tones: BTreeMap<String, Option<Tone>> = slots.slot_names.iter().map(|s| (s.clone(), None)).collect();
    let by_element: HashMap<&str, &TemplateImage> = template.structure.images.iter().map(|i| (i.element_id.as_str(), i)).collect();
    let page_width: HashMap<u32, f64> = template.structure.pages.iter().map(|p| (p.index, p.width)).collect();
    let first_image = |slot: &str| {
        slots.slot_elements.get(slot).and_then(|ids| ids.first()).and_then(|id| by_element.get(id.as_str()).copied())
    };
    let mut pages: Vec<u32> = slots.slot_names.iter().filter_map(|s| first_image(s)).map(|i| i.page).filter(|p| *p > 0).collect();
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return Ok(SlotTones { tones, warnings: Vec::new() });
    }
    let renders = match export_pages_png(design_id, &pages, RENDER_WIDTH).await {
        Ok(renders) => renders,
        Err(error) => {
            return Ok(SlotTones {
                tones,
                warnings: vec![format!("Không đo được tone ảnh mẫu (xuất trang lỗi: {error}). Ảnh được chọn theo bộ ảnh và điểm đẹp.")],
            });
        }
    };
    let jobs: Vec<(String, TemplateImage, Vec<u8>, f64)> = slots
        .slot_names
        .iter()
        .filter_map(|slot| {
            let image = first_image(slot)?;
            let render = renders.get(&image.page)?;
            let width = page_width.get(&image.page).copied().filter(|w| *w > 0.0)?;
            Some((slot.clone(), image.clone(), render.clone(), width))
        })
        .collect();
    let measured = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<(String, Option<Tone>)>> {
        let mut decoded: HashMap<u32, image::DynamicImage> = HashMap::new();
        let mut out = Vec::new();
        for (slot, image, render, width) in jobs {
            let render = match decoded.entry(image.page) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(image::load_from_memory(&render).map_err(|err| anyhow!("Không đọc được ảnh trang Canva đã xuất: {err}"))?)
                }
            };
            out.push((slot, measure_frame(render, &image, width)?));
        }
        Ok(out)
    })
    .await
    .context("Đo tone ảnh mẫu bị gián đoạn")??;
    for (slot, tone) in measured {
        tones.insert(slot, tone);
    }
    Ok(SlotTones { tones, warnings: Vec::new() })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedCopyInput {
    pub template_id: String,
    pub title: String,
    /// Element ID -> new text.
    pub text_changes: BTreeMap<String, String>,
    /// Element ID -> Canva asset ID.
    pub photo_fills: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedCopy {
    pub design_id: String,
    pub edit_url: String,
    pub warnings: Vec<String>,
    pub text_issues: Vec<String>,
}

fn operation_applied(result: &Value) -> bool {
    let status = match result.get("status") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    status.starts_with("applied") || status == "success"
}

/// Copies the template, applies text replacements and photo fills (keyed by element ID, which
/// copy-design preserves), saves the copy and returns it. Failed operations are reported, not hidden.
pub async fn create_edited_copy(mcp: &McpSession, input: &EditedCopyInput) -> anyhow::Result<EditedCopy> {
    let copy = mcp
        .call_tool("copy-design", json!({ "design_id": input.template_id }), "Tạo bản sao template cho đơn thiệp cưới mới, giữ nguyên bản gốc")
        .await?;
    let design_id = str_at(&copy, "/design/id")
        .or_else(|| str_at(&copy, "/design_id"))
        .ok_or_else(|| anyhow!("Canva MCP (copy-design) không trả về mã thiết kế mới"))?
        .to_string();
    let read = mcp
        .call_tool(
            "read-design",
            json!({ "design_id": design_id, "open_transaction": true, "filter": { "fields": ["design_content"] } }),
            "Mở bản sao để điền chữ và ảnh của khách",
        )
        .await?;
    let transaction_id = str_at(&read, "/transaction/transaction_id")
        .ok_or_else(|| anyhow!("Canva MCP (read-design) không mở được phiên sửa bản sao"))?
        .to_string();
    let structure = parse_design_content(read.get("design_content").unwrap_or(&Value::Null));
    let editable: HashMap<u32, bool> = structure.pages.iter().map(|p| (p.index, p.editable)).collect();

    let mut ops_by_page: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    ops_by_page.entry(1).or_default().push(json!({ "type": "update_title", "title": input.title }));
    for text in &structure.texts {
        if let Some(replacement) = input.text_changes.get(&text.element_id) {
            ops_by_page.entry(text.page).or_default().push(json!({ "type": "replace_text", "locator_id": text.locator_id, "text": replacement }));
        }
    }
    for image in &structure.images {
        if let Some(asset_id) = input.photo_fills.get(&image.element_id).filter(|a| !a.is_empty()) {
            ops_by_page.entry(image.page).or_default().push(json!({
                "type": "update_fill", "locator_id": image.locator_id, "asset_type": "image", "asset_id": asset_id, "alt_text": "Ảnh cưới",
            }));
        }
    }

    let mut warnings = Vec::new();
    // Canva returns the edited page with every edit result; the last one per page holds all its edits.
    let mut edited_texts: BTreeMap<u32, Vec<TemplateText>> = BTreeMap::new();
    let applied: anyhow::Result<()> = async {
        for (page, ops) in &ops_by_page {
            for chunk in ops.chunks(OPS_PER_CALL) {
                let result = mcp
                    .call_tool(
                        "edit-design",
                        json!({
                            "transaction_id": transaction_id, "page_index": page, "operations": chunk,
                            "finalize": "keep_open", "is_editable": editable.get(page).copied().unwrap_or(true),
                        }),
                        "Điền tên, ngày, địa điểm và ảnh của khách vào thiệp",
                    )
                    .await?;
                if let Some(edited_page) = result.pointer("/document/page").filter(|p| !p.is_null()) {
                    edited_texts.insert(*page, parse_design_content(&json!({ "pages": [edited_page] })).texts);
                }
                for r in result.get("edit_operation_results").and_then(Value::as_array).into_iter().flatten() {
                    if !operation_applied(r) {
                        let kind = str_at(r, "/operation_info/type").unwrap_or("");
                        let status = r.get("status").and_then(Value::as_str).unwrap_or("lỗi");
                        warnings.push(format!("Trang {page}: không áp dụng được thao tác {kind} ({status})."));
                    }
                }
            }
        }
        mcp.call_tool(
            "edit-design",
            json!({ "transaction_id": transaction_id, "finalize": "commit" }),
            "Lưu thiệp sau khi người dùng đã xem lại và bấm Điền vào Canva",
        )
        .await?;
        Ok(())
    }
    .await;
    if let Err(error) = applied {
        let _ = mcp.call_tool("edit-design", json!({ "transaction_id": transaction_id, "finalize": "cancel" }), "Huỷ thay đổi vì có lỗi").await;
        return Err(error);
    }
    let written: Vec<TemplateText> = structure.texts.iter().filter(|t| edited_texts.contains_key(&t.page)).cloned().collect();
    let after: Vec<TemplateText> = edited_texts.into_values().flatten().collect();
    let text_issues = check_written_texts(&written, &after, &input.text_changes);
    Ok(EditedCopy { edit_url: format!("https://www.canva.com/design/{design_id}/edit"), design_id, warnings, text_issues })
}
