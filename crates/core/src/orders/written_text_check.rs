//! Checks around the no-label editing mode: what Canva actually wrote, elements the tool cannot edit,
//! and unchanged boxes that still carry the sample couple's details.
use crate::canva::design_structure::{DesignStructure, TemplateText};
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

static YOUTUBE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)youtube|youtu\.be").expect("valid regex"));
static COUNTDOWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)countdown|tickcounter").expect("valid regex"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("valid regex"));
// ASCII digits, word characters and word boundaries, as in the JavaScript original.
static SAMPLE_DETAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)[0-9]{1,2}[./-][0-9]{1,2}[./-][0-9]{2,4}(?-u:\b)|[A-Za-z0-9_.+-]+@[A-Za-z0-9_-]+\.[A-Za-z0-9_.]+|(?:\+?84|0)[0-9]{9,10}(?-u:\b)")
        .expect("valid regex")
});

/// Warnings for elements the tool cannot change, so the user fixes them by hand in Canva.
pub fn describe_uneditable(structure: &DesignStructure) -> Vec<String> {
    structure
        .others
        .iter()
        .map(|o| {
            let url = o.url.as_deref().unwrap_or("");
            let is_embed = o.other_type == "embed";
            if is_embed && YOUTUBE.is_match(url) {
                format!("Trang {}: có nhạc/video YouTube nhúng ({}). Đổi tay nếu khách muốn bài khác.", o.page, js_undefined(o.url.as_deref()))
            } else if is_embed && COUNTDOWN.is_match(url) {
                format!(
                    "Trang {}: có bộ đếm ngược nhúng ({}), vẫn đếm tới ngày của mẫu. Cần tạo bộ đếm mới theo ngày cưới của khách.",
                    o.page,
                    js_undefined(o.url.as_deref())
                )
            } else if is_embed {
                format!("Trang {}: có nội dung nhúng ({}) công cụ không sửa được. Kiểm tra tay.", o.page, o.url.as_deref().unwrap_or("không rõ"))
            } else {
                format!("Trang {}: có một phần tử Canva chưa cho công cụ đọc (ví dụ lưới ảnh, GIF). Kiểm tra tay xem có ảnh/chữ của mẫu không.", o.page)
            }
        })
        .collect()
}

fn js_undefined(v: Option<&str>) -> &str {
    v.unwrap_or("undefined")
}

/// Growth above this ratio (plus a small margin for rounding) means the text needs more lines than the sample.
const OVERFLOW_RATIO: f64 = 1.15;

fn collapse(s: &str) -> String {
    SPACES.replace_all(s, " ").trim().to_string()
}

fn same_text(a: &str, b: &str) -> bool {
    collapse(a) == collapse(b)
}

/// `"text…"`: whitespace collapsed, at most 50 UTF-16 units, an ellipsis when the original was longer.
fn quote(s: &str) -> String {
    let mut short = String::new();
    let mut units = 0;
    for c in collapse(s).chars() {
        units += c.len_utf16();
        if units > 50 {
            break;
        }
        short.push(c);
    }
    let ellipsis = if s.encode_utf16().count() > 50 { "…" } else { "" };
    format!("\"{short}{ellipsis}\"")
}

/// JavaScript `x.toFixed(1)` for non-negative ratios (exact halves round up).
fn to_fixed1(x: f64) -> String {
    let tenths = x * 10.0;
    let exact_half = (x * 4.0).fract() == 0.0 && tenths.fract() == 0.5;
    if exact_half { format!("{:.1}", (tenths + 0.5).floor() / 10.0) } else { format!("{x:.1}") }
}

/// Compares the boxes the tool wrote with the design Canva returned after editing: text that did not
/// land, and boxes that grew taller than the sample (the new text wraps onto more lines and may overlap
/// nearby elements). Returns one readable line per problem.
pub fn check_written_texts(before: &[TemplateText], after: &[TemplateText], intended: &BTreeMap<String, String>) -> Vec<String> {
    let after_by_id: HashMap<&str, &TemplateText> = after.iter().map(|t| (t.element_id.as_str(), t)).collect();
    let mut issues = Vec::new();
    for b in before {
        let (Some(wanted), Some(now)) = (intended.get(&b.element_id), after_by_id.get(b.element_id.as_str())) else { continue };
        if !same_text(&now.text, wanted) {
            issues.push(format!("Trang {}: ô {} không điền được, vẫn đang là {}.", b.page, quote(&b.text), quote(&now.text)));
            continue;
        }
        let (h0, h1) = (b.height.unwrap_or(0.0), now.height.unwrap_or(0.0));
        if h0 > 0.0 && h1 > h0 * OVERFLOW_RATIO + 2.0 {
            issues.push(format!(
                "Trang {}: {} dài hơn chữ mẫu, khung chữ cao gấp {} lần. Xem có tràn hoặc đè lên chữ/ảnh khác không.",
                b.page,
                quote(wanted),
                to_fixed1(h1 / h0)
            ));
        }
    }
    issues
}

/// Text that is personal to the sample couple: a concrete date, email, phone number or a long story.
pub fn looks_like_sample_details(text: &str) -> bool {
    SAMPLE_DETAIL.is_match(text) || text.trim().encode_utf16().count() > 200
}
