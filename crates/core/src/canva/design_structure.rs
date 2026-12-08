//! Turns the `design_content` returned by the Canva MCP `read-design` tool into flat lists of text and
//! image elements, and builds photo slots for the no-label editing mode.
//!
//! Shape (observed): design_content.pages[] are top-level pages; a "concatenated_fixed" page (scrolling
//! online invitation) holds sections in `pages[]`, a "fixed" page holds `elements[]` directly. Groups
//! keep their members in `children[]` (in section coordinates, like the group itself); photo grids keep their
//! images in `cells[]`; Canva Frames are `shape` elements whose path fill holds the photo.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateText {
    pub element_id: String,
    pub locator_id: String,
    pub page: u32,
    pub section: u32,
    pub top: f64,
    pub text: String,
    /// Box height; Canva recomputes it after a text change (fixed width), so growth means extra lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

/// "frame" (Canva Frame) and "grid" cells are placeholders made for photos; "rect" is a plain image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageHolder {
    Rect,
    Frame,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateImage {
    pub element_id: String,
    pub locator_id: String,
    pub page: u32,
    pub section: u32,
    /// Position on the top-level page (sections stacked), for cropping a rendered page export.
    pub top: f64,
    pub left: f64,
    pub width: f64,
    pub height: f64,
    pub media_id: String,
    pub replaceable: bool,
    pub holder: ImageHolder,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplatePage {
    pub index: u32,
    #[serde(rename = "type")]
    pub page_type: String,
    pub editable: bool,
    /// Page width in design pixels (0 if unknown).
    pub width: f64,
}

/// Elements the MCP tools cannot edit: embeds (YouTube music, countdown widgets) and unsupported types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateOther {
    pub page: u32,
    #[serde(rename = "type")]
    pub other_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignStructure {
    pub pages: Vec<TemplatePage>,
    pub texts: Vec<TemplateText>,
    pub images: Vec<TemplateImage>,
    pub others: Vec<TemplateOther>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellBox {
    pub top: f64,
    pub left: f64,
    pub width: f64,
    pub height: f64,
}

// ---- JavaScript value coercions, so loosely typed JSON (Canva MCP, Gemini) reads as in the original ----

/// `x ?? fallback`: the value unless it is missing or null.
pub(crate) fn present(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| !v.is_null())
}

/// JavaScript `Number(v)`; a missing value gives NaN.
pub(crate) fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Array(_)) | Some(Value::Object(_)) => f64::NAN,
    }
}

/// `Number(v ?? 0)`.
pub(crate) fn num_or_zero(v: Option<&Value>) -> f64 {
    present(v).map_or(0.0, |v| js_number(Some(v)))
}

/// JavaScript `String(v)` for scalar JSON values ("undefined" when missing).
pub(crate) fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// `String(v ?? '')`.
pub(crate) fn string_or_empty(v: Option<&Value>) -> String {
    present(v).map_or_else(String::new, |v| js_string(Some(v)))
}

/// JavaScript truthiness.
pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn get<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    v.and_then(|v| v.get(key))
}

fn array(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn is_str(v: Option<&Value>, s: &str) -> bool {
    v.and_then(Value::as_str) == Some(s)
}

/// Trailing element ID of a locator ("PBx-PBy-LBz" -> "LBz"); stable across copy-design.
pub fn element_id_of(element: &Value) -> String {
    let id = present(element.get("locator_id")).or_else(|| present(element.get("id")));
    let full = string_or_empty(id);
    full.rsplit('-').next().unwrap_or_default().to_string()
}

/// Box of a grid cell inside its grid, from CSS-like `templateAreas` (e.g. ["a b", "c d"]). Tracks are
/// not returned, so rows and columns are assumed equal; a cell spanning several tracks covers them all.
pub fn grid_cell_box(grid: &Value, cell_id: &str) -> CellBox {
    let rows: Vec<Vec<String>> = array(present(grid.get("templateAreas")))
        .iter()
        .map(|row| {
            let text = js_string(Some(row));
            let trimmed = text.trim();
            if trimmed.is_empty() { vec![String::new()] } else { trimmed.split_whitespace().map(str::to_string).collect() }
        })
        .collect();
    let width = num_or_zero(grid.get("width"));
    let height = num_or_zero(grid.get("height"));
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1) as f64;
    let (mut r0, mut r1, mut c0, mut c1) = (usize::MAX, None::<usize>, usize::MAX, 0usize);
    for (ri, row) in rows.iter().enumerate() {
        for (ci, id) in row.iter().enumerate() {
            if id != cell_id {
                continue;
            }
            r0 = r0.min(ri);
            r1 = Some(r1.map_or(ri, |r| r.max(ri)));
            c0 = c0.min(ci);
            c1 = c1.max(ci);
        }
    }
    let Some(r1) = r1.filter(|_| !rows.is_empty()) else {
        return CellBox { top: 0.0, left: 0.0, width, height };
    };
    let row_h = height / rows.len() as f64;
    let col_w = width / cols;
    CellBox {
        top: r0 as f64 * row_h,
        left: c0 as f64 * col_w,
        width: (c1 - c0 + 1) as f64 * col_w,
        height: (r1 - r0 + 1) as f64 * row_h,
    }
}

