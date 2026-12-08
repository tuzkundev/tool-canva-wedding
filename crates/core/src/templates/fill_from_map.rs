//! Turns an approved template map plus the customer's extracted facts into the text of every box, per
//! copy. "fill" boxes are rendered by code; "ai" boxes take the AI's rewrite; "manual" boxes stay empty
//! (shown as "needs attention" in the review). "keep" boxes are never touched.
use super::map::{BoxAction, RenderContext, TemplateMap, is_map_field, pattern_fields, render_pattern};
use crate::ai::extract_content::{CopySide, ExtractedCopy};
use crate::ai::map_template_text::TextMapping;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The text values of one invitation copy, keyed by field (or text box) name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideValues {
    pub side: CopySide,
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapFill {
    pub text_fields: Vec<String>,
    pub field_labels: BTreeMap<String, String>,
    pub copies: Vec<SideValues>,
}

/// Customer fields the map's patterns read: the only ones the AI needs to extract.
pub fn fields_used_by_map(map: &TemplateMap) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    for b in &map.boxes {
        let Some(pattern) = b.pattern.as_deref().filter(|p| b.action == BoxAction::Fill && !p.is_empty()) else { continue };
        for field in pattern_fields(pattern) {
            if is_map_field(&field) && !fields.contains(&field) {
                fields.push(field);
            }
        }
    }
    fields
}

/// Values for rendering: date fields take the ISO date the extraction recorded, not the display text.
fn render_values(copy: &ExtractedCopy) -> BTreeMap<String, String> {
    let mut values = copy.values.clone();
    for (field, value) in values.iter_mut() {
        if field.ends_with("_solar_date") {
            *value = copy.solar_dates.get(field).cloned().unwrap_or_default();
        }
    }
    values
}

pub fn fill_from_map(map: &TemplateMap, extracted: &[ExtractedCopy], ai: Option<&TextMapping>) -> MapFill {
    let shown: Vec<_> = map.boxes.iter().filter(|b| b.action != BoxAction::Keep).collect();
    let text_fields = shown.iter().map(|b| b.element_id.clone()).collect();
    let field_labels = shown.iter().map(|b| (b.element_id.clone(), format!("Trang {}: {}", b.page, b.sample))).collect();
    let copies = extracted
        .iter()
        .map(|copy| {
            let values = render_values(copy);
            let ai_copy = ai.and_then(|ai| ai.copies.iter().find(|c| c.side == copy.side));
            let out = shown
                .iter()
                .map(|b| {
                    let text = match b.action {
                        BoxAction::Fill => render_pattern(b.pattern.as_deref().unwrap_or(""), RenderContext { values: &values, side: copy.side })
                            .text
                            .unwrap_or_default(),
                        BoxAction::Ai => ai_copy.and_then(|c| c.changes.get(&b.element_id)).cloned().unwrap_or_default(),
                        BoxAction::Keep | BoxAction::Manual => String::new(),
                    };
                    (b.element_id.clone(), text)
                })
                .collect();
            SideValues { side: copy.side, values: out }
        })
        .collect();
    MapFill { text_fields, field_labels, copies }
}
