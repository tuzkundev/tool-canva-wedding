use std::collections::BTreeMap;

use serde_json::json;
use wedding_core::ai::extract_content::CopySide;
use wedding_core::orders::store::Order;
use wedding_core::orders::workflow::{FillEdits, TemplateCheck, design_title, to_review_model, upload_name};
use wedding_core::templates::map::{BoxAction, MapBox, TemplateMap, TemplateMapStatus};
use wedding_core::templates::service::{BoxEdit, SaveMapInput, apply_edits};

#[test]
fn template_check_serialises_like_the_former_api() {
    let check = TemplateCheck::Edit { design_id: "D1".into(), title: "Mẫu".into(), text_count: 12, image_count: 5, page_count: 3, warnings: vec![] };
    assert_eq!(
        serde_json::to_value(&check).unwrap(),
        json!({ "mode": "edit", "designId": "D1", "title": "Mẫu", "textCount": 12, "imageCount": 5, "pageCount": 3, "warnings": [] })
    );
    let autofill = TemplateCheck::Autofill { design_id: "D2".into(), text_fields: vec!["bride_name".into()], image_slots: vec![], warnings: vec![] };
    assert_eq!(serde_json::to_value(&autofill).unwrap()["mode"], "autofill");
}

#[test]
fn design_titles_use_both_names_or_a_dated_fallback() {
    let values = BTreeMap::from([("bride_name".to_string(), "Nga".to_string()), ("groom_name".to_string(), "Dương".to_string())]);
    assert_eq!(design_title(&values, CopySide::NhaGai, None), "Nga & Dương - Nhà gái");
    let fallback = design_title(&BTreeMap::new(), CopySide::Chung, Some("Thiệp Hoa"));
    assert!(fallback.starts_with("Thiệp Hoa - Bản chung - "), "{fallback}");
    assert!(design_title(&BTreeMap::new(), CopySide::Chung, Some("")).starts_with("Thiệp cưới - Bản chung - "));
}

#[test]
fn upload_names_keep_the_base_name_with_a_jpg_extension() {
    assert_eq!(upload_name("IMG_0001.HEIC"), "IMG_0001.jpg");
    assert_eq!(upload_name("folder/anh cuoi.final.png"), "anh cuoi.final.jpg");
    assert_eq!(upload_name("noext"), "noext.jpg");
}

#[test]
fn review_model_adds_labels_missing_fields_thumbnails_and_tone_fit() {
    let order: Order = serde_json::from_value(json!({
        "id": "0b6a8c2e-1111-4222-8333-444455556666", "createdAt": "x", "designId": "D1", "mode": "edit",
        "fieldLabels": { "E1": "Trang 1: Lan & Minh", "E2": "Trang 2: 10h00" },
        "slotTones": { "s01_photo_1": { "mono": true, "saturation": 0.0, "brightness": 0.3, "warmth": 0.0, "colorfulness": 0.0 } },
        "textFields": ["E1", "E2"],
        "imageSlots": [{ "name": "s01_photo_1", "slide": 1, "index": 1, "conforming": true }],
        "warnings": [], "unmatched": [], "contentChecks": [], "photoLinks": [], "photoSource": "upload",
        "photos": [{ "id": "p1", "originalName": "a.jpg", "orientation": "portrait", "theme": "studio", "quality": 8, "order": 1,
                     "tone": { "mono": false, "saturation": 0.5, "brightness": 0.6, "warmth": 0.1, "colorfulness": 0.5 } }],
        "copies": [{ "side": "chung", "values": { "E1": "Nga & Dương", "E2": "" } }],
        "assignment": { "assignments": { "s01_photo_1": "p1" }, "unused": [], "emptySlots": [] }
    }))
    .unwrap();
    let review = to_review_model(&order).unwrap();
    assert_eq!(review.copies[0].label, "Bản chung");
    assert_eq!(review.copies[0].missing, ["E2"]);
    assert!(review.photos[0].thumb_path.ends_with("0b6a8c2e-1111-4222-8333-444455556666/p1-thumb.jpg"));
    let tone = review.tone.clone().expect("tone review");
    assert_eq!(tone.slots["s01_photo_1"], "đen trắng, tối");
    let (distance, mismatch) = tone.fit["s01_photo_1"]["p1"];
    assert!(mismatch && distance > 1.0);
    let value = serde_json::to_value(&review).unwrap();
    assert!(value["photos"][0]["thumbPath"].is_string() && value["photos"][0]["originalName"] == "a.jpg");
    assert_eq!(value["templateMap"], serde_json::Value::Null);
}

#[test]
fn fill_edits_accept_partial_json() {
    let edits: FillEdits = serde_json::from_value(json!({ "assignments": { "s01_photo_1": "p2" } })).unwrap();
    assert!(edits.copies.is_empty());
    assert_eq!(edits.assignments["s01_photo_1"], "p2");
}

#[test]
fn map_edits_change_actions_patterns_and_sample_values() {
    let mut map = TemplateMap {
        design_id: "DAH123456".into(),
        title: "t".into(),
        status: TemplateMapStatus::Draft,
        fingerprint: "f".into(),
        boxes: vec![
            MapBox { element_id: "A".into(), page: 1, sample: "Lan & Minh".into(), action: BoxAction::Keep, pattern: None },
            MapBox { element_id: "B".into(), page: 2, sample: "10h00".into(), action: BoxAction::Fill, pattern: Some("{party_time}".into()) },
        ],
        sample_values: BTreeMap::new(),
        updated_at: "u".into(),
    };
    let input = SaveMapInput {
        boxes: Some(vec![
            BoxEdit { element_id: Some("A".into()), action: Some("fill".into()), pattern: None },
            BoxEdit { element_id: Some("B".into()), action: Some("bogus".into()), pattern: Some("{ceremony_time}".into()) },
            BoxEdit { element_id: None, action: Some("ai".into()), pattern: None },
        ]),
        sample_values: Some(BTreeMap::from([
            ("bride_name".to_string(), "  Lan ".to_string()),
            ("unknown".to_string(), "x".to_string()),
            ("groom_name".to_string(), " ".to_string()),
        ])),
        approve: false,
    };
    apply_edits(&mut map, &input);
    assert_eq!(map.boxes[0].action, BoxAction::Fill);
    assert_eq!(map.boxes[0].pattern.as_deref(), Some("Lan & Minh"), "a new fill box starts from its sample text");
    assert_eq!(map.boxes[1].action, BoxAction::Fill, "unknown actions keep the current one");
    assert_eq!(map.boxes[1].pattern.as_deref(), Some("{ceremony_time}"));
    assert_eq!(map.sample_values, BTreeMap::from([("bride_name".to_string(), "Lan".to_string())]));
}
