use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use wedding_core::canva::design_structure::{
    ImageHolder, TemplateImage, TemplateOther, TemplatePage, build_photo_slots, meaningful_texts, parse_design_content,
};
use wedding_core::orders::written_text_check::describe_uneditable;

// Trimmed copy of the real read-design shape: a scrolling page with two sections plus a fixed page.
fn content() -> Value {
    json!({
        "pages": [
            {
                "type": "concatenated_fixed",
                "isEditable": true,
                "pages": [
                    {
                        "dimensions": { "height": 2000 },
                        "elements": [
                            { "type": "text", "locator_id": "PB1-PBa-LBname", "top": 300, "textRegions": [{ "characters": "Ngoc Anh - " }, { "characters": "Duc Luong" }] },
                            { "type": "text", "locator_id": "PB1-PBa-LBquote", "top": 280, "textRegions": [{ "characters": "‘" }] },
                            { "type": "rect", "locator_id": "PB1-PBa-LBcover", "top": 100, "width": 700, "height": 1500, "fill": { "media": { "type": "image", "mediaId": "MAcover" }, "isMediaReplaceable": true } },
                        ],
                    },
                    {
                        "dimensions": { "height": 3000 },
                        "elements": [
                            {
                                "type": "group",
                                "locator_id": "PB1-PBb-LBgroup",
                                "top": 500,
                                // Members use section coordinates (the group starts at 500, so do its members).
                                "children": [
                                    { "type": "text", "locator_id": "PB1-PBb-LBgroup-LBdate", "top": 520, "textRegions": [{ "characters": "21.12.2026" }] },
                                    { "type": "rect", "locator_id": "PB1-PBb-LBgroup-LBwide", "top": 500, "width": 1000, "height": 600, "fill": { "media": { "type": "image", "mediaId": "MAwide" }, "isMediaReplaceable": true } },
                                ],
                            },
                            { "type": "embed", "locator_id": "PB1-PBb-LBmusic", "top": 1200, "url": "https://www.youtube.com/watch?v=x" },
                            { "type": "rect", "locator_id": "PB1-PBb-LBlocked", "top": 900, "width": 300, "height": 300, "fill": { "media": { "type": "image", "mediaId": "MAicon" }, "isMediaReplaceable": false } },
                        ],
                    },
                ],
            },
            {
                "type": "fixed",
                "elements": [{ "type": "rect", "locator_id": "PB2-LBcover2", "top": 0, "width": 700, "height": 1500, "fill": { "media": { "type": "image", "mediaId": "MAcover" }, "isMediaReplaceable": true } }],
            },
        ],
    })
}

fn page(index: u32, page_type: &str) -> TemplatePage {
    TemplatePage { index, page_type: page_type.into(), editable: true, width: 0.0 }
}

#[allow(clippy::too_many_arguments)]
fn image(element_id: &str, locator_id: &str, top: f64, left: f64, width: f64, height: f64, media_id: &str, holder: ImageHolder) -> TemplateImage {
    TemplateImage {
        element_id: element_id.into(),
        locator_id: locator_id.into(),
        page: 1,
        section: 1,
        top,
        left,
        width,
        height,
        media_id: media_id.into(),
        replaceable: true,
        holder,
    }
}

#[test]
fn flattens_pages_sections_and_groups_into_texts_and_images_in_reading_order() {
    let s = parse_design_content(&content());
    assert_eq!(s.pages, vec![page(1, "concatenated_fixed"), page(2, "fixed")]);
    let texts: Vec<(&str, u32, u32, f64, &str)> = s.texts.iter().map(|t| (t.element_id.as_str(), t.page, t.section, t.top, t.text.as_str())).collect();
    assert_eq!(
        texts,
        vec![
            ("LBquote", 1, 1, 280.0, "‘"),
            ("LBname", 1, 1, 300.0, "Ngoc Anh - Duc Luong"),
            ("LBdate", 1, 2, 2520.0, "21.12.2026"),
        ]
    );
    let images: Vec<(&str, u32, bool)> = s.images.iter().map(|i| (i.element_id.as_str(), i.section, i.replaceable)).collect();
    assert_eq!(images, vec![("LBcover", 1, true), ("LBwide", 2, true), ("LBlocked", 2, false), ("LBcover2", 3, true)]);
    let meaningful: Vec<String> = meaningful_texts(&s.texts).into_iter().map(|t| t.element_id).collect();
    assert_eq!(meaningful, vec!["LBname", "LBdate"]);
    assert_eq!(s.others, vec![TemplateOther { page: 1, other_type: "embed".into(), url: Some("https://www.youtube.com/watch?v=x".into()) }]);
    assert!(describe_uneditable(&s)[0].starts_with("Trang 1: có nhạc/video YouTube"));
}

