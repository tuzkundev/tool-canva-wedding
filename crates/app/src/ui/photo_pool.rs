//! "Ảnh theo từng phần": photo slots grouped by slide/phần, and the photo pool. Click a slot then a
//! photo, or drag a photo from the pool onto a slot; a photo already used elsewhere swaps places.
use egui::{RichText, Ui};
use wedding_core::orders::store::OrderMode;
use wedding_core::photos::slot_assignment::ImageSlot;

use super::photo_slot::slot_ui;
use super::review::ReviewState;
use super::{Env, thumbnails};
use crate::effects::{self, Elevation};
use crate::theme::{self, Tone, Weight, font_medium};
use crate::anim;

pub(super) const SLOT_WIDTH: f32 = 112.0;
const POOL_SIZE: f32 = 96.0;

/// Drag-and-drop payload: a photo id from the pool.
#[derive(Clone)]
pub(super) struct DraggedPhoto(pub(super) String);

pub(super) enum Action {
    Select(String),
    Clear(String),
    Place(String, Option<String>),
}

/// Slots grouped in first-seen order by "Phần N" (no-label mode), "Slide N" or non-conforming.
fn groups(state: &ReviewState) -> Vec<(String, Vec<ImageSlot>)> {
    let mut groups: Vec<(String, Vec<ImageSlot>)> = Vec::new();
    for slot in &state.review.image_slots {
        let key = if slot.conforming {
            format!(
                "{} {}",
                if state.review.mode == OrderMode::Edit {
                    "Phần"
                } else {
                    "Slide"
                },
                slot.slide
            )
        } else {
            "Ô ảnh không theo quy ước".to_string()
        };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, slots)) => slots.push(slot.clone()),
            None => groups.push((key, vec![slot.clone()])),
        }
    }
    groups
}

pub fn ui(ui: &mut Ui, state: &mut ReviewState, env: &mut Env<'_>) {
    if std::mem::take(&mut state.reveal_photos) {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    let slots = &state.review.image_slots;
    let filled = slots
        .iter()
        .filter(|s| state.assignments.contains_key(&s.name))
        .count();
    let count = if slots.is_empty() {
        "Không có ô ảnh".to_string()
    } else {
        format!("{filled}/{} ô có ảnh", slots.len())
    };
    theme::card_head(ui, None, "Ảnh theo từng phần", |ui| {
        theme::chip(ui, &count, Tone::Muted);
    });
    theme::hint(
        ui,
        "Bấm một ô ảnh để chọn, rồi bấm ảnh trong kho (hoặc kéo ảnh thả vào ô). Ảnh đang ở ô khác sẽ đổi chỗ.",
    );
    let mut actions = Vec::new();
    if slots.is_empty() {
        theme::empty_state(ui, "Template này không có ô ảnh nào để thay.");
    }
    for (title, slots) in groups(state) {
        let mut themes: Vec<String> = Vec::new();
        for slot in &slots {
            if let Some(theme) = state
                .assignments
                .get(&slot.name)
                .and_then(|p| state.photo(p))
                .map(|p| p.photo.theme.clone())
            {
                if !theme.is_empty() && !themes.contains(&theme) {
                    themes.push(theme);
                }
            }
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&title).medium().color(theme::TEXT));
            if !themes.is_empty() {
                ui.label(
                    RichText::new(themes.join(", "))
                        .size(12.0)
                        .color(theme::MUTED),
                );
            }
        });
        let indexed: Vec<(usize, &ImageSlot)> = slots.iter().enumerate().collect();
        rows(ui, &indexed, SLOT_WIDTH, |ui, (i, slot)| {
            slot_ui(ui, state, env, slot, *i, &mut actions)
        });
    }
    ui.add_space(10.0);
    pool_ui(ui, state, env, &mut actions);
    for action in actions {
        match action {
            Action::Select(slot) => {
                state.selected_slot = if state.selected_slot.as_ref() == Some(&slot) {
                    None
                } else {
                    Some(slot)
                }
            }
            Action::Clear(slot) => {
                state.assignments.remove(&slot);
            }
            Action::Place(photo, target) => {
                if let Err(message) = state.place_photo(&photo, target.as_deref()) {
                    env.toast.show(message);
                }
            }
        }
    }
}

