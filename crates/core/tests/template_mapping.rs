use serde_json::json;
use std::collections::BTreeMap;
use wedding_core::ai::classify_template_images::{TemplateImageInfo, normalize_image_kinds};
use wedding_core::ai::extract_content::{CopyMode, CopySide, sides_for};
use wedding_core::ai::map_template_text::{MappedCopy, normalize_text_mapping};
use wedding_core::canva::design_structure::TemplateText;
use wedding_core::orders::written_text_check::looks_like_sample_details;

fn text(element_id: &str, page: u32, section: u32, top: f64, text: &str) -> TemplateText {
    TemplateText { element_id: element_id.into(), locator_id: String::new(), page, section, top, text: text.into(), height: None }
}

fn texts() -> Vec<TemplateText> {
    vec![
        text("LBname", 1, 1, 0.0, "Queendy & Linda"),
        text("LBdate", 1, 1, 10.0, "21.12.2026"),
        text("LBmail", 2, 2, 0.0, "qenlin@gmail.com"),
    ]
}

#[test]
fn text_mapping_keeps_known_boxes_drops_unchanged_text_and_unknown_ids() {
    let result = normalize_text_mapping(
        &json!({
            "copies": [
                {
                    "side": "nha_gai",
                    "changes": [{ "id": "LBname", "text": "Loan & Giang" }, { "id": "LBdate", "text": "21.12.2026" }, { "id": "LBhack", "text": "x" }],
                    "unfilled": ["LBmail", "LBname", "nope"],
                },
            ],
            "unmatched": ["Lễ ăn hỏi 15/12", ""],
        }),
        &texts(),
        &sides_for(CopyMode::Both),
    );
    assert_eq!(
        result.copies[0],
        MappedCopy {
            side: CopySide::NhaGai,
            changes: BTreeMap::from([("LBname".to_string(), "Loan & Giang".to_string())]),
            unfilled: vec!["LBmail".into()],
        }
    );
    assert_eq!(
        result.copies[1],
        MappedCopy { side: CopySide::NhaTrai, changes: BTreeMap::new(), unfilled: vec![] },
        "missing side still gets an entry"
    );
    assert_eq!(result.unmatched, vec!["Lễ ăn hỏi 15/12"]);
}

#[test]
fn sample_couple_details_are_detected_in_unchanged_boxes() {
    assert!(looks_like_sample_details("15.05.2025 -  DẠM NGÕ"));
    assert!(looks_like_sample_details("If there any questions, email us on: qenlin@gmail.com"));
    assert!(looks_like_sample_details("Gọi 0912345678"));
    assert!(looks_like_sample_details(&"Có những cuộc gặp gỡ ".repeat(15)));
    assert!(!looks_like_sample_details("save the date"));
    assert!(!looks_like_sample_details("Chạm để mở"));
}

#[test]
fn image_kinds_only_images_labelled_photo_are_replaced() {
    let images: Vec<TemplateImageInfo> = ["MA1", "MA2", "MA3"]
        .into_iter()
        .map(|media_id| TemplateImageInfo {
            media_id: media_id.into(),
            thumbnail: Some(b"x".to_vec()),
            smart_tags: vec![],
            own_upload: true,
            in_photo_holder: false,
        })
        .collect();
    let photos = normalize_image_kinds(
        &json!({ "images": [{ "index": 1, "kind": "photo" }, { "index": 2, "kind": "decor" }, { "index": 9, "kind": "photo" }] }),
        &images,
    );
    assert_eq!(photos.into_iter().collect::<Vec<_>>(), vec!["MA1"]);
}
