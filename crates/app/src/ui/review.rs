//! Step 2 "Xem lại": per-copy text fields (flagged ones in yellow), photo slots and pool, side notes.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use egui::{RichText, Ui};
use wedding_core::ai::extract_content::CopySide;
use wedding_core::orders::store::OrderMode;
use wedding_core::orders::workflow::{FillEdits, OrderReview, ReviewPhoto};
use wedding_core::photos::slot_assignment::ImageSlot;
use wedding_core::templates::fill_from_map::SideValues;

use super::{Env, photo_pool};
use crate::theme::{self, Tone, Weight};
use crate::anim;

const SIDE_ORDER: [CopySide; 3] = [CopySide::NhaGai, CopySide::NhaTrai, CopySide::Chung];
const SIDE_WIDTH: f32 = 300.0;
const MIN_MAIN_WIDTH: f32 = 420.0;

pub struct ReviewState {
    pub review: OrderReview,
    /// side -> fields still needing attention.
    pub flagged: HashMap<CopySide, BTreeSet<String>>,
    /// slot -> photo id.
    pub assignments: BTreeMap<String, String>,
    pub selected_slot: Option<String>,
    pub active_side: Option<CopySide>,
    pub only_flagged: bool,
    pub unused_only: bool,
    /// Scroll the photo card into view on the next frame (set by the demo hooks).
    pub reveal_photos: bool,
}

impl ReviewState {
    pub fn new(review: OrderReview) -> Self {
        Self {
            flagged: review
                .copies
                .iter()
                .map(|c| (c.side, c.missing.iter().cloned().collect()))
                .collect(),
            assignments: review.assignment.assignments.clone(),
            active_side: review.copies.first().map(|c| c.side),
            selected_slot: None,
            only_flagged: false,
            unused_only: false,
            reveal_photos: false,
            review,
        }
    }

    pub fn edits(&self) -> FillEdits {
        FillEdits {
            copies: self
                .review
                .copies
                .iter()
                .map(|c| SideValues {
                    side: c.side,
                    values: c.values.clone(),
                })
                .collect(),
            assignments: self.assignments.clone(),
        }
    }

    pub fn photo(&self, id: &str) -> Option<&ReviewPhoto> {
        self.review.photos.iter().find(|p| p.photo.id == id)
    }

    pub fn slot_of_photo(&self, photo_id: &str) -> Option<String> {
        self.assignments
            .iter()
            .find(|(_, p)| p.as_str() == photo_id)
            .map(|(s, _)| s.clone())
    }

    /// (distance, mismatch) of a photo in a slot, or `None` when tone was not measured.
    pub fn tone_fit(&self, slot: &str, photo_id: &str) -> Option<(f64, bool)> {
        self.review
            .tone
            .as_ref()?
            .fit
            .get(slot)?
            .get(photo_id)
            .copied()
    }

    pub fn mismatched_slots(&self) -> Vec<&ImageSlot> {
        self.review
            .image_slots
            .iter()
            .filter(|s| {
                self.assignments
                    .get(&s.name)
                    .and_then(|p| self.tone_fit(&s.name, p))
                    .is_some_and(|(_, bad)| bad)
            })
            .collect()
    }

    pub fn flagged_count(&self) -> usize {
        self.flagged.values().map(BTreeSet::len).sum()
    }

