use std::collections::BTreeMap;
use wedding_core::fields::{AutofillValue, Dataset, SplitDataset, build_autofill_data, derive_lunar_fields, find_missing_fields, split_dataset};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn splits_a_canva_dataset_into_text_image_and_unsupported_fields() {
    let dataset: Dataset = serde_json::from_str(r#"{ "bride_name": { "type": "text" }, "s01_photo_1": { "type": "image" }, "chart": { "type": "chart" } }"#)
        .expect("dataset JSON");
    assert_eq!(
        split_dataset(&dataset),
        SplitDataset { text_fields: strings(&["bride_name"]), image_fields: strings(&["s01_photo_1"]), unsupported: strings(&["chart"]) }
    );
}

#[test]
fn derives_lunar_fields_from_their_solar_twins_and_overrides_ai_values() {
    let fields = strings(&["solar_date", "lunar_date", "party_solar_date", "party_lunar_date", "other_lunar_date"]);
    let values = map(&[("solar_date", "17.02.2026"), ("lunar_date", "AI guess"), ("party_solar_date", "22/03/2023")]);
    let result = derive_lunar_fields(&fields, &values, &map(&[("solar_date", "2026-02-17"), ("party_solar_date", "2023-03-22")]));
    assert_eq!(result["lunar_date"], "ngày 01 tháng 01 năm Bính Ngọ");
    assert_eq!(result["party_lunar_date"], "ngày 01 tháng 02 nhuận năm Quý Mão");
    assert_eq!(result["other_lunar_date"], "", "no solar source means empty, reported as missing");
}

#[test]
fn finds_missing_fields_and_omits_them_from_the_autofill_payload() {
    let values = map(&[("bride_name", "Lan"), ("groom_name", "  "), ("venue", "Nhà hàng A")]);
    assert_eq!(find_missing_fields(&strings(&["bride_name", "groom_name", "venue", "time"]), &values), strings(&["groom_name", "time"]));
    let expected = BTreeMap::from([
        ("bride_name".to_string(), AutofillValue::Text { text: "Lan".into() }),
        ("venue".to_string(), AutofillValue::Text { text: "Nhà hàng A".into() }),
        ("s01_photo_1".to_string(), AutofillValue::Image { asset_id: "asset1".into() }),
    ]);
    let data = build_autofill_data(&values, &map(&[("s01_photo_1", "asset1")]));
    assert_eq!(data, expected);
    // Same wire format as the Canva autofill API.
    assert_eq!(serde_json::to_value(&data["s01_photo_1"]).expect("json"), serde_json::json!({ "type": "image", "asset_id": "asset1" }));
}
