//! Narrows a customer form (Google Sheet or PDF, in the `sheet_to_text` layout) to what one family's
//! invitation needs, so the AI cannot mix up the "Nhà trai" and "Nhà gái" columns:
//! - a row filled in both columns keeps only the chosen family's value;
//! - the parents row keeps both families (every invitation prints both sets of parents);
//! - a row filled in a single column is kept as shared information (couple names, photo link...).
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::ai::extract_content::CopySide;

static BLOCK_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(.+)\]$").expect("valid regex"));
static GROOM_SIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(nhà|bên|đàng|họ)\s*(trai|nam)\b").expect("valid regex"));
static BRIDE_SIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(nhà|bên|đàng|họ)\s*(gái|nữ)\b").expect("valid regex"));
static PARENTS_ROW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[^\p{L}])(bố|mẹ|cha|ba má|ba mẹ|phụ huynh|song thân|thân sinh)([^\p{L}]|$)").expect("valid regex"));

const CONTINUATION: &str = "    ";

/// Lowercase, composed form, so accented text compares equal however the source encoded it.
fn folded(text: &str) -> String {
    text.nfc().collect::<String>().to_lowercase()
}

/// Which family a form column belongs to, from its header ("Thiệp Nhà trai", "Nhà gái"...).
pub fn column_side(column: &str) -> Option<CopySide> {
    let name = folded(column);
    match (GROOM_SIDE.is_match(&name), BRIDE_SIDE.is_match(&name)) {
        (true, false) => Some(CopySide::NhaTrai),
        (false, true) => Some(CopySide::NhaGai),
        _ => None,
    }
}

struct Entry {
    column: String,
    side: Option<CopySide>,
    /// First line of the value, then its continuation lines (without the indent).
    lines: Vec<String>,
}

struct Block {
    label: String,
    entries: Vec<Entry>,
}

enum Part {
    Line(String),
    Block(Block),
}

/// Splits the content into form blocks (`[label]` + `- column: value` entries) and every other line.
fn parse(content: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut in_block = false;
    for line in content.lines() {
        if let Some(label) = BLOCK_LABEL.captures(line) {
            parts.push(Part::Block(Block { label: label[1].to_string(), entries: Vec::new() }));
            in_block = true;
            continue;
        }
        if in_block {
            let Some(Part::Block(block)) = parts.last_mut() else { unreachable!("in_block follows a pushed block") };
            if let Some((column, value)) = line.strip_prefix("- ").and_then(|rest| rest.split_once(": ")) {
                block.entries.push(Entry { column: column.to_string(), side: column_side(column), lines: vec![value.to_string()] });
                continue;
            }
            if let (Some(rest), Some(entry)) = (line.strip_prefix(CONTINUATION), block.entries.last_mut()) {
                entry.lines.push(rest.to_string());
                continue;
            }
            in_block = false;
        }
        parts.push(Part::Line(line.to_string()));
    }
    parts
}

fn has_side(block: &Block, side: CopySide) -> bool {
    block.entries.iter().any(|e| e.side == Some(side))
}

/// True when the content is a form whose rows are split into a "Nhà trai" and a "Nhà gái" column.
pub fn has_side_columns(content: &str) -> bool {
    let parts = parse(content);
    let blocks = || parts.iter().filter_map(|p| if let Part::Block(b) = p { Some(b) } else { None });
    blocks().any(|b| has_side(b, CopySide::NhaTrai)) && blocks().any(|b| has_side(b, CopySide::NhaGai))
}

fn other_side(side: CopySide) -> CopySide {
    if side == CopySide::NhaTrai { CopySide::NhaGai } else { CopySide::NhaTrai }
}

/// Whose parents a family's column holds.
fn child_of(side: CopySide) -> &'static str {
    if side == CopySide::NhaTrai { "chú rể" } else { "cô dâu" }
}

/// Writes one entry under `column`, keeping the value's continuation lines.
fn write_entry(out: &mut Vec<String>, column: &str, entry: &Entry) {
    out.push(format!("- {column}: {}", entry.lines[0]));
    out.extend(entry.lines[1..].iter().map(|l| format!("{CONTINUATION}{l}")));
}

fn write_block(out: &mut Vec<String>, block: &Block, side: CopySide) {
    let other = other_side(side);
    let (mine, theirs) = (has_side(block, side), has_side(block, other));
    let parents = PARENTS_ROW.is_match(&folded(&block.label));
    out.push(format!("[{}]", block.label));
    for entry in &block.entries {
        match entry.side {
            // Every invitation prints both sets of parents: say whose parents each column holds.
            Some(s) if parents && mine && theirs => write_entry(out, &format!("Bố mẹ {} ({})", child_of(s), s.label()), entry),
            Some(s) if s == other && mine => {} // the chosen family has its own value for this row
            Some(s) if s == other => write_entry(out, &format!("Chung hai nhà (khách chỉ ghi ở cột {})", s.label()), entry),
            _ => write_entry(out, &entry.column, entry),
        }
    }
}

/// The content as the invitation of `side` should read it. Content without "Nhà trai"/"Nhà gái"
/// columns, and the shared copy (`Chung`), are returned unchanged.
pub fn focus_on_side(content: &str, side: CopySide) -> String {
    if side == CopySide::Chung || !has_side_columns(content) {
        return content.to_string();
    }
    let mut out = vec![format!(
        "Đang làm thiệp {0}. Form của khách có cột Nhà trai và cột Nhà gái; bên dưới chỉ còn cột của {0} và các dòng dùng chung cho cả hai thiệp (tên cô dâu, tên chú rể, bố mẹ hai bên, dòng \"Chung hai nhà\"). Thiệp nào cũng in tên bố mẹ của CẢ HAI bên: điền cả ô bố mẹ chú rể lẫn ô bố mẹ cô dâu.",
        side.label()
    )];
    for part in parse(content) {
        match part {
            Part::Line(line) => out.push(line),
            Part::Block(block) => write_block(&mut out, &block, side),
        }
    }
    out.join("\n")
}
