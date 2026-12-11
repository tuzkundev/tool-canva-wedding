// The orientation-from-dimensions case of the former suite belongs with photo preparation (photos/prep.rs).
use serde_json::json;
use std::collections::BTreeMap;
use wedding_core::ai::classify_photos::{PhotoClass, normalize_classification};
use wedding_core::ai::extract_content::{CopySide, normalize_extraction, normalize_sides};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn fields() -> Vec<String> {
    strings(&["bride_name", "groom_name", "solar_date", "lunar_date"])
}

#[test]
fn extraction_keeps_known_fields_drops_unknown_ones_and_invalid_iso_dates() {
    let result = normalize_extraction(
        &json!({
            "copies": [
                {
                    "side": "nha_gai",
                    "fields": [{ "name": "bride_name", "value": " Lan " }, { "name": "hacker", "value": "x" }],
                    "solar_dates": [{ "field": "solar_date", "iso": "2026-12-20" }, { "field": "groom_name", "iso": "20/12" }],
                },
            ],
            "unmatched": ["Lễ ăn hỏi 15/12", "", 3],
        }),
        &fields(),
        &normalize_sides(&[CopySide::NhaTrai, CopySide::NhaGai]),
    );
    assert_eq!(result.copies.len(), 2, "one copy per requested side even if AI returned fewer");
    assert_eq!(result.copies[0].values, map(&[("bride_name", "Lan"), ("groom_name", ""), ("solar_date", ""), ("lunar_date", "")]));
    assert_eq!(result.copies[0].solar_dates, map(&[("solar_date", "2026-12-20")]));
    assert_eq!(result.copies[1].side, CopySide::NhaTrai);
    assert_eq!(result.unmatched, vec!["Lễ ăn hỏi 15/12"]);
}

#[test]
fn couple_names_and_parents_are_shared_across_copies_venues_stay_per_side() {
    let result = normalize_extraction(
        &json!({
            "copies": [
                { "side": "nha_gai", "fields": [{ "name": "bride_mother", "value": "Mẹ dâu" }, { "name": "party_venue", "value": "Nhà gái" }] },
                { "side": "nha_trai", "fields": [{ "name": "groom_mother", "value": "Mẹ rể" }, { "name": "party_venue", "value": "Nhà trai" }] },
            ],
        }),
        &strings(&["bride_mother", "groom_mother", "party_venue"]),
        &normalize_sides(&[CopySide::NhaTrai, CopySide::NhaGai]),
    );
    assert_eq!(result.copies[0].values, map(&[("bride_mother", "Mẹ dâu"), ("groom_mother", "Mẹ rể"), ("party_venue", "Nhà gái")]));
    assert_eq!(result.copies[1].values, map(&[("bride_mother", "Mẹ dâu"), ("groom_mother", "Mẹ rể"), ("party_venue", "Nhà trai")]));
}

#[test]
fn single_copy_accepts_the_first_ai_copy_whatever_its_side_label() {
    let result = normalize_extraction(
        &json!({ "copies": [{ "side": "other", "fields": [{ "name": "groom_name", "value": "Minh" }] }] }),
        &fields(),
        &normalize_sides(&[]),
    );
    assert_eq!(result.copies[0].side, CopySide::Chung);
    assert_eq!(result.copies[0].values["groom_name"], "Minh");
}

#[test]
fn classification_fills_gaps_and_clamps_quality() {
    let result = normalize_classification(&json!({ "photos": [{ "index": 2, "theme": " Áo Dài ", "quality": 14 }, { "index": 9, "theme": "x", "quality": 3 }] }), 3);
    let class = |theme: &str, quality| PhotoClass { theme: theme.into(), quality };
    assert_eq!(result, vec![class("khác", 5), class("áo dài", 10), class("khác", 5)]);
}

#[test]
fn ticked_families_come_in_a_fixed_order_and_none_means_the_shared_copy() {
    assert_eq!(normalize_sides(&[CopySide::NhaTrai, CopySide::NhaGai]), vec![CopySide::NhaGai, CopySide::NhaTrai]);
    assert_eq!(normalize_sides(&[CopySide::NhaTrai, CopySide::NhaTrai]), vec![CopySide::NhaTrai]);
    assert_eq!(normalize_sides(&[CopySide::Chung, CopySide::NhaGai]), vec![CopySide::NhaGai]);
    assert_eq!(normalize_sides(&[]), vec![CopySide::Chung]);
}
