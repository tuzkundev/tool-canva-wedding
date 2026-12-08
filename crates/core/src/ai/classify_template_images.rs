//! No-label mode: decides which images of a template are sample wedding photos (to replace with the
//! customer's photos) and which are decoration (frames, flowers, backgrounds, icons) to keep.
use crate::ai::gemini::{GeminiPart, generate_json};
use crate::canva::design_structure::js_number;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateImageInfo {
    pub media_id: String,
    pub thumbnail: Option<Vec<u8>>,
    /// Canva's automatic tags for the image, e.g. "wedding", "frame".
    pub smart_tags: Vec<String>,
    /// Uploaded by the template owner (otherwise it comes from the Canva library, photo or graphic).
    pub own_upload: bool,
    /// Sits in a Canva Frame or photo grid, i.e. a placeholder made for a photo.
    pub in_photo_holder: bool,
}

pub const PROMPT: &str = "Đây là các ảnh đang nằm trong một template thiệp cưới online. Với MỖI ảnh (đánh số \"Ảnh #n\"), cho biết kind:\n\
- \"photo\": ảnh chụp người thật làm ảnh mẫu của cặp đôi (cô dâu, chú rể, cặp đôi, ảnh cưới, ảnh kỷ niệm) cần thay bằng ảnh của khách.\n\
- \"decor\": mọi thứ còn lại: khung viền, hoa lá, họa tiết, nền, icon, hình vẽ, lịch, chữ dạng ảnh, ảnh minh họa không có người thật.\n\
Quyết định theo NỘI DUNG ảnh: có người thật được chụp (kể cả ảnh đen trắng, ảnh stock của Canva, ảnh chụp tay đôi trong khung tranh) thì là \"photo\". Ảnh mẫu có thể do chủ template tự tải lên hoặc lấy từ thư viện Canva, cả hai đều có thể là ảnh mẫu.\n\
Gợi ý kèm mỗi ảnh: \"nằm trong khung/lưới ảnh\" nghĩa là ảnh được đặt trong khung ảnh (Frame) hoặc lưới ảnh của Canva, rất thường là ảnh mẫu cần thay. Thẻ là nhãn Canva tự gắn. Khung rỗng, giấy, hoa, icon, nền họa tiết là \"decor\".";

pub static SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "images": {
                "type": "array",
                "items": { "type": "object", "properties": { "index": { "type": "integer" }, "kind": { "type": "string", "enum": ["photo", "decor"] } }, "required": ["index", "kind"] },
            },
        },
        "required": ["images"],
    })
});

/// Media IDs judged to be sample photos. Anything the AI did not label "photo" is kept as decoration.
pub fn normalize_image_kinds(raw: &Value, images: &[TemplateImageInfo]) -> HashSet<String> {
    let mut photos = HashSet::new();
    for item in raw.get("images").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let n = js_number(item.get("index")) - 1.0;
        if !(n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n < images.len() as f64) {
            continue;
        }
        if item.get("kind").and_then(Value::as_str) == Some("photo") {
            photos.insert(images[n as usize].media_id.clone());
        }
    }
    photos
}

/// "nằm trong khung/lưới ảnh; tự tải lên; thẻ: wedding, frame".
fn hints(image: &TemplateImageInfo) -> String {
    let tags = if image.smart_tags.is_empty() {
        String::new()
    } else {
        format!("thẻ: {}", image.smart_tags.iter().take(8).cloned().collect::<Vec<_>>().join(", "))
    };
    [
        if image.in_photo_holder { "nằm trong khung/lưới ảnh" } else { "ảnh rời" }.to_string(),
        if image.own_upload { "tự tải lên" } else { "thư viện Canva" }.to_string(),
        tags,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("; ")
}

/// Asks Gemini which template images (PNG thumbnails) are sample photos; images without a thumbnail are skipped.
pub async fn classify_template_images(images: &[TemplateImageInfo]) -> anyhow::Result<HashSet<String>> {
    let with_thumbs: Vec<TemplateImageInfo> = images.iter().filter(|i| i.thumbnail.is_some()).cloned().collect();
    if with_thumbs.is_empty() {
        return Ok(HashSet::new());
    }
    let mut input = vec![GeminiPart::Text(PROMPT.to_string())];
    for (i, image) in with_thumbs.iter().enumerate() {
        input.push(GeminiPart::Text(format!("Ảnh #{} ({})", i + 1, hints(image))));
        if let Some(thumbnail) = &image.thumbnail {
            input.push(GeminiPart::Image { data: thumbnail.clone(), mime_type: "image/png".to_string() });
        }
    }
    let raw: Value = generate_json(input, SCHEMA.clone()).await?;
    Ok(normalize_image_kinds(&raw, &with_thumbs))
}
