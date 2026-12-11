//! Reads the customer's content (free message or form data) into the template's text fields, per copy.
use crate::ai::gemini::{GeminiPart, generate_json};
use crate::canva::design_structure::truthy;
use crate::fields::is_lunar_field;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

/// Which invitation copy: one shared copy, or one for each family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopySide {
    Chung,
    NhaGai,
    NhaTrai,
}

impl CopySide {
    pub fn as_str(self) -> &'static str {
        match self {
            CopySide::Chung => "chung",
            CopySide::NhaGai => "nha_gai",
            CopySide::NhaTrai => "nha_trai",
        }
    }

    /// Label shown to the user ("Bản chung", "Nhà gái", "Nhà trai").
    pub fn label(self) -> &'static str {
        match self {
            CopySide::Chung => "Bản chung",
            CopySide::NhaGai => "Nhà gái",
            CopySide::NhaTrai => "Nhà trai",
        }
    }
}

/// The invitations to create from what the user ticked: the ticked families in a fixed order
/// (Nhà gái, Nhà trai), or the single shared copy when no family is ticked.
pub fn normalize_sides(chosen: &[CopySide]) -> Vec<CopySide> {
    let families: Vec<CopySide> = [CopySide::NhaGai, CopySide::NhaTrai].into_iter().filter(|s| chosen.contains(s)).collect();
    if families.is_empty() { vec![CopySide::Chung] } else { families }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedCopy {
    pub side: CopySide,
    pub values: BTreeMap<String, String>,
    pub solar_dates: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extraction {
    pub copies: Vec<ExtractedCopy>,
    pub unmatched: Vec<String>,
}

static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("valid regex"));

/// Rules shared by every prompt that fills a wedding invitation from customer content.
pub const WEDDING_RULES: [&str; 4] = [
    "- Chỉ dùng thông tin có trong nội dung khách. Không bịa. Không có thông tin thì để chuỗi rỗng.",
    "- Giữ nguyên văn chữ của khách, kể cả khi dài. Không rút gọn, không sửa chính tả tên riêng.",
    "- Bản \"nha_gai\" là thiệp nhà gái: gia đình chủ hôn, địa điểm, giờ, ngày là của nhà gái (lễ vu quy, tiệc/cỗ nhà gái). Bản \"nha_trai\" là thiệp nhà trai: của nhà trai (lễ thành hôn, tiệc nhà trai). Bản \"chung\" dùng thông tin chính của đơn.",
    "- Nếu nội dung là form dạng bảng có cột \"Nhà trai\" và \"Nhà gái\": thông tin ở cột Nhà trai thuộc bản nha_trai, cột Nhà gái thuộc bản nha_gai. Thông tin chỉ điền ở một cột nhưng là của chung (tên cô dâu, tên chú rể, câu chuyện tình yêu) thì dùng cho mọi bản. Dòng tên bố/mẹ: cột Nhà trai là bố/mẹ chú rể, cột Nhà gái là bố/mẹ cô dâu, và tên bố mẹ của cả hai bên dùng cho mọi bản.",
];

/// `"nha_gai" (Nhà gái), "nha_trai" (Nhà trai)`.
pub(crate) fn describe_sides(sides: &[CopySide]) -> String {
    sides.iter().map(|s| format!("\"{}\" ({})", s.as_str(), s.label())).collect::<Vec<_>>().join(", ")
}

pub fn build_prompt(content: &str, fields: &[String], sides: &[CopySide]) -> String {
    let mut lines: Vec<String> = vec![
        "Bạn là trợ lý điền thiệp cưới tiếng Việt. Đọc nội dung khách gửi (tin nhắn tự do hoặc dữ liệu form) và điền vào các trường của template.".into(),
        format!("Các trường cần điền (tên trường tiếng Anh, đoán ý nghĩa theo tên): {}.", fields.join(", ")),
        format!("Tạo đúng {} bản: {}.", sides.len(), describe_sides(sides)),
        "Quy tắc:".into(),
    ];
    lines.extend(WEDDING_RULES.iter().map(|r| r.to_string()));
    lines.extend([
        "- Trường có chữ \"ceremony\" là lễ chính (lễ thành hôn hoặc lễ vu quy); trường có chữ \"party\" là tiệc cưới/ăn cỗ. Trường có chữ \"map\" là link Google Maps tương ứng. Giờ giấc ghi đúng như khách viết, ví dụ \"Đón khách lúc 10h00, vào tiệc 10h30\".".into(),
        "- Ngày dương lịch hiển thị dạng DD.MM.YYYY. Với mỗi trường ngày dương lịch (tên chứa \"solar\"), ghi thêm vào solar_dates ngày đó dạng YYYY-MM-DD. Không tự tính ngày âm.".into(),
        "- Thông tin khách gửi mà không có trường nào phù hợp thì ghi vào unmatched (mỗi ý một dòng ngắn, tiếng Việt). Link ảnh (Google Drive, Google Photos) và câu hỏi trống của form không phải nội dung thiệp, không ghi vào unmatched.".into(),
        String::new(),
        "Nội dung khách gửi:".into(),
        "\"\"\"".into(),
        content.to_string(),
        "\"\"\"".into(),
    ]);
    lines.join("\n")
}

pub(crate) fn side_names(sides: &[CopySide]) -> Vec<&'static str> {
    sides.iter().map(|s| s.as_str()).collect()
}

