//! Small step-1 widgets: the "Thêm ảnh" tile, photo tiles with a remove button and the invitation choice.
use egui::{Color32, CornerRadius, RichText, Shape, Stroke, StrokeKind, Ui, vec2};

use super::{Env, thumbnails};
use crate::effects::{self, Elevation};
use crate::theme::{self, Weight, font_medium, font_regular};
use crate::anim;

const TILE: f32 = 112.0;
const CHOICE_INNER: f32 = 215.0;
const CHOICE_MARGIN: i8 = 14;
/// Outer width of one invitation choice tile.
pub const CHOICE_WIDTH: f32 = CHOICE_INNER + 2.0 * CHOICE_MARGIN as f32;

pub fn add_tile(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(TILE, TILE), egui::Sense::click());
    let hover = anim::tween_bool(ui.ctx(), response.id.with("hover"), response.hovered(), anim::FAST);
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::R_THUMB);
    painter.rect_filled(rect, radius, effects::mix(theme::SURFACE_2, theme::ACCENT_SOFT, hover));
    effects::dashed_outline(
        painter,
        rect,
        f32::from(theme::R_THUMB),
        Stroke::new(1.5, effects::mix(theme::LINE_STRONG, theme::ACCENT, hover)),
    );
    // The plus sits in a soft disc that grows a little on hover.
    let icon = rect.center() - vec2(0.0, 22.0 + 2.0 * hover);
    painter.circle_filled(icon, 15.0 + 2.0 * hover, effects::mix(theme::ACCENT_SOFT, theme::ACCENT, hover));
    effects::plus(
        painter,
        icon,
        12.0,
        Stroke::new(2.0, effects::mix(theme::ACCENT, Color32::WHITE, hover)),
    );
    painter.text(
        rect.center() + vec2(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        "Thêm ảnh",
        font_medium(14.0),
        theme::TEXT,
    );
    painter.text(
        rect.center() + vec2(0.0, 31.0),
        egui::Align2::CENTER_CENTER,
        "hoặc kéo thả vào đây",
        font_regular(11.0),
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
    let (rect, response) = ui.allocate_exact_size(vec2(TILE, TILE), egui::Sense::hover());
    let id = egui::Id::new(("photo-tile", path));
    // Photos added later (or dropped in) pop in one by one.
    let shown = anim::appear(ui.ctx(), id, 0.0, anim::BASE);
    let hover = anim::tween_bool(ui.ctx(), id.with("hover"), response.hovered(), anim::FAST);
    let rect = rect.shrink(4.0 * (1.0 - shown)).translate(vec2(0.0, -2.0 * hover));
    if hover > 0.0 {
        ui.painter()
            .add(effects::shadow(rect, theme::R_THUMB, Elevation::Raised, hover));
    }
    thumbnails::paint_photo(ui, rect, path, env.thumbs, env.rt, theme::R_THUMB);
    if !thumbnails::is_heic(path) {
        let band = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 22.0), rect.max);
        ui.painter().rect_filled(
            band,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: theme::R_THUMB,
                se: theme::R_THUMB,
            },
            theme::SCRIM,
        );
        let galley = ui
            .painter()
            .layout_no_wrap(name.clone(), font_regular(11.0), Color32::WHITE);
        let clipped = ui.painter().with_clip_rect(band.shrink2(vec2(6.0, 0.0)));
        clipped.galley(
            band.left_center() + vec2(7.0, -galley.size().y / 2.0),
            galley,
            Color32::WHITE,
        );
    }
    response.on_hover_text(&name);
    remove_button(ui, rect, &format!("Bỏ ảnh {name}"))
}

/// Round × in the top-right corner of `rect`; returns true when clicked.
pub fn remove_button(ui: &mut Ui, rect: egui::Rect, tooltip: &str) -> bool {
    let button = egui::Rect::from_center_size(rect.right_top() + vec2(-15.0, 15.0), vec2(22.0, 22.0));
    let response = ui
        .interact(button, ui.id().with(("remove", tooltip)), egui::Sense::click())
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = anim::tween_bool(ui.ctx(), response.id.with("hover"), response.hovered(), anim::FAST);
    let fill = effects::mix(theme::SCRIM, theme::DANGER_BRIGHT, hover);
    ui.painter().circle_filled(button.center(), 11.0 + hover, fill);
    effects::cross(ui.painter(), button.center(), 7.0, Stroke::new(1.6, Color32::WHITE));
    response.clicked()
}

/// One selectable tile of "Thiệp cần tạo". `tick` draws a checkbox (several can be on), otherwise a
/// radio. Returns true when the tile was clicked.
pub fn choice(ui: &mut Ui, selected: bool, tick: bool, title: &str, sub: &str) -> bool {
    let id = ui.id().with(("copy-choice", title));
    let background = ui.painter().add(Shape::Noop);
    let mut mark_rect = egui::Rect::NOTHING;
    let inner = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(CHOICE_MARGIN, 12))
        .show(ui, |ui| {
            ui.set_width(CHOICE_INNER);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                mark_rect = ui
                    .allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover())
                    .0;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(RichText::new(title).size(14.5).medium().color(theme::TEXT));
                    ui.label(RichText::new(sub).size(12.0).color(theme::MUTED));
                });
            });
        });
    let rect = inner.response.rect;
    let response = ui
        .interact(rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        let kind = if tick {
            egui::WidgetType::Checkbox
        } else {
            egui::WidgetType::RadioButton
        };
        egui::WidgetInfo::selected(kind, true, selected, title)
    });
    let ctx = ui.ctx();
    let on = anim::tween_bool(ctx, id.with("selected"), selected, anim::BASE);
    let hover = anim::tween_bool(ctx, id.with("hover"), response.hovered(), anim::FAST);
    let radius = CornerRadius::same(theme::R_PANEL);
    let stroke = Stroke::new(
        1.0 + 0.6 * on,
        effects::mix(effects::mix(theme::LINE_STRONG, theme::ACCENT_LINE, hover), theme::ACCENT, on),
    );
    ui.painter().set(
        background,
        Shape::Vec(vec![
            effects::shadow(rect, theme::R_PANEL, Elevation::Raised, hover.max(on * 0.6)),
            Shape::rect_filled(rect, radius, effects::mix(theme::SURFACE, theme::ACCENT_SOFT, on)),
            Shape::rect_stroke(rect, radius, stroke, StrokeKind::Inside),
        ]),
    );
    theme::mark(ui, id, mark_rect, selected, tick, response.hovered());
    response.clicked()
}
