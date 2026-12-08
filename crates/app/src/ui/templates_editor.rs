//! Map editor of Quản lý mẫu: an action per text box, a pattern with "+ Chèn trường…" and a live check
//! (✓ / △ / ✗ and "Ví dụ") for boxes filled from a pattern.
use egui::{RichText, Ui};
use wedding_core::templates::checks::{BoxCheck, MapView};
use wedding_core::templates::map::{BoxAction, MapBox, TemplateMapStatus};
use wedding_core::templates::service::{BoxEdit, SaveMapInput, check_box, map_meta};

use crate::theme::{self, Tone};

const ACTIONS: [(BoxAction, &str); 4] = [
    (BoxAction::Fill, "Điền theo khuôn"),
    (BoxAction::Keep, "Giữ nguyên"),
    (BoxAction::Ai, "AI viết lại mỗi đơn"),
    (BoxAction::Manual, "Sửa tay mỗi đơn"),
];

pub struct MapEditor {
    pub view: MapView,
    pub only_active: bool,
}

pub fn status_chip(ui: &mut Ui, status: TemplateMapStatus) {
    match status {
        TemplateMapStatus::Approved => theme::chip(ui, "Đã duyệt", Tone::Ok),
        TemplateMapStatus::Draft => theme::chip(ui, "Bản nháp", Tone::Accent),
    };
}

/// Every insertable placeholder with its label, like `fieldPicker` in templates.js.
pub fn picker_options() -> Vec<(String, String)> {
    let meta = map_meta();
    let mut options = Vec::new();
    for (f, label) in meta.fields.iter().chain(meta.computed_fields) {
        options.push((format!("{{{f}}}"), label.to_string()));
        if f.ends_with("_name") && *f != "ceremony_name" {
            options.push((format!("{{{f}|last2}}"), format!("{label} · tên gọi 2 chữ")));
            options.push((format!("{{{f}|last1}}"), format!("{label} · tên gọi 1 chữ")));
        }
        if f.ends_with("_solar_date") {
            options.push((format!("{{{f}|weekday}}"), format!("{label} · thứ")));
            options.push((
                format!("{{{f}|lunar}}"),
                format!("{label} · ngày âm đầy đủ"),
            ));
            options.push((
                format!("{{{f}|lunar_dm}}"),
                format!("{label} · ngày/tháng âm"),
            ));
        }
    }
    options
}

/// Inserts `snippet` at a character index (clamped), returning the new text and cursor index.
pub fn insert_at(text: &str, char_index: usize, snippet: &str) -> (String, usize) {
    let byte = text
        .char_indices()
        .nth(char_index)
        .map_or(text.len(), |(b, _)| b);
    let mut out = String::with_capacity(text.len() + snippet.len());
    out.push_str(&text[..byte]);
    out.push_str(snippet);
    out.push_str(&text[byte..]);
    (out, text[..byte].chars().count() + snippet.chars().count())
}

fn needs_review(check: &BoxCheck) -> bool {
    check.reproduces != Some(true) || check.notes.as_ref().is_some_and(|n| !n.is_empty())
}

impl MapEditor {
    pub fn new(view: MapView) -> Self {
        Self {
            view,
            only_active: true,
        }
    }

    pub fn recheck(&mut self, i: usize) {
        let check = check_box(&self.view.map.boxes[i], &self.view.map.sample_values);
        if let Some(slot) = self.view.checks.get_mut(i) {
            *slot = check;
        }
    }

    fn recheck_all(&mut self) {
        for i in 0..self.view.map.boxes.len() {
            self.recheck(i);
        }
    }

    /// Boxes with a pattern that does not rebuild the sample (asked about before approving).
    pub fn unchecked_count(&self) -> usize {
        self.view
            .map
            .boxes
            .iter()
            .zip(&self.view.checks)
            .filter(|(b, c)| b.action == BoxAction::Fill && c.reproduces != Some(true))
            .count()
    }

    pub fn save_input(&self, approve: bool) -> SaveMapInput {
        let map = &self.view.map;
        SaveMapInput {
            boxes: Some(
                map.boxes
                    .iter()
                    .map(|b| BoxEdit {
                        element_id: Some(b.element_id.clone()),
                        action: Some(b.action.as_str().to_string()),
                        pattern: b.pattern.clone(),
                    })
                    .collect(),
            ),
            sample_values: Some(map.sample_values.clone()),
            approve,
        }
    }

