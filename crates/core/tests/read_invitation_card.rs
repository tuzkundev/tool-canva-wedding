use serde_json::json;
use wedding_core::ai::read_invitation_card::{CardItem, normalize_card_items};

fn item(label: &str, value: &str) -> CardItem {
    CardItem { label: label.into(), value: value.into() }
}

#[test]
fn card_items_are_trimmed_empty_values_and_duplicates_across_photos_dropped() {
    let items = normalize_card_items(&json!({
        "items": [
            { "label": " Cô dâu ", "value": " Nguyễn Thị Lan " },
            { "label": "Chú rể", "value": "" },
            { "label": "cô dâu", "value": "nguyễn thị lan" },
            { "label": "", "value": "Thứ Bảy, 20.12.2026" },
            { "label": 3, "value": 7 },
        ],
    }));
    assert_eq!(items, vec![item("Cô dâu", "Nguyễn Thị Lan"), item("Thông tin", "Thứ Bảy, 20.12.2026")]);
}

#[test]
fn missing_items_yield_an_empty_list() {
    assert_eq!(normalize_card_items(&json!({})), vec![]);
}
