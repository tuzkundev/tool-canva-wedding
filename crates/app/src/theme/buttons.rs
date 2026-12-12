//! Buttons painted by hand so they can ease on hover (lift, glow, colour), give press feedback and
//! carry the animated brand gradient. They behave like `egui::Button`: click, keyboard focus with
//! Space/Enter, a focus ring and accessibility info.
use egui::{
    Color32, CornerRadius, FontId, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
    vec2,
};

use super::{
    ACCENT, ACCENT_HOVER, ACCENT_INK, ACCENT_SOFT, FAINT, LINE, LINE_STRONG, R_CONTROL, SKELETON,
    SURFACE, SURFACE_2, TEXT, font_medium,
};
use crate::{anim, effects};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The one main action of a screen: animated gradient with a sheen.
    Gradient,
    Solid,
    Ghost,
}

struct Spec {
    kind: Kind,
    height: f32,
    pad: f32,
    font: FontId,
    radius: u8,
}

fn button(ui: &mut Ui, text: &str, enabled: bool, spec: Spec) -> Response {
    let enabled = enabled && ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), spec.font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + spec.pad * 2.0, spec.height);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    if !ui.is_rect_visible(rect.expand(28.0)) {
        return response;
    }
    let ctx = ui.ctx();
    let hover = anim::tween_bool(ctx, response.id.with("hover"), enabled && response.hovered(), anim::FAST);
    let press = anim::tween_bool(
        ctx,
        response.id.with("press"),
        enabled && response.is_pointer_button_down_on(),
        0.09,
    );
    // Lift on hover, sink and shrink a little while pressed.
    let rect = rect
        .translate(vec2(0.0, -1.5 * hover + 1.5 * press))
        .shrink(0.8 * press);
    let painter = ui.painter();
    let radius = CornerRadius::same(spec.radius);
    let text_color = if !enabled {
        painter.rect(
            rect,
            radius,
            if spec.kind == Kind::Ghost { SURFACE_2 } else { SKELETON },
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        FAINT
    } else {
        match spec.kind {
            Kind::Gradient => {
                let time = anim::now(ctx);
                effects::glow(painter, rect, spec.radius, ACCENT, 0.6 + 0.5 * hover - 0.4 * press);
                let width = rect.width().max(1.0);
                let drift = (time * 0.07) as f32;
                // A light band crosses the button every few seconds.
                let sweep = (time / 5.0).fract() as f32 * 4.0 - 1.0;
                effects::gradient_rect(painter, rect, f32::from(spec.radius), |p| {
                    let x = (p.x - rect.left()) / width;
                    let y = (p.y - rect.top()) / width;
                    let base = effects::button_gradient(x * 0.9 + y * 0.6 + drift);
                    let band = (1.0 - ((x + y * 0.5 - sweep) / 0.2).abs()).max(0.0);
                    effects::mix(base, Color32::WHITE, band * band * 0.26 + 0.08 * hover)
                });
                anim::ambient(ctx);
                Color32::WHITE
            }
            Kind::Solid => {
                effects::glow(painter, rect, spec.radius, ACCENT, 0.9 * hover);
                painter.rect_filled(rect, radius, effects::mix(ACCENT, ACCENT_HOVER, hover.max(press)));
                Color32::WHITE
            }
            Kind::Ghost => {
                painter.rect(
                    rect,
                    radius,
                    effects::mix(SURFACE, ACCENT_SOFT, hover),
                    Stroke::new(1.0, effects::mix(LINE_STRONG, ACCENT, hover)),
                    StrokeKind::Inside,
                );
                effects::mix(TEXT, ACCENT_INK, hover)
            }
        }
    };
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.5),
            CornerRadius::same(spec.radius.saturating_add(2)),
            Stroke::new(2.0, ACCENT.gamma_multiply(0.5)),
            StrokeKind::Middle,
        );
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// The main action of a screen or bar.
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(
        ui,
        text,
        enabled,
        Spec {
            kind: Kind::Gradient,
            height: 40.0,
            pad: 20.0,
            font: font_medium(14.5),
            radius: 12,
        },
    )
}

pub fn small_primary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(
        ui,
        text,
        enabled,
        Spec {
            kind: Kind::Solid,
            height: 32.0,
            pad: 14.0,
            font: font_medium(13.0),
            radius: R_CONTROL,
        },
    )
}

pub fn ghost_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(
        ui,
        text,
        enabled,
        Spec {
            kind: Kind::Ghost,
            height: 40.0,
            pad: 18.0,
            font: font_medium(14.5),
            radius: 12,
        },
    )
}

pub fn small_ghost(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(
        ui,
        text,
        enabled,
        Spec {
            kind: Kind::Ghost,
            height: 32.0,
            pad: 14.0,
            font: font_medium(13.0),
            radius: R_CONTROL,
        },
    )
}

/// Short text action in the accent colour; the underline grows on hover.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_medium(13.0), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(0.0, 4.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, text));
    let hover = anim::tween_bool(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered() || response.has_focus(),
        anim::FAST,
    );
    let color = effects::mix(ACCENT_INK, ACCENT, hover);
    let pos = rect.left_top() + vec2(0.0, 1.0);
    let under = rect.bottom() - 1.5;
    ui.painter().galley(pos, galley, color);
    if hover > 0.0 {
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), under),
                egui::pos2(rect.left() + rect.width() * hover, under),
            ],
            Stroke::new(1.5, color),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
