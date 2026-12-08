//! No-label mode: the AI reads every text box of the template (its sample text tells what it is) and
//! decides the new text for each copy from the customer's content.
use crate::ai::extract_content::{CopySide, WEDDING_RULES, describe_sides, items, normalize_unmatched, raw_copy_for, side_names};
use crate::ai::gemini::{GeminiPart, generate_json};
use crate::canva::design_structure::TemplateText;
use crate::lunar::date_facts::DateFact;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappedCopy {
    pub side: CopySide,
    pub changes: BTreeMap<String, String>,
    pub unfilled: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextMapping {
    pub copies: Vec<MappedCopy>,
    pub unmatched: Vec<String>,
}

/// `id | trang N | "sample text"` (sample as JSON, like `JSON.stringify`).
pub(crate) fn box_line(t: &TemplateText) -> String {
    let quoted = serde_json::to_string(&t.text).unwrap_or_else(|_| format!("\"{}\"", t.text));
    format!("{} | trang {} | {}", t.element_id, t.page, quoted)
}

pub fn build_prompt(content: &str, texts: &[TemplateText], facts: &[DateFact], sides: &[CopySide]) -> String {
    let boxes = texts.iter().map(box_line).collect::<Vec<_>>().join("\n");
    let date_table = if facts.is_empty() {
        "- (khách không ghi ngày dương lịch nào)".to_string()
    } else {
        facts.iter().map(|f| format!("- {}: {}, âm lịch {}", f.solar, f.weekday, f.lunar)).collect::<Vec<_>>().join("\n")
    };
    let mut lines: Vec<String> = vec![
        "Bạn là trợ lý điền thiệp cưới tiếng Việt. Template dưới đây đang chứa thông tin của một cặp đôi MẪU.".into(),
        "Mỗi dòng là một ô chữ: mã ô | trang | chữ mẫu hiện tại. Chữ mẫu cho biết ô đó là gì (tên, ngày, giờ, địa điểm...).".into(),
        format!("Hãy quyết định chữ mới cho từng ô, cho đúng {} bản: {}.", sides.len(), describe_sides(sides)),
        "Quy tắc:".into(),
    ];
    lines.extend(WEDDING_RULES.iter().map(|r| r.to_string()));
    lines.extend([
        "- Chỉ thay những ô chứa thông tin riêng của cặp mẫu: tên cô dâu chú rể, tên bố mẹ, ngày, thứ, ngày âm, giờ, địa điểm, địa chỉ, lời mời có tên, câu chuyện tình yêu, các mốc timeline, email, số điện thoại.".into(),
        "- Giữ nguyên các ô tiêu đề và trang trí chung (ví dụ \"save the date\", \"Join us\", \"Chạm để mở\", \"Location\", \"Timeline\", \"Quay lại\"): KHÔNG đưa vào changes.".into(),
        "- Viết theo đúng kiểu của chữ mẫu: cùng định dạng ngày (ví dụ \"21.12.2026\" hay \"21 Tháng 12 năm 2026\"), cùng cách viết hoa, cùng dấu nối (\"&\" hay \"-\"), cùng tiền tố như \"(Tức ngày ...)\".".into(),
        "- Tên cặp đôi: viết cùng độ dài với chữ mẫu. Nếu chữ mẫu chỉ là tên gọi (ví dụ \"Queendy & Linda\", \"Ngoc Anh - Duc Luong\") thì dùng TÊN GỌI của cô dâu, chú rể (bỏ họ và tên đệm, giữ số chữ tương tự chữ mẫu, ví dụ \"Loan & Giang\" hoặc \"Phương Loan - Trường Giang\"). Chỉ dùng họ tên đầy đủ khi chữ mẫu là họ tên đầy đủ. Giữ thứ tự cô dâu/chú rể như chữ mẫu.".into(),
        "- LUÔN viết tiếng Việt có dấu đầy đủ (ví dụ \"Phương Loan\", \"Nhà văn hóa xã Đà Bắc\"), kể cả khi chữ mẫu viết không dấu. Tuyệt đối không bỏ dấu.".into(),
        "- Thứ trong tuần và ngày âm lịch: CHỈ lấy từ bảng ngày do hệ thống tính bên dưới, không tự tính.".into(),
        "- Không suy đoán thông tin khách không nói rõ (ví dụ nơi hai bạn gặp nhau, năm quen nhau): địa chỉ tổ chức cưới KHÔNG phải nơi gặp nhau. Không xóa bớt một phần chữ mẫu để né thông tin thiếu (ví dụ bỏ địa chỉ email rồi để câu cụt).".into(),
        "- Ô chứa thông tin riêng nhưng khách không cung cấp (ví dụ email, một mốc timeline không có, đoạn câu chuyện tình yêu hoặc lời nhắn của cặp mẫu có mốc ngày, địa danh, kỷ niệm riêng): không bịa, ghi mã ô vào unfilled để người dùng tự sửa.".into(),
        "- Thông tin khách gửi mà không có ô nào phù hợp thì ghi vào unmatched (mỗi ý một dòng ngắn). Link ảnh và câu hỏi trống của form không ghi vào unmatched.".into(),
        String::new(),
        "Bảng ngày do hệ thống tính:".into(),
        date_table,
        String::new(),
        "Các ô chữ của template:".into(),
        boxes,
        String::new(),
        "Nội dung khách gửi:".into(),
        "\"\"\"".into(),
        content.to_string(),
        "\"\"\"".into(),
    ]);
    lines.join("\n")
}

pub fn build_schema(ids: &[String], sides: &[CopySide]) -> Value {
    json!({
        "type": "object",
        "properties": {
            "copies": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "side": { "type": "string", "enum": side_names(sides) },
                        "changes": {
                            "type": "array",
                            "items": { "type": "object", "properties": { "id": { "type": "string", "enum": ids }, "text": { "type": "string" } }, "required": ["id", "text"] },
                        },
                        "unfilled": { "type": "array", "items": { "type": "string", "enum": ids } },
                    },
                    "required": ["side", "changes", "unfilled"],
                },
            },
            "unmatched": { "type": "array", "items": { "type": "string" } },
        },
        "required": ["copies", "unmatched"],
    })
}

