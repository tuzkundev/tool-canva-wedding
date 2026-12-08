//! Review checks of the Quản lý mẫu page and the decision whether an order can rely on a template's map.
use super::map::{BoxAction, MapBox, RenderContext, TemplateMap, TemplateMapStatus, render_pattern, reproduces_sample, text_fingerprint, validate_pattern};
use crate::ai::extract_content::CopySide;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// A made-up couple for the live preview, with long-ish names so overflow risks are visible.
pub const DEMO_VALUES: &[(&str, &str)] = &[
    ("bride_name", "Nguyễn Thị Phương Loan"),
    ("groom_name", "Trần Trường Giang"),
    ("bride_father", "Nguyễn Văn Hùng"),
    ("bride_mother", "Lê Thị Mai"),
    ("groom_father", "Trần Văn Nam"),
    ("groom_mother", "Phạm Thị Hoa"),
    ("ceremony_solar_date", "2026-12-19"),
    ("ceremony_time", "10h00"),
    ("ceremony_venue", "Tư gia nhà gái"),
    ("ceremony_address", "Thôn Đông, xã Đà Bắc, tỉnh Hòa Bình"),
    ("party_solar_date", "2026-12-20"),
    ("party_time", "11h30"),
    ("party_venue", "Trung tâm tiệc cưới Hoàng Gia 2"),
    ("party_address", "12 Lê Lợi, TP. Thanh Hóa"),
];

pub fn demo_values() -> BTreeMap<String, String> {
    DEMO_VALUES.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxCheck {
    pub problems: Vec<String>,
    pub reproduces: Option<bool>,
    pub demo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}

static PLACEHOLDER_ANY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^{}]*\}").expect("valid regex"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("valid regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}+").expect("valid regex"));

/// Fixed text of a pattern written without Vietnamese accents ("Dam cuoi cua"), copied from an unaccented sample.
pub fn unaccented_literal(pattern: &str) -> Option<String> {
    let spaced = PLACEHOLDER_ANY.replace_all(pattern, " ");
    let literal = SPACES.replace_all(&spaced, " ").trim().to_string();
    let words = WORD.find_iter(&literal).count();
    // Three or more plain-ASCII words reads like unaccented Vietnamese (or English, which the user can ignore).
    (literal.is_ascii() && words >= 3).then_some(literal)
}

/// Per-box review data: pattern problems, whether it rebuilds the sample, and a demo rendering.
pub fn check_box(map_box: &MapBox, sample_values: &BTreeMap<String, String>) -> BoxCheck {
    if map_box.action != BoxAction::Fill {
        return BoxCheck { problems: vec![], reproduces: None, demo: None, notes: None };
    }
    let pattern = map_box.pattern.as_deref().unwrap_or("");
    let problems = validate_pattern(pattern);
    if !problems.is_empty() {
        return BoxCheck { problems, reproduces: Some(false), demo: None, notes: None };
    }
    let demo = demo_values();
    let notes = unaccented_literal(pattern)
        .map(|plain| vec![format!("Chữ cố định \"{plain}\" đang không dấu. Nếu là tiếng Việt, hãy thêm dấu.")])
        .unwrap_or_default();
    BoxCheck {
        problems,
        reproduces: Some(reproduces_sample(pattern, sample_values, &map_box.sample)),
        demo: render_pattern(pattern, RenderContext { values: &demo, side: CopySide::Chung }).text,
        notes: Some(notes),
    }
}

/// A map plus whether the template changed since (None = not checked) and the review data of each box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapView {
    #[serde(flatten)]
    pub map: TemplateMap,
    pub stale: Option<bool>,
    pub checks: Vec<BoxCheck>,
}

pub fn map_view(map: TemplateMap, stale: Option<bool>) -> MapView {
    let checks = map.boxes.iter().map(|b| check_box(b, &map.sample_values)).collect();
    MapView { map, stale, checks }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MapStatus {
    Approved,
    Unapproved,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMap {
    pub status: MapStatus,
    /// Present only when the status is `Approved`.
    pub map: Option<TemplateMap>,
}

/// Whether an order can use the template's map: approved and the template's text boxes unchanged.
pub fn resolve_map_status<'a, I>(map: Option<TemplateMap>, texts: I) -> ResolvedMap
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let Some(map) = map.filter(|m| m.status == TemplateMapStatus::Approved) else {
        return ResolvedMap { status: MapStatus::Unapproved, map: None };
    };
    if text_fingerprint(texts) == map.fingerprint {
        ResolvedMap { status: MapStatus::Approved, map: Some(map) }
    } else {
        ResolvedMap { status: MapStatus::Stale, map: None }
    }
}