    /// Puts a photo into `target`; the photo's previous slot receives the displaced photo (swap),
    /// exactly like `placePhoto` in app.js. Errors when no slot is selected.
    pub fn place_photo(
        &mut self,
        photo_id: &str,
        target: Option<&str>,
    ) -> Result<(), &'static str> {
        let Some(target) = target.map(str::to_string) else {
            return Err("Bấm chọn một ô ảnh trước, hoặc kéo ảnh thả vào ô.");
        };
        let previous = self.slot_of_photo(photo_id);
        let displaced = self
            .assignments
            .insert(target.clone(), photo_id.to_string());
        if let Some(previous) = previous.filter(|p| *p != target) {
            match displaced {
                Some(d) => self.assignments.insert(previous, d),
                None => self.assignments.remove(&previous),
            };
        }
        self.selected_slot = None;
        Ok(())
    }

    /// Re-evaluates a field's flag after an edit: flagged while empty and reported missing.
    fn update_flag(&mut self, side: CopySide, field: &str) {
        let Some(copy) = self.review.copies.iter().find(|c| c.side == side) else {
            return;
        };
        let now = copy.values.get(field).is_none_or(|v| v.trim().is_empty())
            && copy.missing.iter().any(|m| m == field);
        let set = self.flagged.entry(side).or_default();
        if now {
            set.insert(field.to_string())
        } else {
            set.remove(field)
        };
    }
}

pub fn ui(ui: &mut Ui, state: &mut ReviewState, env: &mut Env<'_>) {
    let sub = if state.review.mode == OrderMode::Edit {
        "AI đã tự chọn ô chữ và ảnh cần thay. Tên mỗi ô là chữ mẫu trong template; ô để trống sẽ giữ nguyên chữ mẫu."
    } else {
        "Sửa chữ nếu cần, bấm vào ô ảnh rồi chọn ảnh khác để đổi."
    };
    theme::heading(ui, "Xem lại trước khi điền", sub);
    let main_width = ui.available_width() - SIDE_WIDTH - 20.0;
    if main_width < MIN_MAIN_WIDTH {
        // A narrow window: the notes go above the cards instead of beside them.
        super::side_notes::side_notes(ui, state, env);
        theme::card(ui, |ui| fields_card(ui, state));
        ui.add_space(theme::CARD_GAP);
        theme::card(ui, |ui| photo_pool::ui(ui, state, env));
        return;
    }
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(main_width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(main_width);
                theme::card(ui, |ui| fields_card(ui, state));
                ui.add_space(theme::CARD_GAP);
                theme::card(ui, |ui| photo_pool::ui(ui, state, env));
            },
        );
        ui.add_space(12.0);
        ui.allocate_ui_with_layout(
            egui::vec2(SIDE_WIDTH, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(SIDE_WIDTH);
                super::side_notes::side_notes(ui, state, env);
            },
        );
    });
}

fn fields_card(ui: &mut Ui, state: &mut ReviewState) {
    let mut only = state.only_flagged;
    theme::card_head(ui, None, "Nội dung thiệp", |ui| {
        theme::checkbox(ui, &mut only, "Chỉ hiện ô cần kiểm tra");
    });
    state.only_flagged = only;
    copy_tabs(ui, state);
    let Some(side) = state.active_side else {
        theme::hint(ui, "Không có ô chữ nào cần thay.");
        return;
    };
    if state.review.text_fields.is_empty() {
        theme::hint(ui, "Không có ô chữ nào cần thay.");
        return;
    }
    let flagged = state.flagged.get(&side).cloned().unwrap_or_default();
    let fields: Vec<String> = state
        .review
        .text_fields
        .iter()
        .filter(|f| !state.only_flagged || flagged.contains(*f))
        .cloned()
        .collect();
    if fields.is_empty() {
        theme::hint(ui, "Không còn ô nào cần kiểm tra ở bản này.");
        return;
    }
    for (index, field) in fields.into_iter().enumerate() {
        let label = state.review.field_labels.get(&field).cloned();
        let is_flagged = flagged.contains(&field);
        let Some(copy) = state.review.copies.iter_mut().find(|c| c.side == side) else {
            return;
        };
        let value = copy.values.entry(field.clone()).or_default();
        // Rows stagger in when the list (or the chosen copy) appears.
        let row = ui.id().with(("field", side, &field));
        let changed = anim::enter(ui, row, 0.02 * index.min(10) as f32, |ui| {
            let flag = anim::tween_bool(ui.ctx(), row.with("flag"), is_flagged, anim::BASE);
            egui::Frame::new()
                .fill(theme::WARN_SOFT.gamma_multiply(flag))
                .stroke(egui::Stroke::new(1.0, theme::WARN_LINE.gamma_multiply(flag)))
                .corner_radius(egui::CornerRadius::same(theme::R_PANEL))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        match &label {
                            Some(l) => {
                                let one_line = l.replace('\n', " ⏎ ");
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(one_line).size(13.0).medium().color(theme::TEXT),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(l);
                            }
                            None => {
                                ui.label(RichText::new(&field).monospace().size(12.0));
                            }
                        }
                        if is_flagged {
                            theme::chip(ui, "Cần kiểm tra", Tone::Warn);
                        }
                    });
                    let rows = value.lines().count().clamp(1, 12);
                    ui.add(
                        egui::TextEdit::multiline(value)
                            .desired_rows(rows)
                            .margin(theme::INPUT_MARGIN)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                })
                .inner
        });
        if changed {
            state.update_flag(side, &field);
        }
    }
}

