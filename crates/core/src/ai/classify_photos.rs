//! Groups the customer's photos into themes (outfit/setting) and scores them, in one Gemini request.
use crate::ai::gemini::{GeminiPart, generate_json};
use crate::canva::design_structure::js_number;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoClass {
    pub theme: String,
    pub quality: i32,
}

const FALLBACK_THEME: &str = "khác";
const FALLBACK_QUALITY: i32 = 5;

fn fallback() -> PhotoClass {
    PhotoClass { theme: FALLBACK_THEME.to_string(), quality: FALLBACK_QUALITY }
}

pub const PROMPT: &str = "Đây là ảnh cưới khách gửi để làm thiệp/slide. Với MỖI ảnh (đánh số theo nhãn \"Ảnh #n\"), trả về:\n\
- theme: nhãn ngắn tiếng Việt cho bộ ảnh, dựa trên trang phục và bối cảnh chụp (ví dụ \"áo dài đỏ\", \"váy cưới trắng - studio\", \"biển\"). Các ảnh cùng bộ phải dùng CÙNG MỘT nhãn y hệt.\n\
- quality: điểm 1-10 cho mức độ đẹp để in thiệp (nét, ánh sáng, biểu cảm, bố cục). Ảnh mờ, nhắm mắt, lệch khung điểm thấp.";

pub static SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "photos": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "index": { "type": "integer" },
                        "theme": { "type": "string" },
                        "quality": { "type": "integer", "minimum": 1, "maximum": 10 },
                    },
                    "required": ["index", "theme", "quality"],
                },
            },
        },
        "required": ["photos"],
    })
});

/// JavaScript `Math.round` (halves round towards +infinity).
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// Normalises Gemini output into one entry per photo (index 1..count), filling gaps with a fallback.
pub fn normalize_classification(raw: &Value, count: usize) -> Vec<PhotoClass> {
    let mut result: Vec<PhotoClass> = (0..count).map(|_| fallback()).collect();
    for item in raw.get("photos").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let i = js_number(item.get("index")) - 1.0;
        if !i.is_finite() || i.fract() != 0.0 || i < 0.0 || i >= count as f64 {
            continue;
        }
        let theme = match item.get("theme").and_then(Value::as_str) {
            Some(t) if !t.trim().is_empty() => t.trim().to_lowercase(),
            _ => FALLBACK_THEME.to_string(),
        };
        let q = js_number(item.get("quality"));
        let q = if q.is_nan() || q == 0.0 { f64::from(FALLBACK_QUALITY) } else { q };
        let quality = js_round(q).clamp(1.0, 10.0) as i32;
        result[i as usize] = PhotoClass { theme, quality };
    }
    result
}

/// Classifies all thumbnails (JPEG bytes) in a single Gemini request.
pub async fn classify_photos(thumbnails: &[Vec<u8>]) -> anyhow::Result<Vec<PhotoClass>> {
    if thumbnails.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = vec![GeminiPart::Text(PROMPT.to_string())];
    for (i, thumb) in thumbnails.iter().enumerate() {
        input.push(GeminiPart::Text(format!("Ảnh #{}", i + 1)));
        input.push(GeminiPart::Image { data: thumb.clone(), mime_type: "image/jpeg".to_string() });
    }
    let raw: Value = generate_json(input, SCHEMA.clone()).await?;
    Ok(normalize_classification(&raw, thumbnails.len()))
}
