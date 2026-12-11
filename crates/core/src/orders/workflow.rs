//! Order workflow: check a template, analyse an order (step 1, review data) and fill it into new Canva
//! designs (step 2). Every step reports [`Progress`](super::progress::Progress) through the caller's channel;
//! each order uses its own [`McpSession`].
//!
//! The user's photo files are only read: they are never moved or deleted. Google Drive downloads land
//! in the order folder and are removed once prepared.
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, anyhow};
use futures::StreamExt;
use futures::future::try_join_all;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::edit_mode::{EditedCopyInput, TemplateRead, create_edited_copy, detect_photo_slots, measure_slot_tones, read_template};
use super::progress::{ProgressTx, StepTracker, steps};
use super::store::{
    Order, OrderAssignment, OrderMode, OrderPhoto, PhotoKind, PhotoSource, create_order_dir, load_order, order_dir, photo_path,
    remove_order_dir, save_order,
};
use super::written_text_check::looks_like_sample_details;
use crate::ai::classify_photos::classify_photos;
use crate::ai::extract_content::{CopySide, Extraction, extract_content, normalize_sides, share_common_fields};
use crate::ai::map_template_text::TextMapping;
use crate::forms::side_view::{focus_on_side, has_side_columns};
use crate::ai::map_template_text::map_template_text;
use crate::ai::read_invitation_card::{CardItem, read_invitation_card};
use crate::canva::api::{create_design_autofill, get_design_dataset, upload_asset};
use crate::canva::design_link::parse_design_id;
use crate::canva::design_structure::{TemplateText, meaningful_texts};
use crate::canva::mcp::McpSession;
use crate::fields::{build_autofill_data, derive_lunar_fields, find_missing_fields, split_dataset};
use crate::forms::drive::{DriveFileRef, MAX_PHOTOS, download_drive_original, download_drive_photos, parse_drive_link};
use crate::forms::sheet::{expand_sheet_link, find_photo_links, find_sheet_link};
use crate::lunar::date_check::find_lunar_mismatches;
use crate::lunar::date_facts::find_date_facts;
use crate::photos::prep::{CARD_OCR_SIZE, UPLOAD_SIZE, prepare_photo, to_upload_jpeg};
use crate::photos::slot_assignment::{ClassifiedPhoto, ImageSlot, assign_photos, parse_image_slots};
use crate::photos::tone::{Tone, describe_tone, is_tone_mismatch, measure_tone, tone_distance};
use crate::photos::tone_assignment::{TonedPhoto, TonedSlot, assign_photos_by_tone};
use crate::templates::checks::{MapStatus, resolve_map_status};
use crate::templates::fill_from_map::{SideValues, fields_used_by_map, fill_from_map};
use crate::templates::map::BoxAction;
use crate::templates::store::load_template_map;

const PREPARE_CONCURRENCY: usize = 4;
const UPLOAD_CONCURRENCY: usize = 2;
const MAX_CARD_IMAGES: usize = 6;
const NO_TEMPLATE_PHOTOS: &str = "Không tìm thấy ảnh cưới mẫu nào trong template (AI coi mọi ảnh là ảnh trang trí), nên sẽ không thay ảnh. Nếu template có ảnh cưới mẫu, hãy báo lại để kiểm tra.";

// ---------- public types ----------