    fn summary(&self) -> String {
        let boxes = &self.view.map.boxes;
        let count = |a: BoxAction| boxes.iter().filter(|b| b.action == a).count();
        let bad = boxes
            .iter()
            .zip(&self.view.checks)
            .filter(|(b, c)| b.action == BoxAction::Fill && needs_review(c))
            .count();
        let tail = if bad > 0 {
            format!(" · {bad} ô cần xem lại")
        } else {
            String::new()
        };
        format!(
            "{} điền theo khuôn · {} AI viết lại · {} sửa tay · {} giữ nguyên{tail}",
            count(BoxAction::Fill),
            count(BoxAction::Ai),
            count(BoxAction::Manual),
            count(BoxAction::Keep)
        )
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let m = &self.view.map;
        if self.view.stale == Some(true) {
            theme::note(ui, Tone::Bad, "Mẫu trong Canva đã thay đổi", |ui| {
                ui.label("Ô chữ của mẫu khác với lúc lập bản đồ. Các đơn đang dùng cách cũ (AI tự đoán). Bấm \"AI đề xuất\" lại với link mẫu này rồi duyệt.");
            });
        } else if m.status != TemplateMapStatus::Approved {
            theme::note(ui, Tone::Warn, "Chưa duyệt", |ui| {
                ui.label("Đơn dùng mẫu này vẫn để AI tự đoán từng ô cho tới khi bạn bấm \"Duyệt bản đồ\".");
            });
        }
        self.sample_values(ui);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.only_active, "Ẩn ô \"Giữ nguyên\"");
            theme::hint(ui, &self.summary());
        });
        ui.add_space(4.0);
        for i in 0..self.view.map.boxes.len() {
            if self.only_active && self.view.map.boxes[i].action == BoxAction::Keep {
                continue;
            }
            self.box_ui(ui, i);
        }
    }

    fn sample_values(&mut self, ui: &mut Ui) {
        let mut changed = false;
        egui::CollapsingHeader::new("Thông tin cặp mẫu AI đọc được (dùng để kiểm tra khuôn chữ)")
            .id_salt("tpl-samples")
            .show(ui, |ui| {
                egui::Grid::new("tpl-sample-grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        for (f, label) in map_meta().fields {
                            ui.label(RichText::new(*label).size(13.0));
                            // Only touched fields get a value: an untouched field stays absent, as in the stored map.
                            let mut value = self
                                .view
                                .map
                                .sample_values
                                .get(*f)
                                .cloned()
                                .unwrap_or_default();
                            let hint = if f.ends_with("_solar_date") {
                                "YYYY-MM-DD"
                            } else {
                                ""
                            };
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut value)
                                        .hint_text(hint)
                                        .desired_width(320.0),
                                )
                                .changed()
                            {
                                self.view.map.sample_values.insert(f.to_string(), value);
                                changed = true;
                            }
                            ui.end_row();
                        }
                    });
            });
        if changed {
            self.recheck_all();
        }
    }

    fn box_ui(&mut self, ui: &mut Ui, i: usize) {
        let design_id = self.view.map.design_id.clone();
        let mut recheck = false;
        egui::Frame::new()
            .fill(theme::SURFACE_2)
            .stroke(egui::Stroke::new(1.0, theme::LINE))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let left = (ui.available_width() * 0.4).max(200.0);
                ui.horizontal_top(|ui| {
                    let b = &self.view.map.boxes[i];
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        ui.label(RichText::new(format!("Trang {}", b.page)).size(12.0).color(theme::MUTED));
                        ui.add(egui::Label::new(RichText::new(&b.sample).size(13.0)).wrap());
                    });
                    ui.vertical(|ui| {
                        let b: &mut MapBox = &mut self.view.map.boxes[i];
                        let before = b.action;
                        let selected = ACTIONS.iter().find(|(a, _)| *a == b.action).map_or("", |(_, l)| l);
                        egui::ComboBox::from_id_salt(("tpl-action", &design_id, i)).selected_text(selected).width(220.0).show_ui(ui, |ui| {
                            for (action, label) in ACTIONS {
                                ui.selectable_value(&mut b.action, action, label);
                            }
                        });
                        if b.action != before {
                            if b.action == BoxAction::Fill && b.pattern.is_none() {
                                b.pattern = Some(b.sample.clone());
                            }
                            recheck = true;
                        }
                        match b.action {
                            BoxAction::Fill => recheck |= pattern_ui(ui, b, egui::Id::new(("tpl-pattern", &design_id, i))),
                            BoxAction::Ai => theme::hint(ui, "Mỗi đơn, AI viết lại ô này từ nội dung khách theo kiểu của chữ mẫu."),
                            BoxAction::Manual => theme::hint(ui, "Mỗi đơn, ô này được đánh dấu để bạn sửa tay."),
                            BoxAction::Keep => {}
                        }
                        if b.action == BoxAction::Fill {
                            if let Some(check) = self.view.checks.get(i) {
                                check_line(ui, check);
                            }
                        }
                    });
                });
            });
        ui.add_space(6.0);
        if recheck {
            self.recheck(i);
        }
    }
}

