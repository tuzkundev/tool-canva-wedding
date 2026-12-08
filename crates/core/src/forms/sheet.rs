//! Reads the customer's Google Sheet form (rows = kinds of info, columns = "Nhà trai" / "Nhà gái")
//! and turns it into plain text that keeps every value tied to its row label and column (side).
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static SHEET_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://docs\.google\.com/spreadsheets/d/([A-Za-z0-9_-]+)[^\s]*").expect("valid regex"));
static GID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[#?&]gid=([0-9]+)").expect("valid regex"));
static INDEX_HEADER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(stt|#|no\.?|số thứ tự)$").expect("valid regex"));
static LABEL_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*").expect("valid regex"));
static VALUE_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*").expect("valid regex"));
static PHOTO_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://(?:drive\.google\.com|photos\.app\.goo\.gl|photos\.google\.com)/[^\s,)]+").expect("valid regex")
});

const SHARE_ERROR: &str = "Không đọc được Google Sheet. Hãy bật chia sẻ \"Bất kỳ ai có đường liên kết đều có thể xem\" cho sheet, hoặc copy nội dung dán vào.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetLink {
    pub url: String,
    pub id: String,
    pub gid: String,
}

pub fn find_sheet_link(text: &str) -> Option<SheetLink> {
    let caps = SHEET_LINK.captures(text)?;
    let url = caps[0].to_string();
    let gid = GID.captures(&url).map_or_else(|| "0".to_string(), |g| g[1].to_string());
    Some(SheetLink { id: caps[1].to_string(), url, gid })
}

/// Minimal RFC 4180 CSV parser (quoted fields, escaped quotes, newlines inside quotes).
pub fn parse_csv(csv: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = csv.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' && chars.peek() == Some(&'"') {
                field.push('"');
                chars.next();
            } else if ch == '"' {
                in_quotes = false;
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Drops spaces/tabs at the end of every line, then trims.
fn clean(value: Option<&String>) -> String {
    let Some(value) = value else { return String::new() };
    let mut out = String::with_capacity(value.len());
    let mut pending = String::new();
    for c in value.chars() {
        if c == ' ' || c == '\t' {
            pending.push(c);
            continue;
        }
        if !is_line_end(c) {
            out.push_str(&pending);
        }
        pending.clear();
        out.push(c);
    }
    out.trim().to_string()
}

/// Renders the sheet as labelled blocks, e.g.
///
/// ```text
/// [Tên bố]
/// - Nhà gái: Nguyễn Văn A
/// ```
///
/// The index column (STT) is dropped, the first remaining column is the row label, the others are sides.
/// Rows without any value are skipped so empty form questions are not mistaken for answers.
pub fn sheet_to_text(rows: &[Vec<String>]) -> String {
    if rows.len() < 2 {
        return String::new();
    }
    let columns: Vec<(String, usize)> = rows[0]
        .iter()
        .enumerate()
        .map(|(index, h)| (clean(Some(h)), index))
        .filter(|(name, _)| !INDEX_HEADER.is_match(name))
        .collect();
    if columns.len() < 2 {
        return rows
            .iter()
            .map(|r| r.iter().map(|v| clean(Some(v))).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" | "))
            .collect::<Vec<_>>()
            .join("\n");
    }
    let (label_column, value_columns) = (&columns[0], &columns[1..]);
    let mut blocks = Vec::new();
    for row in &rows[1..] {
        let label = LABEL_BREAK.replace_all(&clean(row.get(label_column.1)), " - ").into_owned();
        let values: Vec<String> = value_columns
            .iter()
            .filter_map(|(name, index)| {
                let value = clean(row.get(*index));
                if value.is_empty() {
                    return None;
                }
                let side = if name.is_empty() { format!("Cột {}", index + 1) } else { name.clone() };
                // Continuation lines of multi-line cells are indented so they stay attached to their column.
                Some(format!("- {}: {}", side, VALUE_BREAK.replace_all(&value, "\n    ")))
            })
            .collect();
        if values.is_empty() {
            continue;
        }
        let heading = format!("[{}]", if label.is_empty() { "Không có nhãn" } else { &label });
        blocks.push(std::iter::once(heading).chain(values).collect::<Vec<_>>().join("\n"));
    }
    blocks.join("\n\n")
}

/// Downloads the sheet tab as CSV. The sheet must be shared as "Anyone with the link can view".
pub async fn fetch_sheet_text(link: &SheetLink) -> anyhow::Result<String> {
    let export_url = format!("https://docs.google.com/spreadsheets/d/{}/export?format=csv&gid={}", link.id, link.gid);
    let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::limited(10)).build()?;
    let res = client.get(&export_url).send().await?;
    let is_csv = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.contains("text/csv"));
    if !res.status().is_success() || !is_csv {
        anyhow::bail!(SHARE_ERROR);
    }
    Ok(sheet_to_text(&parse_csv(&res.text().await?)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedContent {
    pub content: String,
    pub from_sheet: bool,
}

/// Replaces a Google Sheet link inside the customer content with the sheet's text; other text is kept.
pub async fn expand_sheet_link(content: &str) -> anyhow::Result<ExpandedContent> {
    let Some(link) = find_sheet_link(content) else {
        return Ok(ExpandedContent { content: content.to_string(), from_sheet: false });
    };
    let sheet_text = fetch_sheet_text(&link).await?;
    let rest = content.replacen(&link.url, "", 1).trim().to_string();
    let note = if rest.is_empty() { String::new() } else { format!("\nGhi chú thêm của khách:\n{rest}") };
    let combined = [
        "Dữ liệu form Google Sheet của khách (mỗi khối là một dòng của form, mỗi gạch đầu dòng là một cột):".to_string(),
        sheet_text,
        note,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    Ok(ExpandedContent { content: combined, from_sheet: true })
}

/// Photo links the customer shared (Google Drive / Google Photos), shown to the user for downloading.
pub fn find_photo_links(content: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for m in PHOTO_LINK.find_iter(content) {
        if !links.iter().any(|l| l == m.as_str()) {
            links.push(m.as_str().to_string());
        }
    }
    links
}
