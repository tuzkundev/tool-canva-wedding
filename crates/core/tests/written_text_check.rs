use regex::Regex;
use std::collections::BTreeMap;
use wedding_core::canva::design_structure::TemplateText;
use wedding_core::orders::written_text_check::check_written_texts;

fn text_box(element_id: &str, text: &str, height: f64) -> TemplateText {
    TemplateText { element_id: element_id.into(), locator_id: element_id.into(), page: 2, section: 2, top: 0.0, text: text.into(), height: Some(height) }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn flags_text_that_grew_taller_than_the_sample_and_text_that_did_not_land() {
    let before = [
        text_box("LBnames", "Anh Thu & Cong Giang", 141.0),
        text_box("LBdate", "16.12.2026", 60.0),
        text_box("LBvenue", "Hoang Gia 2", 50.0),
        text_box("LBkeep", "Save the date", 40.0),
    ];
    let after = [
        text_box("LBnames", "Đám cưới của \nNguyễn Thị Phương Loan Hoàng Anh & Trần Trường Giang", 217.0),
        text_box("LBdate", "19.12.2026", 60.0),
        text_box("LBvenue", "Hoang Gia 2", 50.0),
        text_box("LBkeep", "Save the date", 40.0),
    ];
    let issues = check_written_texts(
        &before,
        &after,
        &map(&[
            ("LBnames", "Đám cưới của \nNguyễn Thị Phương Loan Hoàng Anh & Trần Trường Giang"),
            ("LBdate", "19.12.2026"),
            ("LBvenue", "Trung tâm tiệc cưới Phú Gia"),
        ]),
    );
    assert_eq!(issues.len(), 2);
    assert!(Regex::new(r"Trang 2: .*dài hơn chữ mẫu, khung chữ cao gấp 1\.5 lần").expect("regex").is_match(&issues[0]));
    assert!(issues[1].contains("không điền được, vẫn đang là \"Hoang Gia 2\""));
}

#[test]
fn small_rounding_growth_and_boxes_not_written_are_ignored() {
    let before = [text_box("A", "x", 100.0), text_box("B", "y", 100.0)];
    let after = [text_box("A", "xx", 110.0), text_box("B", "changed by hand", 300.0)];
    assert!(check_written_texts(&before, &after, &map(&[("A", "xx")])).is_empty());
}
