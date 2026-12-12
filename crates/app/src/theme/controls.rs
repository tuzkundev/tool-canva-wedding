//! Small animated controls: check box and radio marks, the segmented switch with a sliding
//! indicator, the gradient arc spinner and the progress bar.
use egui::{
    Color32, CornerRadius, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType, pos2, vec2,
};

use super::{
    ACCENT, ACCENT_INK, LINE, LINE_STRONG, MUTED, SKELETON, SURFACE, TEXT, font_medium,
    font_regular,
};
use crate::effects::{self, Elevation};
use crate::anim;

pub const MARK_SIZE: f32 = 18.0;

/// Paints a check box (`tick`) or radio mark centred in `rect`; the selection animates: the fill
/// floods in, the mark pops and the check draws itself.
pub fn mark(ui: &Ui, id: Id, rect: Rect, on: bool, tick: bool, hovered: bool) {
    let ctx = ui.ctx();
    let t = anim::tween_bool(ctx, id.with("on"), on, anim::BASE);
    let hover = anim::tween_bool(ctx, id.with("hover"), hovered, anim::FAST);
    let pop = 1.0 + 0.14 * (t * std::f32::consts::PI).sin();
    let size = MARK_SIZE * pop;
    let fill = effects::mix(SURFACE, ACCENT, t);
    let stroke = Stroke::new(
        1.5,
        effects::mix(effects::mix(LINE_STRONG, ACCENT, hover), ACCENT, t),
    );
    let painter = ui.painter();
    let center = rect.center();
    if tick {
        let square = Rect::from_center_size(center, Vec2::splat(size));
        painter.rect(square, CornerRadius::same(6), fill, stroke, StrokeKind::Inside);
        effects::check(painter, center, size * 0.82, t, Stroke::new(2.0, Color32::WHITE));
    } else {
        painter.circle(center, size / 2.0, fill, stroke);
        painter.circle_filled(center, 3.4 * anim::ease_out_back(t), Color32::WHITE);
    }
}

/// Check box with a label; toggles `on` when clicked (or with Space/Enter when focused).
pub fn checkbox(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_regular(14.0), TEXT);
    let gap = if text.is_empty() { 0.0 } else { 8.0 };
    let size = vec2(
        MARK_SIZE + 4.0 + gap + galley.size().x,
        galley.size().y.max(MARK_SIZE + 4.0),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let checked = *on;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, checked, text));
    let box_rect = Rect::from_center_size(
        pos2(rect.left() + MARK_SIZE / 2.0 + 2.0, rect.center().y),
        Vec2::splat(MARK_SIZE),
    );
    mark(ui, response.id, box_rect, checked, true, response.hovered());
    if response.has_focus() {
        ui.painter().rect_stroke(
            box_rect.expand(3.0),
            CornerRadius::same(8),
            Stroke::new(2.0, ACCENT.gamma_multiply(0.5)),
            StrokeKind::Middle,
        );
    }
    ui.painter().galley(
        pos2(box_rect.right() + 2.0 + gap, rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A switch between a few views: the white indicator slides and stretches to the selected item.
/// Returns the item that was clicked.
pub fn segmented(ui: &mut Ui, salt: impl std::hash::Hash, labels: &[&str], selected: usize) -> Option<usize> {
    const PAD: f32 = 3.0;
    const HEIGHT: f32 = 30.0;
    let id = ui.id().with(("segmented", salt));
    let galleys: Vec<_> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font_medium(13.0), Color32::PLACEHOLDER)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 26.0).collect();
    let total = vec2(widths.iter().sum::<f32>() + PAD * 2.0, HEIGHT + PAD * 2.0);
    let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
    let painter = ui.painter().clone();
    let radius = ((HEIGHT + PAD * 2.0) / 2.0) as u8;
    painter.rect(
        rect,
        CornerRadius::same(radius),
        SKELETON.gamma_multiply(0.75),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    let mut items = Vec::with_capacity(labels.len());
    let mut x = rect.left() + PAD;
    for width in &widths {
        items.push(Rect::from_min_size(pos2(x, rect.top() + PAD), vec2(*width, HEIGHT)));
        x += width;
    }
    if let Some(target) = items.get(selected) {
        let (left, right) = anim::glide(ui.ctx(), id.with("indicator"), target.left(), target.right());
        let indicator = Rect::from_min_max(pos2(left, target.top()), pos2(right, target.bottom()));
        let r = (HEIGHT / 2.0) as u8;
        painter.add(effects::shadow(indicator, r, Elevation::Card, 1.4));
        painter.rect_filled(indicator, CornerRadius::same(r), SURFACE);
    }
    let mut clicked = None;
    for (i, ((item, galley), label)) in items.iter().zip(galleys).zip(labels).enumerate() {
        let response = ui
            .interact(*item, id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, i == selected, *label)
        });
        let active = anim::tween_bool(ui.ctx(), id.with(("active", i)), i == selected, anim::BASE);
        let hover = anim::tween_bool(ui.ctx(), id.with(("hover", i)), response.hovered(), anim::FAST);
        let color = effects::mix(effects::mix(MUTED, TEXT, hover), ACCENT_INK, active);
        painter.galley(item.center() - galley.size() / 2.0, galley, color);
        if response.has_focus() {
            painter.rect_stroke(
                *item,
                CornerRadius::same((HEIGHT / 2.0) as u8),
                Stroke::new(2.0, ACCENT.gamma_multiply(0.5)),
                StrokeKind::Inside,
            );
        }
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Gradient arc spinner.
pub fn spinner(ui: &mut Ui, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let width = (size * 0.16).clamp(2.0, 4.0);
        effects::spinner(
            ui.painter(),
            rect.center(),
            size / 2.0 - width / 2.0,
            width,
            anim::now(ui.ctx()),
        );
        anim::smooth(ui.ctx());
    }
    response
}

/// Brand-gradient progress bar across the available width; `fraction` eases to its new value and a
/// light sweeps along the filled part while `running`.
pub fn progress_bar(ui: &mut Ui, salt: impl std::hash::Hash, fraction: f32, running: bool) -> Response {
    const HEIGHT: f32 = 6.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let id = ui.id().with(("progress", salt));
    let shown = anim::tween(ui.ctx(), id, fraction.clamp(0.0, 1.0), anim::SLOW);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), SKELETON);
    let filled = Rect::from_min_max(
        rect.min,
        pos2(rect.left() + (rect.width() * shown).max(HEIGHT), rect.bottom()),
    );
    let time = anim::now(ui.ctx());
    let sweep = (time * 0.8).fract() as f32 * 1.6 - 0.3;
    let width = rect.width().max(1.0);
    effects::gradient_rect(painter, filled, HEIGHT / 2.0, |p| {
        let x = (p.x - rect.left()) / width;
        let base = effects::brand(x * 1.2 + (time * 0.15) as f32);
        let band = if running {
            (1.0 - ((x / shown.max(0.05) - sweep) / 0.22).abs()).max(0.0)
        } else {
            0.0
        };
        effects::mix(base, Color32::WHITE, band * band * 0.6)
    });
    if running {
        anim::smooth(ui.ctx());
    }
    response
}