/// Pattern editor with the field picker; returns true when the pattern changed.
fn pattern_ui(ui: &mut Ui, b: &mut MapBox, id: egui::Id) -> bool {
    let pattern = b.pattern.get_or_insert_with(|| b.sample.clone());
    let rows = (pattern.lines().count() + 1).min(4);
    let mut changed = ui
        .add(
            egui::TextEdit::multiline(pattern)
                .id(id)
                .desired_rows(rows)
                .desired_width(f32::INFINITY),
        )
        .changed();
    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_salt(id.with("picker"))
        .selected_text("+ Chèn trường…")
        .width(300.0)
        .show_ui(ui, |ui| {
            for (value, label) in picker_options() {
                if ui.selectable_label(false, label).clicked() {
                    chosen = Some(value);
                }
            }
        });
    if let Some(snippet) = chosen {
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        let at = state
            .cursor
            .char_range()
            .map_or(pattern.chars().count(), |r| r.primary.index);
        let (text, cursor) = insert_at(pattern, at, &snippet);
        *pattern = text;
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(cursor),
            )));
        state.store(ui.ctx(), id);
        ui.ctx().memory_mut(|m| m.request_focus(id));
        changed = true;
    }
    changed
}

fn check_line(ui: &mut Ui, check: &BoxCheck) {
    if !check.problems.is_empty() {
        ui.label(
            RichText::new(format!("✗ {}", check.problems.join(" ")))
                .size(13.0)
                .color(theme::DANGER),
        );
    } else if check.reproduces == Some(true) {
        ui.label(
            RichText::new("✓ Dựng lại đúng chữ mẫu")
                .size(13.0)
                .color(theme::OK),
        );
    } else {
        ui.label(
            RichText::new("△ Chưa dựng lại được chữ mẫu: kiểm tra khuôn hoặc thông tin cặp mẫu")
                .size(13.0)
                .color(theme::WARN),
        );
    }
    for n in check.notes.iter().flatten() {
        ui.label(
            RichText::new(format!("△ {n}"))
                .size(13.0)
                .color(theme::WARN),
        );
    }
    if let Some(demo) = &check.demo {
        ui.label(
            RichText::new(format!("Ví dụ: {demo}"))
                .size(13.0)
                .color(theme::MUTED),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_at_character_index_with_diacritics() {
        assert_eq!(
            insert_at("Lễ Vu Quy", 3, "{x}"),
            ("Lễ {x}Vu Quy".to_string(), 6)
        );
        assert_eq!(insert_at("ab", 99, "{y}"), ("ab{y}".to_string(), 5));
    }

    #[test]
    fn picker_has_name_and_date_filters() {
        let options = picker_options();
        assert!(options.iter().any(|(v, _)| v == "{bride_name|last2}"));
        assert!(options.iter().any(|(v, _)| v == "{party_solar_date|lunar}"));
        assert!(!options.iter().any(|(v, _)| v == "{ceremony_name|last1}"));
    }
}
