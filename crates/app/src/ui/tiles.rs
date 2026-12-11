//! Small step-1 widgets: the "Thêm ảnh" tile, photo tiles with a remove button and the invitation choice.
use egui::{RichText, Ui};

use super::{Env, thumbnails};
use crate::theme;

const TILE: f32 = 112.0;

pub fn add_tile(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(TILE, TILE), egui::Sense::click());
    let stroke = if response.hovered() {
        theme::ACCENT
    } else {
        theme::LINE_STRONG
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(10),
        theme::SURFACE_2,
        egui::Stroke::new(1.5, stroke),
        egui::StrokeKind::Inside,
    );
    let painter = ui.painter();
    painter.text(
        rect.center() - egui::vec2(0.0, 22.0),
        egui::Align2::CENTER_CENTER,
        "＋",
        egui::FontId::proportional(22.0),
        theme::ACCENT,
    );
    painter.text(
        rect.center() + egui::vec2(0.0, 6.0),
        egui::Align2::CENTER_CENTER,
        "Thêm ảnh",
        egui::FontId::proportional(14.0),
        theme::TEXT,
    );
    painter.text(
        rect.center() + egui::vec2(0.0, 26.0),
        egui::Align2::CENTER_CENTER,
        "hoặc kéo thả vào đây",
        egui::FontId::proportional(11.0),
        theme::MUTED,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A photo tile with its name and a remove button; returns true when × was clicked.
pub fn photo_tile(ui: &mut Ui, env: &mut Env<'_>, path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(TILE, TILE), egui::Sense::hover());
    thumbnails::paint_photo(ui, rect, path, env.thumbs, env.rt, 10);
    if !thumbnails::is_heic(path) {
        let band =
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 20.0), rect.max);
        ui.painter().rect_filled(
            band,
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 10,
            },
            egui::Color32::from_black_alpha(110),
        );
        let galley = ui.painter().layout(
            name.clone(),
            egui::FontId::proportional(11.0),
            egui::Color32::WHITE,
            f32::INFINITY,
        );
        let clipped = ui.painter().with_clip_rect(band.shrink(4.0));
        clipped.galley(
            band.left_center() + egui::vec2(5.0, -galley.size().y / 2.0),
            galley,
            egui::Color32::WHITE,
        );
    }
    response.on_hover_text(&name);
    remove_button(ui, rect, &format!("Bỏ ảnh {name}"))
}

/// Round × in the top-right corner of `rect`; returns true when clicked.
pub fn remove_button(ui: &mut Ui, rect: egui::Rect, tooltip: &str) -> bool {
    let button = egui::Rect::from_center_size(
        rect.right_top() + egui::vec2(-14.0, 14.0),
        egui::vec2(22.0, 22.0),
    );
    let response = ui
        .interact(
            button,
            ui.id().with(("remove", tooltip)),
            egui::Sense::click(),
        )
        .on_hover_text(tooltip);
    let fill = if response.hovered() {
        theme::DANGER
    } else {
        egui::Color32::from_black_alpha(150)
    };
    ui.painter().circle_filled(button.center(), 11.0, fill);
    ui.painter().text(
        button.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(15.0),
        egui::Color32::WHITE,
    );
    response.clicked()
}

/// One selectable tile of "Thiệp cần tạo". `tick` draws a checkbox (several can be on), otherwise a
/// radio. Returns true when the tile was clicked.
pub fn choice(ui: &mut Ui, selected: bool, tick: bool, title: &str, sub: &str) -> bool {
    let mut mark_clicked = false;
    let response = egui::Frame::new()
        .fill(if selected {
            theme::ACCENT_SOFT
        } else {
            theme::SURFACE
        })
        .stroke(egui::Stroke::new(
            if selected { 1.5 } else { 1.0 },
            if selected {
                theme::ACCENT
            } else {
                theme::LINE_STRONG
            },
        ))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(215.0);
            ui.horizontal(|ui| {
                mark_clicked = if tick {
                    let mut on = selected;
                    ui.checkbox(&mut on, "").clicked()
                } else {
                    ui.radio(selected, "").clicked()
                };
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).strong());
                    ui.label(RichText::new(sub).size(12.0).color(theme::MUTED));
                });
            });
        })
        .response;
    mark_clicked
        || ui
            .interact(
                response.rect,
                ui.id().with(("copy-choice", title)),
                egui::Sense::click(),
            )
            .clicked()
}
