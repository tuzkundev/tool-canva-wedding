//! Reads the information printed on photos of a paper invitation (card OCR) in one Gemini request.
use crate::ai::gemini::{GeminiPart, generate_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::LazyLock;

/// One piece of information printed on a paper invitation, e.g. { label: "Cô dâu", value: "Nguyễn Thị Lan" }.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardItem {
    pub label: String,
    pub value: String,
}

pub const PROMPT: &str = "Đây là ảnh chụp thiệp cưới giấy khách gửi (có thể gồm mặt trước, mặt sau, phong bì). Đọc toàn bộ chữ trên thiệp và liệt kê từng thông tin riêng của đám cưới này.\n\
Mỗi thông tin là một mục gồm:\n\
- label: tên ngắn tiếng Việt của thông tin, nói rõ của nhà gái hay nhà trai nếu thiệp ghi rõ. Ví dụ \"Cô dâu\", \"Chú rể\", \"Bố cô dâu\", \"Mẹ chú rể\", \"Ngày cưới (dương lịch)\", \"Ngày cưới (âm lịch)\", \"Giờ đón khách nhà gái\", \"Lễ vu quy\", \"Lễ thành hôn\", \"Địa điểm tiệc nhà trai\", \"Địa chỉ nhà gái\".\n\
- value: chữ in trên thiệp, chép nguyên văn, đủ dấu tiếng Việt, giữ đúng chính tả tên riêng. Không suy đoán, không tự tính ngày âm. Chữ mờ không đọc chắc được thì bỏ qua mục đó.\n\
Quy tắc:\n\
- Mỗi ý một mục. Một sự kiện có ngày, giờ, địa điểm thì tách thành các mục riêng.\n\
- Bỏ qua câu trang trí và lời mời chung chung (ví dụ \"Trân trọng kính mời\", \"Hạnh phúc trăm năm\", chữ Hỷ), số thứ tự, tên nhà in, mã QR.\n\
- Các ảnh là cùng một thiệp: thông tin trùng nhau giữa các ảnh chỉ ghi một lần.\n\
- Ảnh không phải thiệp cưới hoặc không có chữ đọc được thì trả về danh sách rỗng.";

pub static SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "label": { "type": "string" }, "value": { "type": "string" } },
                    "required": ["label", "value"],
                },
            },
        },
        "required": ["items"],
    })
});

/// Keeps items with a text value, trims them and drops exact duplicates (ignoring case).
pub fn normalize_card_items(raw: &Value) -> Vec<CardItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for item in raw.get("items").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let text = |key: &str| item.get(key).and_then(Value::as_str).map(|s| s.trim().to_string()).unwrap_or_default();
        let (label, value) = (text("label"), text("value"));
        let key = format!("{}\n{}", label.to_lowercase(), value.to_lowercase());
        if value.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        items.push(CardItem { label: if label.is_empty() { "Thông tin".to_string() } else { label }, value });
    }
    items
}

/// Reads the information printed on photos (JPEG bytes) of one paper invitation in a single Gemini request.
pub async fn read_invitation_card(images: &[Vec<u8>]) -> anyhow::Result<Vec<CardItem>> {
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = vec![GeminiPart::Text(PROMPT.to_string())];
    for (i, image) in images.iter().enumerate() {
        input.push(GeminiPart::Text(format!("Ảnh thiệp #{}", i + 1)));
        input.push(GeminiPart::Image { data: image.clone(), mime_type: "image/jpeg".to_string() });
    }
    let raw: Value = generate_json(input, SCHEMA.clone()).await?;
    Ok(normalize_card_items(&raw))
}