/// Keeps only known boxes, drops "changes" that equal the sample text, one copy per requested side.
pub fn normalize_text_mapping(raw: &Value, texts: &[TemplateText], sides: &[CopySide]) -> TextMapping {
    let original: HashMap<&str, &str> = texts.iter().map(|t| (t.element_id.as_str(), t.text.as_str())).collect();
    let copies = sides
        .iter()
        .map(|&side| {
            let raw_copy = raw_copy_for(raw, side, sides.len() == 1);
            let mut changes = BTreeMap::new();
            for change in items(raw_copy.and_then(|c| c.get("changes"))) {
                let (Some(id), Some(text)) = (change.get("id").and_then(Value::as_str), change.get("text").and_then(Value::as_str)) else { continue };
                if let Some(sample) = original.get(id) {
                    if !id.is_empty() && !text.trim().is_empty() && text != *sample {
                        changes.insert(id.to_string(), text.to_string());
                    }
                }
            }
            let mut unfilled: Vec<String> = Vec::new();
            for id in items(raw_copy.and_then(|c| c.get("unfilled"))).iter().filter_map(Value::as_str) {
                if original.contains_key(id) && !changes.contains_key(id) && !unfilled.iter().any(|u| u == id) {
                    unfilled.push(id.to_string());
                }
            }
            MappedCopy { side, changes, unfilled }
        })
        .collect();
    TextMapping { copies, unmatched: normalize_unmatched(raw) }
}

/// Asks Gemini for the new text of every template box, per copy.
pub async fn map_template_text(content: &str, texts: &[TemplateText], facts: &[DateFact], sides: &[CopySide]) -> anyhow::Result<TextMapping> {
    if texts.is_empty() || content.trim().is_empty() {
        return Ok(normalize_text_mapping(&json!({}), texts, sides));
    }
    let ids: Vec<String> = texts.iter().map(|t| t.element_id.clone()).collect();
    let raw: Value = generate_json(vec![GeminiPart::Text(build_prompt(content, texts, facts, sides))], build_schema(&ids, sides)).await?;
    Ok(normalize_text_mapping(&raw, texts, sides))
}
