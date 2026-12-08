use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use wedding_core::canva::api::{CreatedDesign, autofill_body, upload_metadata};
use wedding_core::fields::AutofillValue;

fn decoded_name(metadata: &str) -> String {
    let value: Value = serde_json::from_str(metadata).unwrap();
    String::from_utf8(STANDARD.decode(value["name_base64"].as_str().unwrap()).unwrap()).unwrap()
}

#[test]
fn upload_metadata_encodes_a_name_of_at_most_50_characters() {
    assert_eq!(decoded_name(&upload_metadata("Ảnh cưới.jpg")), "Ảnh cưới.jpg");
    assert_eq!(decoded_name(&upload_metadata("")), "photo.jpg");
    assert_eq!(decoded_name(&upload_metadata(&"ả".repeat(60))).chars().count(), 50);
}

#[test]
fn autofill_body_creates_a_new_design_from_the_source() {
    let mut data = BTreeMap::new();
    data.insert("CO_DAU".to_string(), AutofillValue::Text { text: "Lan".to_string() });
    data.insert("ANH_1".to_string(), AutofillValue::Image { asset_id: "A1".to_string() });
    let body = autofill_body("DAF1", &"t".repeat(300), &data);
    assert_eq!(body["type"], "create_from_design");
    assert_eq!(body["design_id"], "DAF1");
    assert_eq!(body["title"].as_str().unwrap().len(), 255);
    assert_eq!(body["data"], json!({ "ANH_1": { "type": "image", "asset_id": "A1" }, "CO_DAU": { "type": "text", "text": "Lan" } }));
}

#[test]
fn created_design_reads_the_autofill_result() {
    let design: CreatedDesign = serde_json::from_value(json!({
        "id": "D9", "title": "Thiệp", "urls": { "edit_url": "https://e", "view_url": "https://v" }, "thumbnail": {}
    }))
    .unwrap();
    assert_eq!(design.id, "D9");
    assert_eq!(design.urls.unwrap().edit_url.as_deref(), Some("https://e"));
}