pub fn build_schema(fields: &[String], sides: &[CopySide]) -> Value {
    json!({
        "type": "object",
        "properties": {
            "copies": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "side": { "type": "string", "enum": side_names(sides) },
                        "fields": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": { "name": { "type": "string", "enum": fields }, "value": { "type": "string" } },
                                "required": ["name", "value"],
                            },
                        },
                        "solar_dates": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": { "field": { "type": "string" }, "iso": { "type": "string", "description": "YYYY-MM-DD" } },
                                "required": ["field", "iso"],
                            },
                        },
                    },
                    "required": ["side", "fields", "solar_dates"],
                },
            },
            "unmatched": { "type": "array", "items": { "type": "string" } },
        },
        "required": ["copies", "unmatched"],
    })
}

// Couple names, parents and the love story are the same on every copy; venues, times and dates are per side.
static COMMON_FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(bride|groom)_(name|father|mother|parents?)$|^love_story$").expect("valid regex"));

/// Fills a common field that is empty in one copy from another copy that has it.
pub(crate) fn share_common_fields(copies: &mut [ExtractedCopy]) {
    if copies.len() < 2 {
        return;
    }
    let common: Vec<String> = copies[0].values.keys().filter(|f| COMMON_FIELD.is_match(f)).cloned().collect();
    for field in common {
        let known = copies.iter().filter_map(|c| c.values.get(&field)).find(|v| !v.is_empty()).cloned();
        if let Some(known) = known {
            for copy in copies.iter_mut() {
                let value = copy.values.entry(field.clone()).or_default();
                if value.is_empty() {
                    value.clone_from(&known);
                }
            }
        }
    }
}

pub(crate) fn items(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The AI copy for `side`; with a single requested side, the first AI copy whatever its label.
pub(crate) fn raw_copy_for(raw: &Value, side: CopySide, single: bool) -> Option<&Value> {
    let copies = items(raw.get("copies"));
    copies
        .iter()
        .find(|c| c.get("side").and_then(Value::as_str) == Some(side.as_str()))
        .or_else(|| if single { copies.first() } else { None })
}

/// Non-empty strings of the AI's `unmatched` list, trimmed.
pub(crate) fn normalize_unmatched(raw: &Value) -> Vec<String> {
    items(raw.get("unmatched"))
        .iter()
        .filter_map(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .collect()
}

/// Normalises Gemini output: drops unknown fields/sides, guarantees one copy per requested side.
pub fn normalize_extraction(raw: &Value, text_fields: &[String], sides: &[CopySide]) -> Extraction {
    let allowed: HashSet<&str> = text_fields.iter().map(String::as_str).collect();
    let mut copies: Vec<ExtractedCopy> = sides
        .iter()
        .map(|&side| {
            let raw_copy = raw_copy_for(raw, side, sides.len() == 1);
            let mut values: BTreeMap<String, String> = text_fields.iter().map(|f| (f.clone(), String::new())).collect();
            for item in items(raw_copy.and_then(|c| c.get("fields"))) {
                let name = item.get("name");
                if let (true, Some(name), Some(value)) = (truthy(name), name.and_then(Value::as_str), item.get("value").and_then(Value::as_str)) {
                    if allowed.contains(name) {
                        values.insert(name.to_string(), value.trim().to_string());
                    }
                }
            }
            let mut solar_dates = BTreeMap::new();
            for item in items(raw_copy.and_then(|c| c.get("solar_dates"))) {
                let field = item.get("field");
                if let (true, Some(field), Some(iso)) = (truthy(field), field.and_then(Value::as_str), item.get("iso").and_then(Value::as_str)) {
                    if allowed.contains(field) && ISO_DATE.is_match(iso.trim()) {
                        solar_dates.insert(field.to_string(), iso.trim().to_string());
                    }
                }
            }
            ExtractedCopy { side, values, solar_dates }
        })
        .collect();
    share_common_fields(&mut copies);
    Extraction { copies, unmatched: normalize_unmatched(raw) }
}

/// Asks Gemini to fill `text_fields` (lunar fields excluded: code computes them) for each side.
pub async fn extract_content(content: &str, text_fields: &[String], sides: &[CopySide]) -> anyhow::Result<Extraction> {
    let askable: Vec<String> = text_fields.iter().filter(|f| !is_lunar_field(f)).cloned().collect();
    if askable.is_empty() || content.trim().is_empty() {
        return Ok(normalize_extraction(&json!({}), text_fields, sides));
    }
    let raw: Value = generate_json(vec![GeminiPart::Text(build_prompt(content, &askable, sides))], build_schema(&askable, sides)).await?;
    Ok(normalize_extraction(&raw, text_fields, sides))
}
