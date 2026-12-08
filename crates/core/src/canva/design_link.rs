//! Canva design links.
use regex::Regex;
use std::sync::LazyLock;

static FROM_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"canva\.com/design/([A-Za-z0-9_-]+)").expect("valid regex"));
static RAW_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^D[A-Za-z0-9_-]{6,}$").expect("valid regex"));

/// Extracts a Canva design ID from a design link (".../design/<ID>/...") or a raw ID.
pub fn parse_design_id(input: &str) -> Option<String> {
    let text = input.trim();
    if let Some(caps) = FROM_URL.captures(text) {
        return Some(caps[1].to_string());
    }
    RAW_ID.is_match(text).then(|| text.to_string())
}
