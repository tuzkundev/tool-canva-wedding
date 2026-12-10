//! A customer form sent as a PDF (usually the same Google Sheet form, exported or printed).
//! Gemini reads the table, then the rows go through the same `sheet_to_text` as a Sheet link, so the
//! content the AI later extracts from looks exactly like a pasted Google Sheet form.
use std::path::Path;

use anyhow::Context;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ai::gemini::{GeminiPart, generate_json};
use crate::forms::sheet::sheet_to_text;

/// Gemini accepts inline files up to about 20 MB per request.
pub const MAX_PDF_BYTES: usize = 20 * 1024 * 1024;

const PROMPT: &str = "Đây là file PDF form thông tin thiệp cưới khách gửi, thường là một bảng (ví dụ các cột STT, Thông tin, Nhà trai, Nhà gái). Chép lại bảng đó thành danh sách dòng.
Quy tắc:
- Dòng đầu tiên là dòng tiêu đề cột của bảng. Mỗi dòng sau là một dòng của bảng, đủ số ô như dòng tiêu đề, theo đúng thứ tự cột.
- Chép nguyên văn chữ trong từng ô, đủ dấu tiếng Việt, giữ đúng chính tả tên riêng, số, ngày giờ. Không tóm tắt, không suy đoán, không tự điền.
- Ô trống thì ghi chuỗi rỗng. Ô có nhiều dòng thì nối các dòng bằng ký tự xuống dòng.
- Bảng kéo dài qua nhiều trang thì nối thành một bảng, dòng tiêu đề chỉ ghi một lần.
- Chữ nằm ngoài bảng mà là thông tin của đám cưới (ví dụ ghi chú) thì thêm thành dòng riêng ở cuối, ô đầu là \"Ghi chú\", ô thứ hai là nội dung.
- Bỏ qua tiêu đề trang, số trang, logo.
- File không có thông tin thiệp cưới nào thì trả về danh sách rỗng.";

#[derive(Debug, Default, Deserialize)]
pub struct RawPdfTable {
    #[serde(default)]
    pub rows: Vec<RawRow>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RawRow {
    #[serde(default)]
    pub cells: Vec<Value>,
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "rows": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "cells": { "type": "array", "items": { "type": "string" } } },
                    "required": ["cells"],
                },
            },
        },
        "required": ["rows"],
    })
}

/// Trims cells, drops non-string cells' content and rows whose cells are all empty.
pub fn normalize_pdf_rows(raw: RawPdfTable) -> Vec<Vec<String>> {
    raw.rows
        .into_iter()
        .map(|row| row.cells.into_iter().map(|c| c.as_str().map(str::trim).unwrap_or_default().to_string()).collect::<Vec<_>>())
        .filter(|cells| cells.iter().any(|c| !c.is_empty()))
        .collect()
}

/// The content-box text for a form read from `file_name`, in the same shape as a Google Sheet form.
pub fn pdf_form_text(file_name: &str, rows: &[Vec<String>]) -> String {
    format!(
        "Dữ liệu form của khách từ file PDF \"{file_name}\" (mỗi khối là một dòng của form, mỗi gạch đầu dòng là một cột):\n{}",
        sheet_to_text(rows)
    )
}

/// Reads a PDF form with Gemini and returns its content as Google Sheet form text.
pub async fn read_pdf_form(path: &Path) -> anyhow::Result<String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "form.pdf".into());
    let bytes = tokio::fs::read(path).await.with_context(|| format!("Không đọc được file \"{name}\"."))?;
    if !bytes.starts_with(b"%PDF") {
        anyhow::bail!("File \"{name}\" không phải file PDF.");
    }
    if bytes.len() > MAX_PDF_BYTES {
        anyhow::bail!("File \"{name}\" lớn hơn 20 MB, Gemini không đọc được. Hãy xuất lại PDF nhỏ hơn hoặc gửi link Google Sheet.");
    }
    let raw: RawPdfTable = generate_json(vec![GeminiPart::Text(PROMPT.to_string()), GeminiPart::Pdf(bytes)], schema()).await?;
    let rows = normalize_pdf_rows(raw);
    if rows.is_empty() {
        anyhow::bail!("Không đọc được thông tin nào trong file \"{name}\". File có thể không phải form thiệp cưới, hoặc là ảnh scan quá mờ.");
    }
    Ok(pdf_form_text(&name, &rows))
}
