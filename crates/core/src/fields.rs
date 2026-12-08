//! Canva Brand Template dataset fields and the autofill payload built from the customer's values.
use crate::lunar::calendar::format_lunar_from_iso;
use regex::Regex;
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::LazyLock;

/// One field of a Canva dataset: `{ "type": "text" | "image" | "chart" | ... }` (other keys ignored).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetField {
    #[serde(rename = "type")]
    pub field_type: String,
}

/// A Canva dataset (`GET /designs/{id}/dataset` -> `dataset`), keeping the field order Canva returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dataset(pub Vec<(String, DatasetField)>);

impl Serialize for Dataset {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, field) in &self.0 {
            map.serialize_entry(name, field)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Dataset {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DatasetVisitor;
        impl<'de> Visitor<'de> for DatasetVisitor {
            type Value = Dataset;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map of dataset fields")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Dataset, A::Error> {
                let mut fields: Vec<(String, DatasetField)> = Vec::new();
                while let Some((name, field)) = access.next_entry::<String, DatasetField>()? {
                    // A repeated key replaces the earlier value in place, as in a JSON object.
                    match fields.iter_mut().find(|(n, _)| *n == name) {
                        Some(slot) => slot.1 = field,
                        None => fields.push((name, field)),
                    }
                }
                Ok(Dataset(fields))
            }
        }
        deserializer.deserialize_map(DatasetVisitor)
    }
}

/// One value of the Canva autofill payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AutofillValue {
    Text { text: String },
    Image { asset_id: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitDataset {
    pub text_fields: Vec<String>,
    pub image_fields: Vec<String>,
    pub unsupported: Vec<String>,
}

pub fn split_dataset(dataset: &Dataset) -> SplitDataset {
    let mut result = SplitDataset::default();
    for (name, field) in &dataset.0 {
        match field.field_type.as_str() {
            "text" => result.text_fields.push(name.clone()),
            "image" => result.image_fields.push(name.clone()),
            _ => result.unsupported.push(name.clone()),
        }
    }
    result
}

static LUNAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)lunar").expect("valid regex"));

pub fn is_lunar_field(name: &str) -> bool {
    LUNAR.is_match(name)
}

/// Fills every "*lunar*" text field from the ISO date of its "*solar*" twin
/// (e.g. lunar_date <- solar_date, party_lunar_date <- party_solar_date). Code always wins over AI.
pub fn derive_lunar_fields(
    text_fields: &[String],
    values: &BTreeMap<String, String>,
    solar_dates: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut result = values.clone();
    let iso_by_lower_name: HashMap<String, &str> = solar_dates.iter().map(|(field, iso)| (field.to_lowercase(), iso.as_str())).collect();
    for field in text_fields.iter().filter(|f| is_lunar_field(f)) {
        let twin = field.to_lowercase().replace("lunar", "solar");
        let lunar_text = iso_by_lower_name.get(&twin).filter(|iso| !iso.is_empty()).and_then(|iso| format_lunar_from_iso(iso));
        result.insert(field.clone(), lunar_text.unwrap_or_default());
    }
    result
}

pub fn find_missing_fields(text_fields: &[String], values: &BTreeMap<String, String>) -> Vec<String> {
    text_fields
        .iter()
        .filter(|field| values.get(*field).is_none_or(|v| v.trim().is_empty()))
        .cloned()
        .collect()
}

/// Builds the Canva autofill payload. Empty fields are omitted so Canva keeps the template's default.
pub fn build_autofill_data(
    text_values: &BTreeMap<String, String>,
    slot_assets: &BTreeMap<String, String>,
) -> BTreeMap<String, AutofillValue> {
    let mut data = BTreeMap::new();
    for (field, text) in text_values {
        if !text.trim().is_empty() {
            data.insert(field.clone(), AutofillValue::Text { text: text.clone() });
        }
    }
    for (slot, asset_id) in slot_assets {
        data.insert(slot.clone(), AutofillValue::Image { asset_id: asset_id.clone() });
    }
    data
}
