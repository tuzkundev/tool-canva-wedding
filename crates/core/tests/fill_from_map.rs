use std::collections::BTreeMap;
use wedding_core::ai::extract_content::{CopySide, ExtractedCopy};
use wedding_core::ai::map_template_text::{MappedCopy, TextMapping};
use wedding_core::templates::fill_from_map::{fields_used_by_map, fill_from_map};
use wedding_core::templates::map::{BoxAction, MapBox, TemplateMap, TemplateMapStatus};

fn map_box(id: &str, page: u32, sample: &str, action: BoxAction, pattern: Option<&str>) -> MapBox {
    MapBox { element_id: id.into(), page, sample: sample.into(), action, pattern: pattern.map(String::from) }
}

fn template_map() -> TemplateMap {
    TemplateMap {
        design_id: "DAHtest01".into(),
        title: "Mẫu thử".into(),
        status: TemplateMapStatus::Approved,
        fingerprint: "x".into(),
        sample_values: BTreeMap::new(),
        updated_at: String::new(),
        boxes: vec![
            map_box("LBtitle", 1, "Save the date", BoxAction::Keep, None),
            map_box("LBnames", 1, "Anh Thu & Cong Giang", BoxAction::Fill, Some("{bride_name|last2} & {groom_name|last2}")),
            map_box("LBdate", 2, "Thứ Tư, 16.12.2026", BoxAction::Fill, Some("{ceremony_solar_date|weekday}, {ceremony_solar_date}")),
            map_box("LBparty", 2, "Tiệc lúc 18h", BoxAction::Fill, Some("{ceremony_name|upper} - Tiệc lúc {party_time}")),
            map_box("LBstory", 3, "Chúng mình gặp nhau...", BoxAction::Ai, None),
            map_box("LBmail", 3, "a@b.com", BoxAction::Manual, None),
        ],
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn copy(side: CopySide, party_time: &str) -> ExtractedCopy {
    ExtractedCopy {
        side,
        values: map(&[
            ("bride_name", "Nguyễn Thị Phương Loan"),
            ("groom_name", "Trần Trường Giang"),
            ("ceremony_solar_date", "19.12.2026"),
            ("party_time", party_time),
        ]),
        solar_dates: map(&[("ceremony_solar_date", "2026-12-19")]),
    }
}

#[test]
fn extracts_only_the_fields_the_patterns_use() {
    let mut fields = fields_used_by_map(&template_map());
    fields.sort();
    assert_eq!(fields, vec!["bride_name", "ceremony_solar_date", "groom_name", "party_time"]);
}

#[test]
fn renders_fill_boxes_per_copy_takes_ai_text_for_ai_boxes_leaves_manual_and_incomplete_boxes_empty() {
    let ai = TextMapping {
        copies: vec![MappedCopy { side: CopySide::NhaGai, changes: map(&[("LBstory", "Loan và Giang gặp nhau…")]), unfilled: vec![] }],
        unmatched: vec![],
    };
    let fill = fill_from_map(&template_map(), &[copy(CopySide::NhaGai, "18h"), copy(CopySide::NhaTrai, "")], Some(&ai));
    assert_eq!(fill.text_fields, vec!["LBnames", "LBdate", "LBparty", "LBstory", "LBmail"], "keep boxes are not shown");
    assert_eq!(fill.field_labels["LBdate"], "Trang 2: Thứ Tư, 16.12.2026");
    assert_eq!(
        fill.copies[0].values,
        map(&[
            ("LBnames", "Phương Loan & Trường Giang"),
            ("LBdate", "Thứ Bảy, 19.12.2026"),
            ("LBparty", "LỄ VU QUY - Tiệc lúc 18h"),
            ("LBstory", "Loan và Giang gặp nhau…"),
            ("LBmail", ""),
        ])
    );
    assert_eq!(fill.copies[1].values["LBparty"], "", "missing party time leaves the box for the user");
    assert_eq!(fill.copies[1].values["LBstory"], "");
}

#[test]
fn same_input_always_renders_the_same_text() {
    let a = fill_from_map(&template_map(), &[copy(CopySide::NhaGai, "")], None);
    let b = fill_from_map(&template_map(), &[copy(CopySide::NhaGai, "")], None);
    assert_eq!(a, b);
}
