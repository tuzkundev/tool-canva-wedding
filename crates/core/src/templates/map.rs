//! Approve-once text maps for no-label templates. Each text box gets an action and, for "fill", a
//! pattern such as "Đám cưới của \n{bride_name|last2} & {groom_name|last2}" that code renders from the
//! customer's facts, so the same order always produces the same text.
use crate::ai::extract_content::CopySide;
use crate::lunar::calendar::{parse_iso_date, solar_to_lunar, weekday_name};
use chrono::Datelike;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

/// Facts the customer gives, with the label shown on the Quản lý mẫu page. "*_solar_date" hold ISO dates.
pub const MAP_FIELDS: &[(&str, &str)] = &[
    ("bride_name", "Họ tên cô dâu"),
    ("groom_name", "Họ tên chú rể"),
    ("bride_father", "Bố cô dâu"),
    ("bride_mother", "Mẹ cô dâu"),
    ("groom_father", "Bố chú rể"),
    ("groom_mother", "Mẹ chú rể"),
    ("ceremony_solar_date", "Ngày lễ chính (dương lịch)"),
    ("ceremony_time", "Giờ lễ chính"),
    ("ceremony_venue", "Nơi tổ chức lễ"),
    ("ceremony_address", "Địa chỉ nơi tổ chức lễ"),
    ("party_solar_date", "Ngày tiệc (dương lịch)"),
    ("party_time", "Giờ tiệc"),
    ("party_venue", "Nơi tổ chức tiệc"),
    ("party_address", "Địa chỉ nơi tổ chức tiệc"),
];
/// Computed by code from the copy: "Lễ Vu Quy" on the bride's side, otherwise "Lễ Thành Hôn".
pub const COMPUTED_FIELDS: &[(&str, &str)] = &[("ceremony_name", "Tên lễ theo bên (Vu Quy / Thành Hôn)")];

pub const FILTERS: &[(&str, &str)] = &[
    ("last1", "Tên gọi 1 chữ (Loan)"),
    ("last2", "Tên gọi 2 chữ (Phương Loan)"),
    ("upper", "VIẾT HOA"),
    ("lower", "viết thường"),
    ("title", "Viết Hoa Đầu Chữ"),
    ("weekday", "Thứ trong tuần (Thứ Bảy)"),
    ("lunar", "Ngày âm đầy đủ (ngày 01 tháng 11 năm Bính Ngọ)"),
    ("lunar_dm", "Ngày/tháng âm (01/11)"),
    ("lunar_day", "Ngày âm (01)"),
    ("lunar_month", "Tháng âm (11)"),
    ("lunar_year", "Năm âm (Bính Ngọ)"),
];

pub fn is_map_field(field: &str) -> bool {
    MAP_FIELDS.iter().any(|(f, _)| *f == field)
}

fn is_filter(filter: &str) -> bool {
    FILTERS.iter().any(|(f, _)| *f == filter)
}

fn known_field(field: &str) -> bool {
    is_map_field(field) || COMPUTED_FIELDS.iter().any(|(f, _)| *f == field)
}

/// Any mix of DD, D, MM, M, YYYY, YY and separators, e.g. "DD.MM.YYYY" or "D/M".
static DATE_FORMAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:DD|D|MM|M|YYYY|YY|[\s./,-])+$").expect("valid regex"));
pub(crate) static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([a-z_]+)((?:\|[^|{}]+)*)\}").expect("valid regex"));
static DATE_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"YYYY|YY|MM|M|DD|D").expect("valid regex"));
static WORD_START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|\s)(\p{L})").expect("valid regex"));
static BRACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[{}]").expect("valid regex"));
static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{M}").expect("valid regex"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("valid regex"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BoxAction {
    Keep,
    Fill,
    Ai,
    Manual,
}

impl BoxAction {
    pub const ALL: [BoxAction; 4] = [BoxAction::Keep, BoxAction::Fill, BoxAction::Ai, BoxAction::Manual];

