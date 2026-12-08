use serde_json::json;
use std::collections::BTreeMap;
use wedding_core::ai::extract_content::CopySide;
use wedding_core::ai::propose_template_map::normalize_proposal;
use wedding_core::canva::design_structure::TemplateText;
use wedding_core::templates::checks::{MapStatus, check_box, resolve_map_status, unaccented_literal};
use wedding_core::templates::map::{
    BoxAction, MapBox, RenderContext, RenderResult, TemplateMap, TemplateMapStatus, render_pattern, reproduces_sample, text_fingerprint, validate_pattern,
};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn values() -> BTreeMap<String, String> {
    map(&[
        ("bride_name", "Nguyễn Thị Phương Loan"),
        ("groom_name", "Trần Trường Giang"),
        ("ceremony_solar_date", "2026-12-19"),
        ("ceremony_venue", "Nhà văn hóa xã Đà Bắc"),
    ])
}

fn render(pattern: &str, values: &BTreeMap<String, String>, side: CopySide) -> RenderResult {
    render_pattern(pattern, RenderContext { values, side })
}

fn text(element_id: &str, page: u32, section: u32, top: f64, text: &str) -> TemplateText {
    TemplateText { element_id: element_id.into(), locator_id: String::new(), page, section, top, text: text.into(), height: None }
}

#[test]
fn renders_names_with_short_name_and_case_filters() {
    let r = render("Đám cưới của \n{bride_name|last2} & {groom_name|last1|upper}", &values(), CopySide::Chung);
    assert_eq!(r.text.as_deref(), Some("Đám cưới của \nPhương Loan & GIANG"));
}

#[test]
fn renders_dates_custom_format_weekday_and_lunar_from_code() {
    let v = values();
    let r = render("{ceremony_solar_date|weekday}, {ceremony_solar_date|D/M/YYYY} ({ceremony_solar_date|lunar_dm} âm)", &v, CopySide::Chung);
    assert_eq!(r.text.as_deref(), Some("Thứ Bảy, 19/12/2026 (11/11 âm)"));
    assert_eq!(render("{ceremony_solar_date}", &v, CopySide::Chung).text.as_deref(), Some("19.12.2026"), "default DD.MM.YYYY");
    assert_eq!(render("{ceremony_solar_date|lunar}", &v, CopySide::Chung).text.as_deref(), Some("ngày 11 tháng 11 năm Bính Ngọ"));
}

#[test]
fn ceremony_name_follows_the_copy_side() {
    let v = values();
    assert_eq!(render("{ceremony_name|upper}", &v, CopySide::NhaGai).text.as_deref(), Some("LỄ VU QUY"));
    assert_eq!(render("{ceremony_name}", &v, CopySide::NhaTrai).text.as_deref(), Some("Lễ Thành Hôn"));
}

#[test]
fn a_missing_value_leaves_the_whole_box_unrendered() {
    let r = render("{party_venue} - {ceremony_venue}", &values(), CopySide::Chung);
    assert_eq!(r, RenderResult { text: None, missing: vec!["party_venue".into()] });
    let non_iso = map(&[("party_solar_date", "21.12.2026")]);
    assert_eq!(render("{party_solar_date|weekday}", &non_iso, CopySide::Chung).missing, vec!["party_solar_date"], "non-ISO date is missing");
}

#[test]
fn validates_fields_filters_and_braces() {
    assert!(validate_pattern("{bride_name|last2} & {ceremony_solar_date|DD.MM}").is_empty());
    assert_eq!(validate_pattern("{bride_nam}").len(), 1);
    assert_eq!(validate_pattern("{bride_name|weekday}").len(), 1, "date filter on a name");
    assert_eq!(validate_pattern("{ceremony_solar_date|xyz}").len(), 1);
    assert_eq!(validate_pattern("{bride_name").len(), 1);
    assert_eq!(validate_pattern("  ").len(), 1);
}

#[test]
fn sample_check_ignores_accents_case_and_spacing() {
    let sample = map(&[("bride_name", "Anh Thư"), ("groom_name", "Công Giang"), ("ceremony_solar_date", "2026-12-16")]);
    assert!(reproduces_sample("Đám cưới của \n{bride_name|last2} & {groom_name|last2}", &sample, "Dam cuoi cua \nAnh Thu & Cong Giang"));
    assert!(!reproduces_sample("{bride_name|last1} & {groom_name|last1}", &sample, "Anh Thu & Cong Giang"));
    assert!(reproduces_sample("{ceremony_solar_date|DD.MM.YYYY}", &sample, "16.12.2026"));
}

#[test]
fn fingerprint_changes_when_a_box_changes_not_when_order_changes() {
    let a = [("LB1", "A"), ("LB2", "B")];
    let reversed = [("LB2", "B"), ("LB1", "A")];
    assert_eq!(text_fingerprint(a), text_fingerprint(reversed));
    assert_ne!(text_fingerprint(a), text_fingerprint([("LB1", "A"), ("LB2", "C")]));
    // Same value as the former Node implementation (sha1 of the sorted "id\0text" lines, 16 hex digits).
    assert_eq!(text_fingerprint(a), "f7e3857aef82a5e5");
}