/// `x?.isMediaReplaceable !== false`.
fn media_replaceable(fill: Option<&Value>) -> bool {
    get(fill, "isMediaReplaceable") != Some(&Value::Bool(false))
}

fn image_media_id(fill: Option<&Value>) -> Option<String> {
    let media = get(fill, "media");
    let id = get(media, "mediaId");
    (is_str(get(media, "type"), "image") && truthy(id)).then(|| js_string(id))
}

struct Walker {
    result: DesignStructure,
    section: u32,
}

impl Walker {
    fn walk(&mut self, elements: &[Value], page: u32, offset: f64, offset_left: f64) {
        for el in elements {
            let top = offset + num_or_zero(el.get("top"));
            let left = offset_left + num_or_zero(el.get("left"));
            let el_type = el.get("type");
            let locked = truthy(el.get("isLocked"));
            if is_str(el_type, "text") {
                let text: String = array(present(el.get("textRegions")))
                    .iter()
                    .map(|r| string_or_empty(r.get("characters")))
                    .collect();
                self.result.texts.push(TemplateText {
                    element_id: element_id_of(el),
                    locator_id: string_or_empty(el.get("locator_id")),
                    page,
                    section: self.section,
                    top,
                    text,
                    height: Some(num_or_zero(el.get("height"))),
                });
            }
            let image = |media_id: String, replaceable: bool, holder: ImageHolder, section: u32| TemplateImage {
                element_id: element_id_of(el),
                locator_id: string_or_empty(el.get("locator_id")),
                page,
                section,
                top,
                left,
                width: num_or_zero(el.get("width")),
                height: num_or_zero(el.get("height")),
                media_id,
                replaceable,
                holder,
            };
            let fill = el.get("fill");
            if let Some(media_id) = image_media_id(fill) {
                let replaceable = media_replaceable(fill) && !locked;
                self.result.images.push(image(media_id, replaceable, ImageHolder::Rect, self.section));
            }
            // A Canva Frame is a "shape" whose path is filled with the photo; the shape locator targets it.
            if is_str(el_type, "shape") {
                let frame = array(present(el.get("paths"))).iter().find_map(|p| image_media_id(p.get("fill")).map(|id| (p, id)));
                if let Some((path, media_id)) = frame {
                    let replaceable = media_replaceable(path.get("fill")) && !locked;
                    self.result.images.push(image(media_id, replaceable, ImageHolder::Frame, self.section));
                }
            }
            // A photo grid keeps one image per cell; each cell has its own locator ("...-LBgrid-a").
            if is_str(el_type, "grid") {
                for cell in array(present(el.get("cells"))) {
                    let cell_fill = cell.get("fill");
                    let Some(media_id) = image_media_id(cell_fill) else { continue };
                    let cell_id = js_string(cell.get("id"));
                    let cell_box = grid_cell_box(el, &cell_id);
                    self.result.images.push(TemplateImage {
                        element_id: format!("{}-{}", element_id_of(el), cell_id),
                        locator_id: string_or_empty(cell.get("locator_id")),
                        page,
                        section: self.section,
                        top: top + cell_box.top,
                        left: left + cell_box.left,
                        width: cell_box.width,
                        height: cell_box.height,
                        media_id,
                        replaceable: media_replaceable(cell_fill) && !locked,
                        holder: ImageHolder::Grid,
                    });
                }
            }
            if let Some(kind @ ("embed" | "unsupported")) = el_type.and_then(Value::as_str) {
                let url = el.get("url");
                self.result.others.push(TemplateOther { page, other_type: kind.to_string(), url: truthy(url).then(|| js_string(url)) });
            }
            // Group members already carry section coordinates (observed: a group's first child shares the
            // group's own top/left), so they use the same offsets as the group, not the group's position.
            if let Some(children) = el.get("children").and_then(Value::as_array) {
                self.walk(children, page, offset, offset_left);
            }
            if let Some(children) = el.get("elements").and_then(Value::as_array) {
                self.walk(children, page, offset, offset_left);
            }
        }
    }
}