    pub fn as_str(self) -> &'static str {
        match self {
            BoxAction::Keep => "keep",
            BoxAction::Fill => "fill",
            BoxAction::Ai => "ai",
            BoxAction::Manual => "manual",
        }
    }

    /// Parses "keep" | "fill" | "ai" | "manual".
    pub fn parse(s: &str) -> Option<BoxAction> {
        BoxAction::ALL.into_iter().find(|a| a.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapBox {
    pub element_id: String,
    pub page: u32,
    pub sample: String,
    pub action: BoxAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateMapStatus {
    Draft,
    Approved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateMap {
    pub design_id: String,
    pub title: String,
    pub status: TemplateMapStatus,
    /// Hash of the template's text boxes when the map was saved; a different hash means the template changed.
    pub fingerprint: String,
    pub boxes: Vec<MapBox>,
    /// The sample couple's facts the AI read from the template, used to check that patterns rebuild the sample.
    pub sample_values: BTreeMap<String, String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderContext<'a> {
    pub values: &'a BTreeMap<String, String>,
    pub side: CopySide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderResult {
    pub text: Option<String>,
    pub missing: Vec<String>,
}

fn is_date_field(field: &str) -> bool {
    field.ends_with("_solar_date")
}

fn format_date(iso: &str, filter: &str) -> Option<String> {
    let date = parse_iso_date(iso)?;
    let (y, m, d) = (date.year(), date.month(), date.day());
    if filter == "weekday" {
        return Some(weekday_name(date).to_string());
    }
    if filter.starts_with("lunar") {
        let l = solar_to_lunar(d as i32, m as i32, y);
        let month = format!("{:02}{}", l.month, if l.leap { " nhuận" } else { "" });
        match filter {
            "lunar" => return Some(format!("ngày {:02} tháng {} năm {}", l.day, month, l.year_name)),
            "lunar_dm" => return Some(format!("{:02}/{}", l.day, month)),
            "lunar_day" => return Some(format!("{:02}", l.day)),
            "lunar_month" => return Some(month),
            "lunar_year" => return Some(l.year_name),
            _ => {}
        }
    }
    let year = y.to_string();
    Some(
        DATE_TOKEN
            .replace_all(filter, |c: &Captures| match &c[0] {
                "YYYY" => year.clone(),
                "YY" => year.chars().skip(2).collect(),
                "MM" => format!("{m:02}"),
                "M" => m.to_string(),
                "DD" => format!("{d:02}"),
                _ => d.to_string(),
            })
            .into_owned(),
    )
}

fn apply_text_filter(text: &str, filter: &str) -> String {
    let trimmed = text.trim();
    let words: Vec<&str> = if trimmed.is_empty() { vec![""] } else { trimmed.split_whitespace().collect() };
    let last = |n: usize| words[words.len().saturating_sub(n)..].join(" ");
    match filter {
        "last1" => last(1),
        "last2" => last(2),
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "title" => WORD_START
            .replace_all(&text.to_lowercase(), |c: &Captures| format!("{}{}", &c[1], c[2].to_uppercase()))
            .into_owned(),
        _ => text.to_string(),
    }
}

fn is_date_filter(f: &str) -> bool {
    f == "weekday" || f.starts_with("lunar") || DATE_FORMAT.is_match(f)
}

fn filters_of(chain: &str) -> impl Iterator<Item = &str> {
    chain.split('|').filter(|f| !f.is_empty())
}

/// Problems in a pattern (unknown field or filter, empty pattern); empty list = valid.
pub fn validate_pattern(pattern: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if pattern.trim().is_empty() {
        problems.push("Khuôn chữ đang trống.".to_string());
    }
    for caps in PLACEHOLDER.captures_iter(pattern) {
        let field = &caps[1];
        if !known_field(field) {
            problems.push(format!("Không có trường \"{field}\"."));
        }
        for filter in filters_of(&caps[2]) {
            let ok = if is_filter(filter) {
                !is_date_filter(filter) || is_date_field(field)
            } else {
                is_date_field(field) && DATE_FORMAT.is_match(filter)
            };
            if !ok {
                problems.push(format!("Bộ lọc \"{filter}\" không dùng được với \"{field}\"."));
            }
        }
    }
    let stray = PLACEHOLDER.replace_all(pattern, "");
    if BRACE.is_match(&stray) {
        problems.push("Có dấu { } không khớp.".to_string());
    }
    problems
}

/// Fields a pattern reads (computed fields excluded).
pub fn pattern_fields(pattern: &str) -> Vec<String> {
    PLACEHOLDER
        .captures_iter(pattern)
        .map(|c| c[1].to_string())
        .filter(|f| is_map_field(f))
        .collect()
}

/// Renders a pattern. Returns no text plus the missing fields when any value is unknown, so a box
/// is never written half-filled.
pub fn render_pattern(pattern: &str, ctx: RenderContext<'_>) -> RenderResult {
    let mut missing: Vec<String> = Vec::new();
    let text = PLACEHOLDER
        .replace_all(pattern, |c: &Captures| {
            let field = &c[1];
            let filters: Vec<&str> = filters_of(&c[2]).collect();
            let mut value = if field == "ceremony_name" {
                if ctx.side == CopySide::NhaGai { "Lễ Vu Quy" } else { "Lễ Thành Hôn" }.to_string()
            } else {
                ctx.values.get(field).map(|v| v.trim().to_string()).unwrap_or_default()
            };
            if value.is_empty() {
                missing.push(field.to_string());
                return String::new();
            }
            if is_date_field(field) {
                let date_filter = filters.iter().copied().find(|f| is_date_filter(f)).unwrap_or("DD.MM.YYYY");
                match format_date(&value, date_filter) {
                    Some(formatted) => value = formatted,
                    None => {
                        missing.push(field.to_string());
                        return String::new();
                    }
                }
            }
            for f in filters.iter().filter(|f| !is_date_filter(f)) {
                value = apply_text_filter(&value, f);
            }
            value
        })
        .into_owned();
    if missing.is_empty() {
        return RenderResult { text: Some(text), missing };
    }
    let mut unique: Vec<String> = Vec::new();
    for field in missing {
        if !unique.contains(&field) {
            unique.push(field);
        }
    }
    RenderResult { text: None, missing: unique }
}

/// Compares ignoring diacritics, case and spacing: samples are often typed without accents.
pub fn loose_text(s: &str) -> String {
    let decomposed: String = s.nfd().collect();
    let plain = MARKS.replace_all(&decomposed, "").replace(['đ', 'Đ'], "d").to_lowercase();
    SPACES.replace_all(&plain, " ").trim().to_string()
}

/// Whether the pattern, filled with the sample couple's facts, rebuilds the box's sample text.
pub fn reproduces_sample(pattern: &str, sample_values: &BTreeMap<String, String>, sample: &str) -> bool {
    reproduces_sample_for(pattern, sample_values, sample, CopySide::Chung)
}

pub fn reproduces_sample_for(pattern: &str, sample_values: &BTreeMap<String, String>, sample: &str, side: CopySide) -> bool {
    render_pattern(pattern, RenderContext { values: sample_values, side })
        .text
        .is_some_and(|text| loose_text(&text) == loose_text(sample))
}

/// Identifies the template's text layout: changes when boxes are added, removed or their sample text edited.
/// Same value as the former implementation (SHA-1 of the sorted "id\0text" lines, first 16 hex digits),
/// so fingerprints stored by earlier versions stay valid.
pub fn text_fingerprint<'a, I>(texts: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut lines: Vec<String> = texts.into_iter().map(|(id, text)| format!("{id}\u{0}{text}")).collect();
    // JavaScript sorts strings by UTF-16 code units.
    lines.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let digest = sha1(lines.join("\n").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect::<String>()[..16].to_string()
}

/// SHA-1 (FIPS 180-4). Used only as a stable layout fingerprint, not for security.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (hv, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *hv = hv.wrapping_add(v);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sha1;

    fn hex(data: &[u8]) -> String {
        sha1(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha1_matches_reference_vectors() {
        assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }
}
