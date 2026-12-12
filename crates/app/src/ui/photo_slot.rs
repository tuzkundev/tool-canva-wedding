//! One photo slot of "Ảnh theo từng phần": the assigned photo (or an empty frame), its selection,
//! tone warning and the highlight while a photo from the pool is dragged over it.
use egui::{RichText, Ui};
use wedding_core::photos::Orientation;
use wedding_core::photos::slot_assignment::ImageSlot;

use super::photo_pool::{Action, DraggedPhoto, SLOT_WIDTH};
use super::review::ReviewState;
use super::tiles::remove_button;
use super::{Env, thumbnails};
use crate::effects::{self, Elevation};
use crate::theme::{self, Tone, font_regular};
use crate::anim;

fn slot_title(slot: &ImageSlot, index: usize) -> String {
    let shape = match slot.orientation {
        Some(Orientation::Portrait) => " · dọc",
        Some(Orientation::Landscape) => " · ngang",
        _ => "",
    };
    format!("Ảnh {}{shape}", index + 1)
}

pub(super) fn slot_ui(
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
        let dragging = egui::DragAndDrop::has_payload_of_type::<DraggedPhoto>(ui.ctx());
        let ctx = ui.ctx().clone();
        let id = response.id;
        let radius = egui::CornerRadius::same(theme::R_THUMB);
        let hover = anim::tween_bool(&ctx, id.with("hover"), response.hovered(), anim::FAST);
        let pick = anim::tween_bool(&ctx, id.with("selected"), selected, anim::BASE);
        let target = anim::tween_bool(&ctx, id.with("target"), drop_hover, anim::FAST);
        let lift = hover.max(pick).max(target);
        if lift > 0.0 {
            ui.painter()
                .add(effects::shadow(rect, theme::R_THUMB, Elevation::Raised, lift));
        }
        match photo {
            Some(p) => thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, theme::R_THUMB),
            None => {
                ui.painter().rect_filled(rect, radius, theme::SURFACE_2);
                effects::dashed_outline(
                    ui.painter(),
                    rect,
                    f32::from(theme::R_THUMB),
                    egui::Stroke::new(1.2, theme::LINE_STRONG),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Trống",
                    font_regular(12.0),
                    theme::MUTED,
                );
            }
        }
        let time = anim::now(&ctx);
        if bad_tone {
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(2.5, theme::DANGER_BRIGHT.gamma_multiply(1.0 - pick.max(target))),
                egui::StrokeKind::Inside,
            );
        }
        if pick > 0.0 {
            // The chosen slot: an accent frame with a soft halo that breathes.
            let halo = anim::breathe(time, 1.8);
            ui.painter().rect_stroke(
                rect.expand(2.0 + 2.0 * halo),
                egui::CornerRadius::same(theme::R_THUMB + 3),
                egui::Stroke::new(2.0, theme::ACCENT.gamma_multiply(0.3 * pick * (1.0 - halo))),
                egui::StrokeKind::Middle,
            );
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(2.5, theme::ACCENT.gamma_multiply(pick)),
                egui::StrokeKind::Inside,
            );
            anim::ambient(&ctx);
        }
        if dragging {
            // Every slot shows it accepts the dragged photo; the hovered one lights up.
            let pulse = 0.25 + 0.3 * anim::breathe(time, 1.2);
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(2.0, theme::ACCENT.gamma_multiply(pulse * (1.0 - target))),
                egui::StrokeKind::Inside,
            );
            anim::smooth(&ctx);
        }
        if target > 0.0 {
            ui.painter()
                .rect_filled(rect, radius, theme::ACCENT.gamma_multiply(0.14 * target));
            effects::flowing_border(ui.painter(), rect.shrink(1.5), f32::from(theme::R_THUMB), 3.0, time, target);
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