fn by_position(a_page: u32, a_top: f64, b_page: u32, b_top: f64) -> std::cmp::Ordering {
    a_page.cmp(&b_page).then_with(|| a_top.partial_cmp(&b_top).unwrap_or(std::cmp::Ordering::Equal))
}

pub fn parse_design_content(design_content: &Value) -> DesignStructure {
    let mut walker = Walker { result: DesignStructure::default(), section: 0 };
    for (i, page) in array(present(design_content.get("pages"))).iter().enumerate() {
        let index = (i + 1) as u32;
        let sections: Vec<&Value> = match page.get("pages").and_then(Value::as_array) {
            Some(parts) => parts.iter().collect(),
            None => vec![page],
        };
        let width = present(get(get(sections.first().copied(), "dimensions"), "width"))
            .or_else(|| present(get(page.get("dimensions"), "width")));
        walker.result.pages.push(TemplatePage {
            index,
            page_type: present(page.get("type")).map_or_else(|| "fixed".to_string(), |t| js_string(Some(t))),
            editable: page.get("isEditable") != Some(&Value::Bool(false)),
            width: num_or_zero(width),
        });
        let mut offset = 0.0;
        for part in sections {
            walker.section += 1;
            walker.walk(array(present(part.get("elements"))), index, offset, 0.0);
            offset += num_or_zero(get(part.get("dimensions"), "height"));
        }
    }
    let mut result = walker.result;
    result.texts.sort_by(|a, b| by_position(a.page, a.top, b.page, b.top));
    result.images.sort_by(|a, b| by_position(a.page, a.top, b.page, b.top));
    result
}

static LETTER_OR_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]").expect("valid regex"));

/// Text worth showing to the AI: drops empty strings and lone punctuation/decoration characters.
pub fn meaningful_texts(texts: &[TemplateText]) -> Vec<TemplateText> {
    texts.iter().filter(|t| LETTER_OR_DIGIT.is_match(&t.text)).cloned().collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoSlots {
    pub slot_names: Vec<String>,
    pub slot_elements: BTreeMap<String, Vec<String>>,
}

/// One logical slot per distinct sample photo: the same sample image used in several places (e.g. the
/// cover repeated on two pages) gets the same customer photo. Slots are numbered by section so the
/// theme rules keep photos of one theme on the same section; frame shape becomes an orientation hint.
pub fn build_photo_slots(images: &[TemplateImage], photo_media_ids: &HashSet<String>) -> PhotoSlots {
    let mut slots = PhotoSlots::default();
    let mut slot_by_media: HashMap<&str, String> = HashMap::new();
    let mut count_by_section: HashMap<u32, u32> = HashMap::new();
    for image in images {
        if !image.replaceable || !photo_media_ids.contains(&image.media_id) {
            continue;
        }
        if let Some(existing) = slot_by_media.get(image.media_id.as_str()) {
            slots.slot_elements.entry(existing.clone()).or_default().push(image.element_id.clone());
            continue;
        }
        let n = count_by_section.entry(image.section).or_insert(0);
        *n += 1;
        let ratio = image.width / image.height.max(1.0);
        let hint = if ratio < 0.85 {
            "_doc"
        } else if ratio > 1.18 {
            "_ngang"
        } else {
            ""
        };
        let name = format!("s{:02}_photo_{}{}", image.section, n, hint);
        slot_by_media.insert(&image.media_id, name.clone());
        slots.slot_elements.insert(name.clone(), vec![image.element_id.clone()]);
        slots.slot_names.push(name);
    }
    slots
}