fn copy_tabs(ui: &mut Ui, state: &mut ReviewState) {
    if state.review.copies.len() < 2 {
        return;
    }
    let mut sides: Vec<(CopySide, String)> = state
        .review
        .copies
        .iter()
        .map(|c| (c.side, c.label.clone()))
        .collect();
    sides.sort_by_key(|(s, _)| SIDE_ORDER.iter().position(|o| o == s));
    let labels: Vec<String> = sides
        .iter()
        .map(|(side, label)| match state.flagged.get(side).map_or(0, BTreeSet::len) {
            0 => label.clone(),
            count => format!("{label}  ({count})"),
        })
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = sides
        .iter()
        .position(|(side, _)| state.active_side == Some(*side))
        .unwrap_or(usize::MAX);
    if let Some(clicked) = theme::segmented(ui, "copies", &labels, selected) {
        state.active_side = Some(sides[clicked].0);
    }
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(assignments: &[(&str, &str)]) -> ReviewState {
        let review: OrderReview = serde_json::from_value(serde_json::json!({
            "orderId": "o1", "designId": "D1", "mode": "edit", "fieldLabels": {}, "textFields": ["a"],
            "imageSlots": [], "copies": [{"side": "chung", "values": {"a": ""}, "label": "Bản chung", "missing": ["a"]}],
            "photos": [], "assignment": {"assignments": {}}, "tone": null, "unmatched": [], "contentChecks": [],
            "templateMap": null, "photoLinks": [], "photoSource": "none", "warnings": []
        }))
        .expect("valid review");
        let mut s = ReviewState::new(review);
        s.assignments = assignments
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        s
    }

    #[test]
    fn placing_a_used_photo_swaps_slots() {
        let mut s = state(&[("s1", "p1"), ("s2", "p2")]);
        s.place_photo("p1", Some("s2")).expect("placed");
        assert_eq!(s.assignments.get("s1").map(String::as_str), Some("p2"));
        assert_eq!(s.assignments.get("s2").map(String::as_str), Some("p1"));
    }

    #[test]
    fn moving_into_an_empty_slot_clears_the_old_one() {
        let mut s = state(&[("s1", "p1")]);
        s.place_photo("p1", Some("s3")).expect("placed");
        assert_eq!(s.assignments.get("s1"), None);
        assert_eq!(s.assignments.get("s3").map(String::as_str), Some("p1"));
        assert!(s.place_photo("p1", None).is_err());
    }

    #[test]
    fn flag_clears_when_filled_and_returns_when_emptied() {
        let mut s = state(&[]);
        assert_eq!(s.flagged_count(), 1);
        s.review.copies[0]
            .values
            .insert("a".into(), "Thuý Nga".into());
        s.update_flag(CopySide::Chung, "a");
        assert_eq!(s.flagged_count(), 0);
        s.review.copies[0].values.insert("a".into(), "  ".into());
        s.update_flag(CopySide::Chung, "a");
        assert_eq!(s.flagged_count(), 1);
    }
}
