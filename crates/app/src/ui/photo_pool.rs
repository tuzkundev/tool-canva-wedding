//! "Ảnh theo từng phần": photo slots grouped by slide/phần, and the photo pool. Click a slot then a
//! photo, or drag a photo from the pool onto a slot; a photo already used elsewhere swaps places.
use egui::{RichText, Ui};
use wedding_core::orders::store::OrderMode;
use wedding_core::photos::Orientation;
use wedding_core::photos::slot_assignment::ImageSlot;

use super::tiles::remove_button;
use super::review::ReviewState;
use super::{Env, thumbnails};
use crate::theme::{self, Tone};

const SLOT_WIDTH: f32 = 112.0;
const POOL_SIZE: f32 = 96.0;

/// Drag-and-drop payload: a photo id from the pool.
#[derive(Clone)]
struct DraggedPhoto(String);

enum Action {
    Select(String),
    Clear(String),
    Place(String, Option<String>),
}

fn slot_title(slot: &ImageSlot, index: usize) -> String {
    let shape = match slot.orientation {
        Some(Orientation::Portrait) => " · dọc",
        Some(Orientation::Landscape) => " · ngang",
        _ => "",
    };
    format!("Ảnh {}{shape}", index + 1)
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
        theme::hint(ui, "Template này không có ô ảnh nào để thay.");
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
            ui.label(RichText::new(&title).strong());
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

fn slot_ui(
    ui: &mut Ui,
    state: &ReviewState,
    env: &mut Env<'_>,
    slot: &ImageSlot,
    index: usize,
    actions: &mut Vec<Action>,
) {
    let photo = state
        .assignments
        .get(&slot.name)
        .and_then(|p| state.photo(p));
    let fit = photo.and_then(|p| state.tone_fit(&slot.name, &p.photo.id));
    let bad_tone = fit.is_some_and(|(_, bad)| bad);
    let sample_tone = state
        .review
        .tone
        .as_ref()
        .and_then(|t| t.slots.get(&slot.name))
        .cloned();
    let selected = state.selected_slot.as_deref() == Some(slot.name.as_str());
    let frame_h = if slot.orientation == Some(Orientation::Landscape) {
        SLOT_WIDTH * 3.0 / 4.0
    } else {
        SLOT_WIDTH * 4.0 / 3.0
    };
    ui.vertical(|ui| {
        ui.set_width(SLOT_WIDTH);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(SLOT_WIDTH, frame_h), egui::Sense::click());
        let drop_hover = response.dnd_hover_payload::<DraggedPhoto>().is_some();
        match photo {
            Some(p) => thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, 10),
            None => {
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::same(10),
                    egui::Color32::from_rgb(0xec, 0xe6, 0xdf),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Trống",
                    egui::FontId::proportional(12.0),
                    theme::MUTED,
                );
            }
        }
        let border = if selected || drop_hover {
            Some(theme::ACCENT)
        } else if bad_tone {
            Some(theme::DANGER)
        } else {
            None
        };
        if let Some(color) = border {
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(10),
                egui::Stroke::new(2.5, color),
                egui::StrokeKind::Inside,
            );
        }
        let tooltip = match (photo, bad_tone, &sample_tone) {
            (Some(p), true, _) => tone_reason(state, &slot.name, &p.photo.id),
            (_, _, Some(t)) => format!("Mẫu: {t}"),
            _ => slot.name.clone(),
        };
        if let Some(payload) = response.dnd_release_payload::<DraggedPhoto>() {
            actions.push(Action::Place(payload.0.clone(), Some(slot.name.clone())));
        } else if response.on_hover_text(tooltip).clicked() {
            actions.push(Action::Select(slot.name.clone()));
        }
        if photo.is_some() && remove_button(ui, rect, &format!("Bỏ ảnh khỏi ô {}", slot.name))
        {
            actions.push(Action::Clear(slot.name.clone()));
        }
        if bad_tone {
            theme::chip(ui, "Lệch tone", Tone::Bad);
        }
        ui.label(
            RichText::new(slot_title(slot, index))
                .size(11.0)
                .color(theme::MUTED),
        );
        if let Some(t) = sample_tone {
            ui.label(
                RichText::new(format!("mẫu: {t}"))
                    .size(10.0)
                    .color(theme::MUTED),
            );
        }
    });
}

fn tone_reason(state: &ReviewState, slot: &str, photo: &str) -> String {
    let tone = state.review.tone.as_ref();
    let s = tone
        .and_then(|t| t.slots.get(slot))
        .cloned()
        .unwrap_or_default();
    let p = tone
        .and_then(|t| t.photos.get(photo))
        .cloned()
        .unwrap_or_default();
    format!("Mẫu: {s} · ảnh này: {p}")
}

fn pool_ui(ui: &mut Ui, state: &mut ReviewState, env: &mut Env<'_>, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Kho ảnh").strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .selectable_label(state.unused_only, "Chưa dùng")
                .clicked()
            {
                state.unused_only = true;
            }
            if ui.selectable_label(!state.unused_only, "Tất cả").clicked() {
                state.unused_only = false;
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
        theme::hint(ui, "Mọi ảnh đều đang được dùng.");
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
        thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, 8);
        if used {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(8),
                egui::Color32::from_white_alpha(90),
            );
            let badge = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(5.0, 5.0),
                egui::vec2(62.0, 16.0),
            );
            ui.painter().rect_filled(
                badge,
                egui::CornerRadius::same(8),
                theme::TEXT.gamma_multiply(0.8),
            );
            ui.painter().text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "Đang dùng",
                egui::FontId::proportional(10.0),
                egui::Color32::WHITE,
            );
        }
        if let Some((_, bad)) = fit {
            let c = rect.right_top() + egui::vec2(-11.0, 11.0);
            ui.painter().circle(
                c,
                6.0,
                if bad { theme::DANGER } else { theme::OK },
                egui::Stroke::new(2.0, egui::Color32::WHITE),
            );
        }
        if response.hovered() || response.dragged() {
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(8),
                egui::Stroke::new(2.0, theme::ACCENT),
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
    let rect = egui::Rect::from_center_size(pos, egui::vec2(72.0, 72.0));
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dragged-photo"));
    let painter = ui.ctx().layer_painter(layer);
    painter.image(
        texture.id(),
        rect,
        thumbnails::cover_uv(rect, &texture),
        egui::Color32::WHITE,
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(2.0, theme::ACCENT),
        egui::StrokeKind::Inside,
    );
}