#[test]
fn reads_each_cell_of_a_photo_grid_as_its_own_image_with_the_cell_locator() {
    let s = parse_design_content(&json!({
        "pages": [
            {
                "type": "fixed",
                "elements": [
                    {
                        "type": "grid",
                        "locator_id": "PB1-LBgrid",
                        "top": 50,
                        "left": 10,
                        "width": 1000,
                        "height": 1200,
                        "templateAreas": ["a b", "c c"],
                        "cells": [
                            { "id": "a", "locator_id": "PB1-LBgrid-a", "fill": { "media": { "type": "image", "mediaId": "MAa", "imageBox": { "width": 600, "height": 900 } }, "isMediaReplaceable": true } },
                            { "id": "b", "locator_id": "PB1-LBgrid-b", "fill": { "color": "#fff" } },
                            { "id": "c", "locator_id": "PB1-LBgrid-c", "fill": { "media": { "type": "image", "mediaId": "MAc" }, "isMediaReplaceable": true } },
                        ],
                    },
                ],
            },
        ],
    }));
    assert_eq!(
        s.images,
        vec![
            image("LBgrid-a", "PB1-LBgrid-a", 50.0, 10.0, 500.0, 600.0, "MAa", ImageHolder::Grid),
            // "c c" spans the whole second row
            image("LBgrid-c", "PB1-LBgrid-c", 650.0, 10.0, 1000.0, 600.0, "MAc", ImageHolder::Grid),
        ]
    );
}

#[test]
fn reads_a_canva_frame_shape_with_an_image_filled_path_as_a_photo_holder() {
    let s = parse_design_content(&json!({
        "pages": [
            {
                "type": "fixed",
                "elements": [
                    { "type": "shape", "locator_id": "PB1-LBframe", "top": 10, "width": 440, "height": 437, "paths": [{ "d": "M0 0H64V64H0z", "fill": { "media": { "type": "image", "mediaId": "MAcouple" }, "isMediaReplaceable": true } }] },
                    { "type": "shape", "locator_id": "PB1-LBdeco", "top": 20, "width": 100, "height": 100, "paths": [{ "d": "M0 0", "fill": { "color": { "type": "solid", "color": "#fff" } } }] },
                ],
            },
        ],
    }));
    assert_eq!(s.images, vec![image("LBframe", "PB1-LBframe", 10.0, 0.0, 440.0, 437.0, "MAcouple", ImageHolder::Frame)]);
}

#[test]
fn builds_one_slot_per_distinct_sample_photo_numbered_by_section_with_orientation_hints() {
    let s = parse_design_content(&content());
    let ids: HashSet<String> = ["MAcover", "MAwide", "MAicon"].into_iter().map(String::from).collect();
    let slots = build_photo_slots(&s.images, &ids);
    assert_eq!(slots.slot_names, vec!["s01_photo_1_doc", "s02_photo_1_ngang"]);
    let expected: BTreeMap<String, Vec<String>> = BTreeMap::from([
        ("s01_photo_1_doc".to_string(), vec!["LBcover".to_string(), "LBcover2".to_string()]),
        ("s02_photo_1_ngang".to_string(), vec!["LBwide".to_string()]),
    ]);
    assert_eq!(slots.slot_elements, expected);
}