/// How a template will be filled, as reported by [`check_template`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum TemplateCheck {
    /// The template has Data field labels: filled with Canva Autofill.
    Autofill { design_id: String, text_fields: Vec<String>, image_slots: Vec<ImageSlot>, warnings: Vec<String> },
    /// No labels: the AI recognises text boxes and sample photos through the Canva MCP server.
    Edit { design_id: String, title: String, text_count: usize, image_count: usize, page_count: usize, warnings: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyzeInput {
    pub design_link: String,
    /// The customer's message or a Google Sheet form link.
    pub content: String,
    /// The invitations the user ticked: Nhà trai and/or Nhà gái, or none for the single shared copy.
    pub sides: Vec<CopySide>,
    /// Photos the user picked. Only read, never moved or deleted.
    pub photo_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCopy {
    pub side: CopySide,
    pub values: BTreeMap<String, String>,
    pub label: String,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPhoto {
    #[serde(flatten)]
    pub photo: OrderPhoto,
    /// Thumbnail (JPEG, 768 px) the UI can load.
    pub thumb_path: PathBuf,
}

/// Tone data for the review screen: a label per slot and photo, and per slot every photo's distance
/// and mismatch flag, so badges and "best fit" sorting update instantly when the user swaps photos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToneReview {
    pub slots: BTreeMap<String, String>,
    pub photos: BTreeMap<String, String>,
    /// slot -> photo id -> (distance rounded to 0.01, mismatch).
    pub fit: BTreeMap<String, BTreeMap<String, (f64, bool)>>,
}

/// Everything the review screen shows after analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderReview {
    pub order_id: String,
    pub design_id: String,
    pub mode: OrderMode,
    pub field_labels: BTreeMap<String, String>,
    pub text_fields: Vec<String>,
    pub image_slots: Vec<ImageSlot>,
    pub copies: Vec<ReviewCopy>,
    pub photos: Vec<ReviewPhoto>,
    pub assignment: OrderAssignment,
    pub tone: Option<ToneReview>,
    pub unmatched: Vec<String>,
    pub content_checks: Vec<String>,
    pub template_map: Option<MapStatus>,
    pub photo_links: Vec<String>,
    pub photo_source: PhotoSource,
    pub warnings: Vec<String>,
}

/// The user's reviewed values and photo placement.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillEdits {
    #[serde(default)]
    pub copies: Vec<SideValues>,
    /// slot -> photo id.
    #[serde(default)]
    pub assignments: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilledDesign {
    pub side: CopySide,
    pub label: String,
    pub missing: Vec<String>,
    pub edit_url: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnusedPhoto {
    pub id: String,
    pub name: String,
    pub thumb_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillResult {
    pub designs: Vec<FilledDesign>,
    pub content_checks: Vec<String>,
    pub unmatched: Vec<String>,
    pub empty_slots: Vec<String>,
    pub tone_mismatch: Vec<String>,
    pub text_issues: Vec<String>,
    pub unused_photos: Vec<UnusedPhoto>,
    pub warnings: Vec<String>,
}

// ---------- template inspection ----------

fn require_design_id(design_link: &str) -> anyhow::Result<String> {
    parse_design_id(design_link).ok_or_else(|| anyhow!("Link Canva không hợp lệ. Dán link dạng https://www.canva.com/design/.../edit"))
}

enum TemplateInspection {
    Autofill { design_id: String, text_fields: Vec<String>, image_slots: Vec<ImageSlot>, warnings: Vec<String> },
    Edit { design_id: String, read: TemplateRead },
}

impl TemplateInspection {
    fn design_id(&self) -> &str {
        match self {
            TemplateInspection::Autofill { design_id, .. } | TemplateInspection::Edit { design_id, .. } => design_id,
        }
    }
}

fn distinct_replaceable_images(read: &TemplateRead) -> usize {
    read.structure.images.iter().filter(|i| i.replaceable).map(|i| i.media_id.as_str()).collect::<HashSet<_>>().len()
}

/// Labelled templates (Data fields) use Canva Autofill; templates without labels use the no-label
/// mode, where the AI recognises text boxes and sample photos through the Canva MCP server.
async fn inspect_template(design_link: &str, mcp: &McpSession) -> anyhow::Result<TemplateInspection> {
    let design_id = require_design_id(design_link)?;
    let split = split_dataset(&get_design_dataset(&design_id).await?);
    if split.text_fields.is_empty() && split.image_fields.is_empty() {
        let read = read_template(mcp, &design_id).await?;
        return Ok(TemplateInspection::Edit { design_id, read });
    }
    let parsed = parse_image_slots(&split.image_fields);
    let mut warnings = parsed.warnings;
    if !split.unsupported.is_empty() {
        warnings.push(format!("Các trường không hỗ trợ (sẽ bỏ qua): {}", split.unsupported.join(", ")));
    }
    Ok(TemplateInspection::Autofill { design_id, text_fields: split.text_fields, image_slots: parsed.slots, warnings })
}

/// Reads the template and reports how it will be filled, without creating anything.
pub async fn check_template(design_link: &str, mcp: &McpSession) -> anyhow::Result<TemplateCheck> {
    Ok(match inspect_template(design_link, mcp).await? {
        TemplateInspection::Autofill { design_id, text_fields, image_slots, warnings } => TemplateCheck::Autofill { design_id, text_fields, image_slots, warnings },
        TemplateInspection::Edit { design_id, read } => TemplateCheck::Edit {
            text_count: meaningful_texts(&read.structure.texts).len(),
            image_count: distinct_replaceable_images(&read),
            page_count: read.structure.pages.len(),
            title: read.title,
            warnings: read.warnings,
            design_id,
        },
    })
}

// ---------- analysis ----------

struct SourcePhoto {
    path: PathBuf,
    original_name: String,
    drive_ref: Option<DriveFileRef>,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string())
}

struct AnalyzeSteps {
    read_template: StepTracker,
    load_form: StepTracker,
    drive_photos: StepTracker,
    prepare_photos: StepTracker,
    read_content: StepTracker,
    classify_photos: StepTracker,
    detect_template_photos: StepTracker,
    measure_template_tones: StepTracker,
    assign_photos: StepTracker,
}

/// Step 1: read the template, prepare photos, ask Gemini, compute lunar dates and propose photo slots.
pub async fn analyze_order(input: AnalyzeInput, mcp: &McpSession, tx: &ProgressTx) -> anyhow::Result<OrderReview> {
    if input.photo_paths.len() > MAX_PHOTOS {
        anyhow::bail!("Tối đa {MAX_PHOTOS} ảnh mỗi đơn. Hãy bớt ảnh rồi thử lại.");
    }
    let [read_template, load_form, drive_photos, prepare_photos, read_content, classify_photos, detect_template_photos, measure_template_tones, assign_photos] =
        StepTracker::plan(tx, steps::ANALYZE);
    let steps = AnalyzeSteps {
        read_template,
        load_form,
        drive_photos,
        prepare_photos,
        read_content,
        classify_photos,
        detect_template_photos,
        measure_template_tones,
        assign_photos,
    };

    let template = steps
        .read_template
        .run(async {
            let template = inspect_template(&input.design_link, mcp).await?;
            steps.read_template.detail(match &template {
                TemplateInspection::Autofill { text_fields, image_slots, .. } => format!("{} trường chữ, {} ô ảnh", text_fields.len(), image_slots.len()),
                TemplateInspection::Edit { read, .. } => {
                    format!("{} ô chữ, {} ảnh", meaningful_texts(&read.structure.texts).len(), distinct_replaceable_images(read))
                }
            });
            Ok(template)
        })
        .await?;

    // A pasted Google Sheet form link is replaced by the sheet's content before anything else runs.
    let content = if find_sheet_link(&input.content).is_some() {
        steps.load_form.run(async { Ok(expand_sheet_link(&input.content).await?.content) }).await?
    } else {
        steps.load_form.skip();
        input.content.clone()
    };

    let order_id = create_order_dir().await?;
    let result = analyze_into(&order_id, template, &content, &input, mcp, &steps).await;
    let _ = tokio::fs::remove_dir_all(order_dir(&order_id).join(DRIVE_DIR)).await;
    if result.is_err() {
        remove_order_dir(&order_id).await; // do not keep photos of a failed analysis
    }
    result
}

const DRIVE_DIR: &str = "drive";

async fn analyze_into(
    order_id: &str,
    template: TemplateInspection,
    content: &str,
    input: &AnalyzeInput,
    mcp: &McpSession,
    steps: &AnalyzeSteps,
) -> anyhow::Result<OrderReview> {
    let dir = order_dir(order_id);
    // Photos the user picked always win; otherwise fetch them from the customer's Google Drive link.
    let (files, photo_source) = if !input.photo_paths.is_empty() {
        steps.drive_photos.skip();
        let files = input.photo_paths.iter().map(|p| SourcePhoto { path: p.clone(), original_name: file_name(p), drive_ref: None }).collect();
        (files, PhotoSource::Upload)
    } else {
        let links: Vec<String> = find_photo_links(content).into_iter().filter(|u| parse_drive_link(u).is_some()).collect();
        if links.is_empty() {
            steps.drive_photos.skip();
            (Vec::new(), PhotoSource::None)
        } else {
            let drive_dir = dir.join(DRIVE_DIR);
            let downloaded = steps
                .drive_photos
                .run(async {
                    tokio::fs::create_dir_all(&drive_dir).await.context("Không tạo được thư mục ảnh Google Drive")?;
                    let photos = download_drive_photos(&links, &drive_dir).await.map_err(|error| {
                        anyhow!("Không tự tải được ảnh từ Google Drive: {error} Bạn có thể tự tải ảnh về rồi kéo thả vào ô Ảnh khách gửi.")
                    })?;
                    steps.drive_photos.detail(format!("{} ảnh", photos.len()));
                    Ok(photos)
                })
                .await?;
            let files: Vec<SourcePhoto> =
                downloaded.into_iter().map(|d| SourcePhoto { path: d.path, original_name: d.original_name, drive_ref: d.drive_ref }).collect();
            let source = if files.is_empty() { PhotoSource::None } else { PhotoSource::Drive };
            (files, source)
        }
    };

    let prepared = if files.is_empty() {
        steps.prepare_photos.skip();
        Vec::new()
    } else {
        steps.prepare_photos.run(prepare_all(&files, &dir, &steps.prepare_photos)).await?
    };

    let sides = normalize_sides(&input.sides);
    let thumbs: Vec<Vec<u8>> = prepared.iter().map(|(thumb, _, _)| thumb.clone()).collect();
    let classify = async {
        if thumbs.is_empty() {
            steps.classify_photos.skip();
            return Ok(Vec::new());
        }
        steps
            .classify_photos
            .run(async {
                let classes = classify_photos(&thumbs).await?;
                steps.classify_photos.detail(format!("{} ảnh", classes.len()));
                Ok(classes)
            })
            .await
    };
    let (plan, classes) = tokio::join!(plan_template(&template, content, &sides, mcp, steps), classify);
    let (mut plan, classes) = (plan?, classes?);
    if sides == [CopySide::Chung] && has_side_columns(content) {
        plan.warnings.push(SHARED_COPY_OF_SIDED_FORM.to_string());
    }

    let photos: Vec<OrderPhoto> = prepared
        .iter()
        .zip(&files)
        .zip(&classes)
        .enumerate()
        .map(|(i, (((_, orientation, tone), file), class))| OrderPhoto {
            id: format!("p{}", i + 1),
            original_name: file.original_name.clone(),
            orientation: *orientation,
            tone: Some(*tone),
            theme: class.theme.clone(),
            quality: class.quality,
            order: (i + 1) as u32,
            canva_asset_id: None,
            drive_ref: file.drive_ref.clone(),
        })
        .collect();

    let assignment = steps
        .assign_photos
        .run(async {
            let assignment = assign(&plan, &photos);
            steps.assign_photos.detail(format!("{}/{} ô", assignment.assignments.len(), plan.image_slots.len()));
            Ok(assignment)
        })
        .await?;

    let order = Order {
        id: order_id.to_string(),
        created_at: crate::templates::store::now_iso(),
        design_id: template.design_id().to_string(),
        mode: plan.mode,
        field_labels: plan.field_labels,
        slot_elements: plan.slot_elements,
        slot_tones: plan.slot_tones,
        template_title: plan.template_title,
        template_map: plan.template_map,
        text_fields: plan.text_fields,
        image_slots: plan.image_slots,
        warnings: plan.warnings,
        photos,
        copies: plan.copies,
        unmatched: plan.unmatched,
        content_checks: unique(sides.iter().flat_map(|&side| find_lunar_mismatches(&focus_on_side(content, side)))),
        photo_links: find_photo_links(content),
        photo_source,
        assignment,
    };
    save_order(&order).await?;
    to_review_model(&order)
}

/// Prepares every photo (upright JPEGs in the order folder) and measures its tone; returns per photo
/// the thumbnail bytes, orientation and tone, in input order.
async fn prepare_all(files: &[SourcePhoto], dir: &Path, step: &StepTracker) -> anyhow::Result<Vec<(Vec<u8>, crate::photos::Orientation, Tone)>> {
    let total = files.len();
    let finished = AtomicUsize::new(0);
    step.count(0, total);
    let results: Vec<anyhow::Result<_>> = futures::stream::iter(files.iter().enumerate())
        .map(|(i, file)| {
            let finished = &finished;
            async move {
                let unreadable = || anyhow!("Không đọc được ảnh \"{}\". Hãy dùng ảnh JPG, PNG, WEBP hoặc HEIC.", file.original_name);
                let prepared = prepare_photo(&file.path, dir, &format!("p{}", i + 1)).await.map_err(|_| unreadable())?;
                let thumb = tokio::fs::read(&prepared.thumb_path).await.with_context(|| format!("Không đọc được {}", prepared.thumb_path.display()))?;
                let for_tone = thumb.clone();
                let tone = tokio::task::spawn_blocking(move || measure_tone(&for_tone)).await.context("Đo tone ảnh bị gián đoạn")??;
                step.count(finished.fetch_add(1, Ordering::Relaxed) + 1, total);
                Ok((thumb, prepared.orientation, tone))
            }
        })
        .buffered(PREPARE_CONCURRENCY)
        .collect()
        .await;
    results.into_iter().collect()
}

struct TemplatePlan {
    mode: OrderMode,
    text_fields: Vec<String>,
    image_slots: Vec<ImageSlot>,
    copies: Vec<SideValues>,
    unmatched: Vec<String>,
    warnings: Vec<String>,
    field_labels: Option<BTreeMap<String, String>>,
    slot_elements: Option<BTreeMap<String, Vec<String>>>,
    template_title: Option<String>,
    slot_tones: Option<BTreeMap<String, Option<Tone>>>,
    template_map: Option<MapStatus>,
}

const SHARED_COPY_OF_SIDED_FORM: &str = "Form của khách có cột Nhà trai và cột Nhà gái nhưng bạn chọn Bản chung, nên AI đọc lẫn cả hai cột. Quay lại bước 1 và chọn Nhà trai hoặc Nhà gái để thiệp chỉ lấy thông tin của nhà đó.";

/// Keeps the first occurrence of each item, in order.
fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

/// The content each copy reads. `None` when no copy needs its own view (no family columns, or the
/// shared copy), so one AI request can serve every copy.
fn side_views(content: &str, sides: &[CopySide]) -> Option<Vec<String>> {
    let views: Vec<String> = sides.iter().map(|&side| focus_on_side(content, side)).collect();
    views.iter().any(|view| view != content).then_some(views)
}

/// `extract_content`, with one request per family when the form has family columns: each request
/// sees only that family's column plus the shared rows.
async fn extract_for_sides(content: &str, fields: &[String], sides: &[CopySide]) -> anyhow::Result<Extraction> {
    let Some(views) = side_views(content, sides) else { return extract_content(content, fields, sides).await };
    let parts = try_join_all(sides.iter().zip(&views).map(|(side, view)| extract_content(view, fields, std::slice::from_ref(side)))).await?;
    let mut copies: Vec<_> = parts.iter().flat_map(|part| part.copies.clone()).collect();
    share_common_fields(&mut copies);
    Ok(Extraction { copies, unmatched: unique(parts.into_iter().flat_map(|part| part.unmatched)) })
}

/// `map_template_text`, with one request per family when the form has family columns. Each request
/// also gets only the dates written for that family.
async fn map_for_sides(content: &str, texts: &[TemplateText], sides: &[CopySide]) -> anyhow::Result<TextMapping> {
    let Some(views) = side_views(content, sides) else { return map_template_text(content, texts, &find_date_facts(content), sides).await };
    let parts = try_join_all(sides.iter().zip(&views).map(|(side, view)| async move {
        map_template_text(view, texts, &find_date_facts(view), std::slice::from_ref(side)).await
    }))
    .await?;
    Ok(TextMapping {
        copies: parts.iter().flat_map(|part| part.copies.clone()).collect(),
        unmatched: unique(parts.into_iter().flat_map(|part| part.unmatched)),
    })
}

struct TextPlan {
    text_fields: Vec<String>,
    field_labels: BTreeMap<String, String>,
    copies: Vec<SideValues>,
    unmatched: Vec<String>,
    template_map: MapStatus,
}

/// Text of a no-label template. With an approved, unchanged map the AI only extracts the customer's facts
/// (and rewrites "ai" boxes); code renders the rest. Otherwise the AI maps every box itself.
async fn plan_texts(design_id: &str, texts: &[TemplateText], content: &str, sides: &[CopySide]) -> anyhow::Result<TextPlan> {
    let stored = load_template_map(design_id).await.ok().flatten();
    let resolved = resolve_map_status(stored, texts.iter().map(|t| (t.element_id.as_str(), t.text.as_str())));
    if let Some(map) = resolved.map {
        let ai_ids: HashSet<&str> = map.boxes.iter().filter(|b| b.action == BoxAction::Ai).map(|b| b.element_id.as_str()).collect();
        let ai_texts: Vec<TemplateText> = texts.iter().filter(|t| ai_ids.contains(t.element_id.as_str())).cloned().collect();
        let fields = fields_used_by_map(&map);
        let ai = async {
            if ai_texts.is_empty() {
                return Ok(None);
            }
            map_for_sides(content, &ai_texts, sides).await.map(Some)
        };
        let (extraction, ai_mapping) = tokio::join!(extract_for_sides(content, &fields, sides), ai);
        let (extraction, ai_mapping) = (extraction?, ai_mapping?);
        let fill = fill_from_map(&map, &extraction.copies, ai_mapping.as_ref());
        return Ok(TextPlan {
            text_fields: fill.text_fields,
            field_labels: fill.field_labels,
            copies: fill.copies,
            unmatched: extraction.unmatched,
            template_map: MapStatus::Approved,
        });
    }
    let mut mapping = map_for_sides(content, texts, sides).await?;
    // Boxes left unchanged that still hold dates, emails, phone numbers or a long story almost surely
    // carry the sample couple's details: flag them so the user does not ship them by mistake.
    for copy in &mut mapping.copies {
        for t in texts {
            if !copy.changes.contains_key(&t.element_id) && looks_like_sample_details(&t.text) && !copy.unfilled.contains(&t.element_id) {
                copy.unfilled.push(t.element_id.clone());
            }
        }
    }
    // Show only boxes the AI changed or flagged as missing, in template order; empty = keep sample text.
    let touched: HashSet<&str> =
        mapping.copies.iter().flat_map(|c| c.changes.keys().map(String::as_str).chain(c.unfilled.iter().map(String::as_str))).collect();
    let shown: Vec<&TemplateText> = texts.iter().filter(|t| touched.contains(t.element_id.as_str())).collect();
    let text_fields: Vec<String> = shown.iter().map(|t| t.element_id.clone()).collect();
    let field_labels = shown.iter().map(|t| (t.element_id.clone(), format!("Trang {}: {}", t.page, t.text))).collect();
    let copies = mapping
        .copies
        .iter()
        .map(|c| SideValues {
            side: c.side,
            values: text_fields.iter().map(|id| (id.clone(), c.changes.get(id).cloned().unwrap_or_default())).collect(),
        })
        .collect();
    Ok(TextPlan { text_fields, field_labels, copies, unmatched: mapping.unmatched, template_map: resolved.status })
}

/// Decides which text fields and photo slots the order fills, and proposes their values.
async fn plan_template(
    template: &TemplateInspection,
    content: &str,
    sides: &[CopySide],
    mcp: &McpSession,
    steps: &AnalyzeSteps,
) -> anyhow::Result<TemplatePlan> {
    let (design_id, read) = match template {
        TemplateInspection::Autofill { text_fields, image_slots, warnings, .. } => {
            steps.detect_template_photos.skip();
            steps.measure_template_tones.skip();
            let extraction = steps
                .read_content
                .run(async {
                    let extraction = extract_for_sides(content, text_fields, sides).await?;
                    steps.read_content.detail(format!("{} trường chữ", text_fields.len()));
                    Ok(extraction)
                })
                .await?;
            return Ok(TemplatePlan {
                mode: OrderMode::Autofill,
                text_fields: text_fields.clone(),
                image_slots: image_slots.clone(),
                warnings: warnings.clone(),
                copies: extraction
                    .copies
                    .iter()
                    .map(|c| SideValues { side: c.side, values: derive_lunar_fields(text_fields, &c.values, &c.solar_dates) })
                    .collect(),
                unmatched: extraction.unmatched,
                field_labels: None,
                slot_elements: None,
                template_title: None,
                slot_tones: None,
                template_map: None,
            });
        }
        TemplateInspection::Edit { design_id, read } => (design_id, read),
    };
    let texts = meaningful_texts(&read.structure.texts);
    let slots_and_tones = async {
        let slots = steps
            .detect_template_photos
            .run(async {
                let slots = detect_photo_slots(mcp, read).await?;
                steps.detect_template_photos.detail(format!("{} ô ảnh", slots.slot_names.len()));
                Ok(slots)
            })
            .await?;
        if slots.slot_names.is_empty() {
            steps.measure_template_tones.skip();
            return Ok((slots, Default::default()));
        }
        let tones = steps
            .measure_template_tones
            .run(async {
                let tones = measure_slot_tones(design_id, read, &slots).await?;
                let measured = tones.tones.values().filter(|t| t.is_some()).count();
                steps.measure_template_tones.detail(format!("{measured}/{} ô", slots.slot_names.len()));
                Ok(tones)
            })
            .await?;
        anyhow::Ok((slots, tones))
    };
    let text_plan = steps.read_content.run(async {
        let plan = plan_texts(design_id, &texts, content, sides).await?;
        steps.read_content.detail(format!("{} ô chữ", plan.text_fields.len()));
        Ok(plan)
    });
    let (slots_and_tones, text_plan) = tokio::join!(slots_and_tones, text_plan);
    let ((slots, tones), text_plan) = (slots_and_tones?, text_plan?);
    let parsed = parse_image_slots(&slots.slot_names);
    let mut warnings = read.warnings.clone();
    warnings.extend(parsed.warnings);
    warnings.extend(tones.warnings);
    if parsed.slots.is_empty() {
        warnings.push(NO_TEMPLATE_PHOTOS.to_string());
    }
    Ok(TemplatePlan {
        mode: OrderMode::Edit,
        text_fields: text_plan.text_fields,
        field_labels: Some(text_plan.field_labels),
        copies: text_plan.copies,
        unmatched: text_plan.unmatched,
        template_map: Some(text_plan.template_map),
        image_slots: parsed.slots,
        slot_elements: Some(slots.slot_elements),
        slot_tones: Some(tones.tones),
        template_title: Some(read.title.clone()),
        warnings,
    })
}

/// No-label mode with measured sample tones: tone decides; otherwise themes/quality as before.
fn assign(plan: &TemplatePlan, photos: &[OrderPhoto]) -> OrderAssignment {
    let classified: Vec<ClassifiedPhoto> = photos
        .iter()
        .map(|p| ClassifiedPhoto { id: p.id.clone(), theme: p.theme.clone(), quality: p.quality, orientation: p.orientation, order: p.order })
        .collect();
    let slot_tones = plan.slot_tones.as_ref();
    let use_tone = plan.mode == OrderMode::Edit && slot_tones.is_some_and(|t| t.values().any(Option::is_some));
    if !use_tone {
        return assign_photos(&plan.image_slots, &classified).into();
    }
    let slots: Vec<TonedSlot> = plan
        .image_slots
        .iter()
        .map(|s| TonedSlot { slot: s.clone(), tone: slot_tones.and_then(|t| t.get(&s.name).copied().flatten()) })
        .collect();
    let toned: Vec<TonedPhoto> = classified
        .into_iter()
        .zip(photos)
        .filter_map(|(photo, p)| p.tone.map(|tone| TonedPhoto { photo, tone }))
        .collect();
    assign_photos_by_tone(&slots, &toned).into()
}

fn round2(x: f64) -> f64 {
    (x * 100.0 + 0.5).floor() / 100.0
}

fn tone_review(order: &Order) -> Option<ToneReview> {
    let slot_tones = order.slot_tones.as_ref()?;
    let measured: Vec<(&ImageSlot, Tone)> =
        order.image_slots.iter().filter_map(|s| slot_tones.get(&s.name).copied().flatten().map(|t| (s, t))).collect();
    if measured.is_empty() || order.photos.is_empty() || order.photos.iter().any(|p| p.tone.is_none()) {
        return None;
    }
    let photo_tones: Vec<(&str, Tone)> = order.photos.iter().filter_map(|p| p.tone.map(|t| (p.id.as_str(), t))).collect();
    let fit = measured
        .iter()
        .map(|(slot, t)| {
            let row = photo_tones.iter().map(|(id, pt)| (id.to_string(), (round2(tone_distance(t, pt)), is_tone_mismatch(t, pt)))).collect();
            (slot.name.clone(), row)
        })
        .collect();
    Some(ToneReview {
        slots: measured.iter().map(|(s, t)| (s.name.clone(), describe_tone(t))).collect(),
        photos: photo_tones.iter().map(|(id, t)| (id.to_string(), describe_tone(t))).collect(),
        fit,
    })
}

/// Slots whose final photo still differs in tone from the sample, as readable lines.
fn tone_mismatch_report(order: &Order, assignments: &BTreeMap<String, String>) -> Vec<String> {
    order
        .image_slots
        .iter()
        .filter_map(|slot| {
            let t = order.slot_tones.as_ref()?.get(&slot.name).copied().flatten()?;
            let photo = order.photos.iter().find(|p| Some(&p.id) == assignments.get(&slot.name))?;
            let pt = photo.tone?;
            is_tone_mismatch(&t, &pt)
                .then(|| format!("{} (Phần {}): mẫu {}, ảnh này {}", photo.original_name, slot.slide, describe_tone(&t), describe_tone(&pt)))
        })
        .collect()
}

pub fn to_review_model(order: &Order) -> anyhow::Result<OrderReview> {
    let photos = order
        .photos
        .iter()
        .map(|p| Ok(ReviewPhoto { photo: p.clone(), thumb_path: photo_path(&order.id, &p.id, PhotoKind::Thumb)? }))
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(OrderReview {
        order_id: order.id.clone(),
        design_id: order.design_id.clone(),
        mode: order.mode,
        field_labels: order.field_labels.clone().unwrap_or_default(),
        text_fields: order.text_fields.clone(),
        image_slots: order.image_slots.clone(),
        copies: order
            .copies
            .iter()
            .map(|c| ReviewCopy {
                side: c.side,
                values: c.values.clone(),
                label: c.side.label().to_string(),
                missing: find_missing_fields(&order.text_fields, &c.values),
            })
            .collect(),
        photos,
        assignment: order.assignment.clone(),
        tone: tone_review(order),
        unmatched: order.unmatched.clone(),
        content_checks: order.content_checks.clone(),
        template_map: order.template_map,
        photo_links: order.photo_links.clone(),
        photo_source: order.photo_source,
        warnings: order.warnings.clone(),
    })
}

// ---------- filling ----------

/// Title of a new design, e.g. "Nga & Dương - Bản chung"; without both names the fallback plus today's date.
pub fn design_title(values: &BTreeMap<String, String>, side: CopySide, fallback_name: Option<&str>) -> String {
    let names: Vec<&str> =
        ["bride_name", "groom_name"].iter().filter_map(|k| values.get(*k)).map(String::as_str).filter(|n| !n.trim().is_empty()).collect();
    let label = side.label();
    if names.len() == 2 {
        format!("{} & {} - {label}", names[0], names[1])
    } else {
        let fallback = fallback_name.filter(|n| !n.is_empty()).unwrap_or("Thiệp cưới");
        format!("{fallback} - {label} - {}", chrono::Local::now().format("%-d/%-m/%Y"))
    }
}

static EXTENSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.[^.]+$").expect("valid regex"));

/// Canva asset name of a photo: its file name with a ".jpg" extension.
pub fn upload_name(original_name: &str) -> String {
    let base = original_name.rsplit('/').next().unwrap_or(original_name);
    format!("{}.jpg", EXTENSION.replace(base, ""))
}

/// Bytes to upload for a photo. Drive photos were analysed from a compressed preview, so the full-size
/// original is fetched now (only for photos actually used); the preview is the fallback if that fails.
async fn upload_bytes(order_id: &str, photo: &OrderPhoto) -> anyhow::Result<Vec<u8>> {
    let preview = photo_path(order_id, &photo.id, PhotoKind::Full)?;
    let read_preview = || async { tokio::fs::read(&preview).await.with_context(|| format!("Không đọc được ảnh {}", preview.display())) };
    let Some(drive_ref) = &photo.drive_ref else { return read_preview().await };
    let original = match download_drive_original(drive_ref, &order_dir(order_id)).await {
        Ok(path) => path,
        Err(error) => {
            eprintln!("[drive] Không tải được ảnh gốc \"{}\", dùng bản xem trước: {error:#}", photo.original_name);
            return read_preview().await;
        }
    };
    let converted = to_upload_jpeg(&original, UPLOAD_SIZE).await;
    let _ = tokio::fs::remove_file(&original).await; // downloaded by us into the order folder
    match converted {
        Ok((bytes, _, _)) => Ok(bytes),
        Err(error) => {
            eprintln!("[drive] Không tải được ảnh gốc \"{}\", dùng bản xem trước: {error:#}", photo.original_name);
            read_preview().await
        }
    }
}

/// Step 2: upload the chosen photos once, then create one new Canva design per copy.
pub async fn fill_order(order_id: &str, edits: FillEdits, mcp: &McpSession, tx: &ProgressTx) -> anyhow::Result<FillResult> {
    let [upload_step, create_step, check_step] = StepTracker::plan(tx, steps::FILL);
    let mut order = load_order(order_id).await?;
    let slot_names: HashSet<&str> = order.image_slots.iter().map(|s| s.name.as_str()).collect();
    let photo_ids: HashSet<&str> = order.photos.iter().map(|p| p.id.as_str()).collect();
    let assignments: BTreeMap<String, String> = edits
        .assignments
        .iter()
        .filter(|(slot, photo)| slot_names.contains(slot.as_str()) && photo_ids.contains(photo.as_str()))
        .map(|(s, p)| (s.clone(), p.clone()))
        .collect();
    let copies: Vec<SideValues> = order
        .copies
        .iter()
        .map(|original| {
            let edited = edits.copies.iter().find(|c| c.side == original.side);
            let values = order
                .text_fields
                .iter()
                .map(|f| {
                    let value = edited.and_then(|e| e.values.get(f)).or_else(|| original.values.get(f)).cloned().unwrap_or_default();
                    (f.clone(), value)
                })
                .collect();
            SideValues { side: original.side, values }
        })
        .collect();

    let mut used_photo_ids: Vec<String> = Vec::new();
    for id in assignments.values() {
        if !used_photo_ids.contains(id) {
            used_photo_ids.push(id.clone());
        }
    }
    let to_upload: Vec<OrderPhoto> =
        order.photos.iter().filter(|p| used_photo_ids.contains(&p.id) && p.canva_asset_id.is_none()).cloned().collect();
    if to_upload.is_empty() {
        upload_step.skip();
    } else {
        let total = to_upload.len();
        let finished = AtomicUsize::new(0);
        let uploads = upload_step.run(async {
            upload_step.count(0, total);
            let results: Vec<(String, anyhow::Result<String>)> = futures::stream::iter(&to_upload)
                .map(|photo| {
                    let finished = &finished;
                    let step = &upload_step;
                    async move {
                        let uploaded = async { upload_asset(&upload_name(&photo.original_name), upload_bytes(order_id, photo).await?).await }.await;
                        if uploaded.is_ok() {
                            step.count(finished.fetch_add(1, Ordering::Relaxed) + 1, total);
                        }
                        (photo.id.clone(), uploaded)
                    }
                })
                .buffer_unordered(UPLOAD_CONCURRENCY)
                .collect()
                .await;
            Ok(results)
        });
        let results = uploads.await?;
        let mut first_error = None;
        for (id, uploaded) in results {
            match uploaded {
                Ok(asset_id) => {
                    if let Some(photo) = order.photos.iter_mut().find(|p| p.id == id) {
                        photo.canva_asset_id = Some(asset_id);
                    }
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        save_order(&order).await?; // cache uploaded asset IDs so a retry does not re-upload them
        if let Some(error) = first_error {
            upload_step.fail(format!("{error:#}"));
            return Err(error);
        }
    }

    let slot_assets: BTreeMap<String, String> = assignments
        .iter()
        .filter_map(|(slot, photo_id)| {
            order.photos.iter().find(|p| &p.id == photo_id).and_then(|p| p.canva_asset_id.clone()).map(|a| (slot.clone(), a))
        })
        .collect();
    let mut designs = Vec::new();
    let mut fill_warnings = Vec::new();
    let mut text_issues = Vec::new();
    let total = copies.len();
    create_step
        .run(async {
            for (k, copy) in copies.iter().enumerate() {
                create_step.detail(format!("bản {}/{total}", k + 1));
                let label = copy.side.label().to_string();
                let missing = find_missing_fields(&order.text_fields, &copy.values);
                if order.mode == OrderMode::Edit {
                    // Same sample photo can sit in several frames: fill every element of the slot.
                    let mut photo_fills = BTreeMap::new();
                    for (slot, asset_id) in &slot_assets {
                        for element_id in order.slot_elements.as_ref().and_then(|e| e.get(slot)).into_iter().flatten() {
                            photo_fills.insert(element_id.clone(), asset_id.clone());
                        }
                    }
                    let text_changes = copy.values.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
                    let edited = create_edited_copy(
                        mcp,
                        &EditedCopyInput {
                            template_id: order.design_id.clone(),
                            title: design_title(&copy.values, copy.side, order.template_title.as_deref()),
                            text_changes,
                            photo_fills,
                        },
                    )
                    .await?;
                    fill_warnings.extend(edited.warnings.iter().map(|w| format!("{label}: {w}")));
                    text_issues.extend(edited.text_issues.iter().map(|w| if total > 1 { format!("{label}: {w}") } else { w.clone() }));
                    designs.push(FilledDesign { side: copy.side, label, missing, edit_url: Some(edited.edit_url.clone()), url: Some(edited.edit_url) });
                } else {
                    let design =
                        create_design_autofill(&order.design_id, &design_title(&copy.values, copy.side, None), &build_autofill_data(&copy.values, &slot_assets))
                            .await?;
                    let edit_url = design.urls.as_ref().and_then(|u| u.edit_url.clone()).or_else(|| design.url.clone());
                    designs.push(FilledDesign { side: copy.side, label, missing, edit_url, url: design.url });
                }
            }
            Ok(())
        })
        .await?;

    // The written text is compared with what Canva returned while each copy is created (no-label mode only).
    if order.mode == OrderMode::Edit {
        check_step.start();
        if text_issues.is_empty() {
            check_step.done();
        } else {
            check_step.done_with(format!("{} chỗ cần xem", text_issues.len()));
        }
    } else {
        check_step.skip();
    }

    order.copies = copies;
    order.assignment.assignments = assignments.clone();
    save_order(&order).await?;

    let used: HashSet<&str> = used_photo_ids.iter().map(String::as_str).collect();
    let unused_photos = order
        .photos
        .iter()
        .filter(|p| !used.contains(p.id.as_str()))
        .map(|p| Ok(UnusedPhoto { id: p.id.clone(), name: p.original_name.clone(), thumb_path: photo_path(&order.id, &p.id, PhotoKind::Thumb)? }))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let mut warnings = order.warnings.clone();
    warnings.extend(fill_warnings);
    Ok(FillResult {
        designs,
        content_checks: order.content_checks.clone(),
        unmatched: order.unmatched.clone(),
        empty_slots: order.image_slots.iter().map(|s| s.name.clone()).filter(|s| !assignments.contains_key(s)).collect(),
        tone_mismatch: tone_mismatch_report(&order, &assignments),
        text_issues,
        unused_photos,
        warnings,
    })
}

// ---------- paper invitation OCR ----------

/// Reads the information printed on photos of a paper invitation (JPG, PNG, WEBP or HEIC; at most six),
/// so the user can pick which items to keep. The files are only read.
pub async fn read_card(paths: &[PathBuf]) -> anyhow::Result<Vec<CardItem>> {
    if paths.is_empty() {
        anyhow::bail!("Chưa chọn ảnh thiệp.");
    }
    if paths.len() > MAX_CARD_IMAGES {
        anyhow::bail!("Chọn tối đa {MAX_CARD_IMAGES} ảnh thiệp.");
    }
    let images = try_join_all(paths.iter().map(|path| async move {
        to_upload_jpeg(path, CARD_OCR_SIZE)
            .await
            .map(|(bytes, _, _)| bytes)
            .map_err(|_| anyhow!("Không đọc được ảnh \"{}\". Hãy dùng ảnh JPG, PNG, WEBP hoặc HEIC.", file_name(path)))
    }))
    .await?;
    read_invitation_card(&images).await
}