fn pool_ui(ui: &mut Ui, state: &mut ReviewState, env: &mut Env<'_>, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Kho ảnh").size(15.0).medium().color(theme::TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let selected = usize::from(state.unused_only);
            if let Some(clicked) = theme::segmented(ui, "pool-filter", &["Tất cả", "Chưa dùng"], selected) {
                state.unused_only = clicked == 1;
            }
        });
    });
    let target = state.selected_slot.clone();
    let ranked = target.as_ref().is_some_and(|t| {
        state
            .review
            .tone
            .as_ref()
            .is_some_and(|tone| tone.fit.contains_key(t))
    });
    let hint = match (&target, ranked, &state.review.tone) {
        (Some(t), true, Some(tone)) => format!(
            "Xếp theo độ hợp tone với ô đã chọn (mẫu: {}). Chấm xanh: hợp tone, chấm đỏ: lệch tone.",
            tone.slots.get(t).cloned().unwrap_or_default()
        ),
        (_, _, Some(_)) => "Bấm một ô ảnh để xem ảnh nào hợp tone nhất với ô đó.".to_string(),
        _ => String::new(),
    };
    if !hint.is_empty() {
        theme::hint(ui, &hint);
    }
    let mut photos: Vec<_> = state
        .review
        .photos
        .iter()
        .filter(|p| !state.unused_only || state.slot_of_photo(&p.photo.id).is_none())
        .collect();
    if let (Some(t), true) = (&target, ranked) {
        let distance = |id: &str| state.tone_fit(t, id).map_or(f64::MAX, |(d, _)| d);
        photos.sort_by(|a, b| distance(&a.photo.id).total_cmp(&distance(&b.photo.id)));
    }
    if photos.is_empty() {
        theme::empty_state(ui, "Mọi ảnh đều đang được dùng.");
        return;
    }
    rows(ui, &photos, POOL_SIZE, |ui, p| {
        let id = &p.photo.id;
        let used = state.slot_of_photo(id).is_some();
        let fit = if ranked {
            target.as_ref().and_then(|t| state.tone_fit(t, id))
        } else {
            None
        };
        let tone_text = state
            .review
            .tone
            .as_ref()
            .and_then(|t| t.photos.get(id))
            .map(|t| format!(" · {t}"))
            .unwrap_or_default();
        let title = format!(
            "{} · {} · {}/10{tone_text}",
            p.photo.original_name, p.photo.theme, p.photo.quality
        );
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(POOL_SIZE, POOL_SIZE),
            egui::Sense::click_and_drag(),
        );
        response.dnd_set_drag_payload(DraggedPhoto(id.clone()));
        let radius = egui::CornerRadius::same(theme::R_THUMB);
        let hover = anim::tween_bool(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered() || response.dragged(),
            anim::FAST,
        );
        let rect = rect.translate(egui::vec2(0.0, -2.0 * hover));
        if hover > 0.0 {
            ui.painter()
                .add(effects::shadow(rect, theme::R_THUMB, Elevation::Raised, hover));
        }
        thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, theme::R_THUMB);
        if used {
            ui.painter()
                .rect_filled(rect, radius, theme::VEIL);
            let text = ui.painter().layout_no_wrap(
                "Đang dùng".to_string(),
                font_medium(10.0),
                egui::Color32::WHITE,
            );
            let badge = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(6.0, 6.0),
                text.size() + egui::vec2(14.0, 6.0),
            );
            ui.painter()
                .rect_filled(badge, egui::CornerRadius::same(255), theme::TEXT.gamma_multiply(0.82));
            ui.painter()
                .galley(badge.center() - text.size() / 2.0, text, egui::Color32::WHITE);
        }
        if let Some((_, bad)) = fit {
            let c = rect.right_top() + egui::vec2(-12.0, 12.0);
            ui.painter().circle(
                c,
                6.0,
                if bad { theme::DANGER_BRIGHT } else { theme::OK_BRIGHT },
                egui::Stroke::new(2.0, egui::Color32::WHITE),
            );
        }
        if hover > 0.0 {
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(2.0, theme::ACCENT.gamma_multiply(hover)),
                egui::StrokeKind::Inside,
            );
        }
        if response.dragged() {
            drag_preview(ui, p, env);
        }
        if response.on_hover_text(title).clicked() {
            actions.push(Action::Place(id.clone(), target.clone()));
        }
        let meta = format!("{} · {}/10", p.photo.theme, p.photo.quality);
        ui.add(egui::Label::new(RichText::new(meta).size(11.0).color(theme::MUTED)).truncate());
    });
}

/// Lays out fixed-width cells in rows. `horizontal_wrapped` does not wrap child `Ui`s (a cell with
/// several lines), so rows are split by the available width instead.
fn rows<T>(ui: &mut Ui, items: &[T], cell_width: f32, mut cell: impl FnMut(&mut Ui, &T)) {
    let spacing = ui.spacing().item_spacing.x;
    let per_row =
        (((ui.available_width() + spacing) / (cell_width + spacing)).floor() as usize).max(1);
    for chunk in items.chunks(per_row) {
        ui.horizontal_top(|ui| {
            for item in chunk {
                ui.vertical(|ui| {
                    ui.set_width(cell_width);
                    cell(ui, item);
                });
            }
        });
    }
}

/// Paints the dragged photo under the pointer on a top layer.
fn drag_preview(ui: &mut Ui, p: &wedding_core::orders::workflow::ReviewPhoto, env: &mut Env<'_>) {
    let Some(pos) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let Some(texture) = env.thumbs.get(ui.ctx(), env.rt, &p.thumb_path) else {
        return;
    };
    // The ghost grows as it is picked up and floats above everything with a deep shadow.
    let lifted = anim::appear(ui.ctx(), egui::Id::new("dragged-photo-lift"), 0.0, anim::FAST);
    let size = anim::lerp(60.0, 84.0, lifted);
    let rect = egui::Rect::from_center_size(pos + egui::vec2(0.0, -6.0 * lifted), egui::Vec2::splat(size));
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dragged-photo"));
    let painter = ui.ctx().layer_painter(layer);
    let radius = egui::CornerRadius::same(theme::R_THUMB);
    painter.add(effects::shadow(rect, theme::R_THUMB, Elevation::Floating, lifted));
    painter.add(
        egui::epaint::RectShape::filled(rect, radius, egui::Color32::WHITE.gamma_multiply(0.94))
            .with_texture(texture.id(), thumbnails::cover_uv(rect, &texture)),
    );
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(2.0, egui::Color32::WHITE),
        egui::StrokeKind::Inside,
    );
}