#[test]
fn proposal_one_box_per_text_bad_patterns_fall_back_to_ai_sample_values_filtered() {
    let texts = [
        text("LBname", 1, 1, 0.0, "Anh Thu & Cong Giang"),
        text("LBbad", 1, 1, 1.0, "x"),
        text("LBnone", 2, 2, 0.0, "Save the date"),
        text("LBswap", 2, 2, 1.0, "Thu & Giang"),
    ];
    let p = normalize_proposal(
        &json!({
            "boxes": [
                { "id": "LBname", "action": "fill", "pattern": "{bride_name|last2} & {groom_name|last2}" },
                { "id": "LBbad", "action": "fill", "pattern": "{bride_nam}" },
                { "id": "LBswap", "action": "fill", "pattern": "{groom_name|last1} & {bride_name|last1}" },
                { "id": "LBhack", "action": "keep" },
            ],
            "sample_values": [{ "field": "bride_name", "value": " Anh Thư " }, { "field": "groom_name", "value": "Công Giang" }, { "field": "evil", "value": "x" }],
        }),
        &texts,
    );
    let boxes: Vec<(&str, BoxAction, Option<&str>)> = p.boxes.iter().map(|b| (b.element_id.as_str(), b.action, b.pattern.as_deref())).collect();
    assert_eq!(
        boxes,
        vec![
            ("LBname", BoxAction::Fill, Some("{bride_name|last2} & {groom_name|last2}")),
            ("LBbad", BoxAction::Ai, None),
            ("LBnone", BoxAction::Ai, None),
            ("LBswap", BoxAction::Fill, Some("{bride_name|last1} & {groom_name|last1}")),
        ],
        "swapped couple is repaired only because the swap rebuilds the sample"
    );
    assert_eq!(p.sample_values, map(&[("bride_name", "Anh Thư"), ("groom_name", "Công Giang")]));
}

#[test]
fn orders_use_a_map_only_when_approved_and_the_template_is_unchanged() {
    let texts = [("LB1", "A")];
    let approved = TemplateMap {
        design_id: "DAHtest01".into(),
        title: "t".into(),
        status: TemplateMapStatus::Approved,
        fingerprint: text_fingerprint(texts),
        boxes: vec![],
        sample_values: BTreeMap::new(),
        updated_at: String::new(),
    };
    let draft = TemplateMap { status: TemplateMapStatus::Draft, ..approved.clone() };
    assert_eq!(resolve_map_status(None, texts).status, MapStatus::Unapproved);
    assert_eq!(resolve_map_status(Some(draft), texts).status, MapStatus::Unapproved);
    assert_eq!(resolve_map_status(Some(approved.clone()), texts).status, MapStatus::Approved);
    assert_eq!(resolve_map_status(Some(approved), [("LB1", "B")]).status, MapStatus::Stale);
}

#[test]
fn short_sample_names_get_a_given_name_filter_so_full_customer_names_do_not_land_in_them() {
    let texts = [text("A", 1, 1, 0.0, "Dam cuoi cua \nAnh Thu & Cong Giang"), text("B", 1, 1, 1.0, "Thu")];
    let p = normalize_proposal(
        &json!({
            "boxes": [
                { "id": "A", "action": "fill", "pattern": "Dam cuoi cua \n{bride_name} & {groom_name|upper}" },
                { "id": "B", "action": "fill", "pattern": "{bride_name|last1}" },
            ],
            "sample_values": [{ "field": "bride_name", "value": "Anh Thư" }, { "field": "groom_name", "value": "Công Giang" }],
        }),
        &texts,
    );
    assert_eq!(p.boxes[0].pattern.as_deref(), Some("Dam cuoi cua \n{bride_name|last2} & {groom_name|last2|upper}"));
    assert_eq!(p.boxes[1].pattern.as_deref(), Some("{bride_name|last1}"), "existing filter kept");
}

#[test]
fn review_flags_unaccented_fixed_text() {
    assert_eq!(unaccented_literal("Dam cuoi cua \n{bride_name|last2}").as_deref(), Some("Dam cuoi cua"));
    assert_eq!(unaccented_literal("Đám cưới của {bride_name}"), None);
    assert_eq!(unaccented_literal("{bride_name} & {groom_name}"), None);
    let map_box = MapBox {
        element_id: String::new(),
        page: 0,
        sample: "Dam cuoi cua Anh Thu".into(),
        action: BoxAction::Fill,
        pattern: Some("Dam cuoi cua {bride_name|last2}".into()),
    };
    let c = check_box(&map_box, &map(&[("bride_name", "Anh Thư")]));
    assert_eq!(c.reproduces, Some(true));
    assert_eq!(c.notes.map(|n| n.len()), Some(1));
}

#[test]
fn repair_picks_the_right_person_and_given_name_length_only_when_it_rebuilds_the_sample() {
    let texts = [
        text("A", 1, 1, 0.0, "Anh Thu"),
        text("B", 1, 1, 1.0, "Thu & Giang"),
        text("C", 1, 1, 2.0, "Hoang Gia"),
        text("D", 1, 1, 3.0, "Thu & Giang - 16.12.26"),
    ];
    let p = normalize_proposal(
        &json!({
            "boxes": [
                { "id": "A", "action": "fill", "pattern": "{bride_mother}" },
                { "id": "B", "action": "fill", "pattern": "{bride_name|last2} & {groom_name|last2}" },
                { "id": "C", "action": "fill", "pattern": "{bride_name}" },
                { "id": "D", "action": "fill", "pattern": "{groom_name|last1} & {bride_name|last1} - {ceremony_solar_date|YY.MM.DD}" },
            ],
            "sample_values": [{ "field": "bride_name", "value": "Anh Thư" }, { "field": "groom_name", "value": "Công Giang" }, { "field": "ceremony_solar_date", "value": "2026-12-16" }],
        }),
        &texts,
    );
    let patterns: Vec<Option<&str>> = p.boxes.iter().map(|b| b.pattern.as_deref()).collect();
    assert_eq!(
        patterns,
        vec![
            Some("{bride_name|last2}"),
            Some("{bride_name|last1} & {groom_name|last1}"),
            Some("{bride_name|last2}"),
            Some("{bride_name|last1} & {groom_name|last1} - {ceremony_solar_date|DD.MM.YY}"),
        ],
        "no variant rebuilds \"Hoang Gia\": left for the user"
    );
}
