//! Left stepper ① Thông tin đơn → ② Xem lại → ③ Hoàn tất. A step change animates: the connector
//! fills, the active card slides to the new step and a finished step's number morphs into a check.
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::effects::{self, Elevation};
use crate::order_tab::Step;
use crate::theme::{self, font_bold, font_medium, font_regular};
use crate::anim;

const ITEMS: [(&str, &str); 3] = [
    ("Thông tin đơn", "Template, nội dung, ảnh"),
    ("Xem lại", "Sửa chữ, đổi ảnh"),
    ("Hoàn tất", "Link thiệp trong Canva"),
];
const ROW: f32 = 62.0;
const GAP: f32 = 10.0;
const NODE: f32 = 15.0;

/// How far step `n` (1-based) is the current one (0..1) and how far it is done (0..1), for an
/// animated position `at` that eases from the old step number to the new one.
pub fn step_amounts(at: f32, n: u8) -> (f32, f32) {
    let delta = at - f32::from(n);
    ((1.0 - delta.abs()).clamp(0.0, 1.0), delta.clamp(0.0, 1.0))
}

pub fn ui(ui: &mut Ui, step: Step) {
    ui.add_space(22.0);
    let width = ui.available_width();
    let height = ROW * ITEMS.len() as f32 + GAP * (ITEMS.len() - 1) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(area) {
        return;
    }
    let ctx = ui.ctx();
    let at = anim::tween_with(
        ctx,
        ui.id().with("stepper-at"),
        f32::from(step.number()),
        anim::SLOW,
        anim::ease_in_out_cubic,
    );
    let painter = ui.painter();
    let row = |i: usize| {
        Rect::from_min_size(
            pos2(area.left(), area.top() + (ROW + GAP) * i as f32),
            vec2(width, ROW),
        )
    };
    let node = |i: usize| pos2(area.left() + 14.0 + NODE, row(i).center().y);

    // The white card under the current step slides between rows.
    let card = Rect::from_min_size(
        pos2(area.left(), area.top() + (ROW + GAP) * (at - 1.0)),
        vec2(width, ROW),
    );
    painter.add(effects::shadow(card, theme::R_PANEL, Elevation::Card, 1.2));
    painter.rect(
        card,
        CornerRadius::same(theme::R_PANEL),
        theme::SURFACE,
        Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );

    for i in 0..ITEMS.len() - 1 {
        let (from, to) = (node(i) + vec2(0.0, NODE + 4.0), node(i + 1) - vec2(0.0, NODE + 4.0));
        let filled = (at - (i as f32 + 1.0)).clamp(0.0, 1.0);
        painter.line_segment([from, to], Stroke::new(2.0, theme::LINE_STRONG));
        if filled > 0.0 {
            let end = from + (to - from) * filled;
            painter.line_segment([from, end], Stroke::new(2.0, theme::OK_BRIGHT));
        }
    }

    for (i, (title, sub)) in ITEMS.iter().enumerate() {
        let n = i as u8 + 1;
        let (current, done) = step_amounts(at, n);
        let center = node(i);
        let reached = current.max(done);
        let fill = effects::mix(
            effects::mix(theme::SURFACE, theme::ACCENT, current),
            theme::OK_BRIGHT,
            done,
        );
        if current > 0.0 {
            painter.circle_filled(center, NODE + 4.0 * current, theme::ACCENT.gamma_multiply(0.16 * current));
        }
        painter.circle(
            center,
            NODE,
            fill,
            Stroke::new(1.5, effects::mix(theme::LINE_STRONG, fill, reached)),
        );
        // The number fades out while the check draws itself.
        let ink = effects::mix(theme::MUTED, Color32::WHITE, reached);
        if done < 1.0 {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                n.to_string(),
                font_bold(13.5),
                ink.gamma_multiply(1.0 - done),
            );
        }
        effects::check(painter, center, NODE * 1.5, done, Stroke::new(2.2, Color32::WHITE));
        let text_x = center.x + NODE + 12.0;
        painter.text(
            pos2(text_x, center.y - 9.0),
            egui::Align2::LEFT_CENTER,
            *title,
            font_medium(14.5),
            effects::mix(theme::MUTED, theme::TEXT, reached),
        );
        painter.text(
            pos2(text_x, center.y + 10.0),
            egui::Align2::LEFT_CENTER,
            *sub,
            font_regular(12.0),
            theme::MUTED,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::step_amounts;

    #[test]
    fn a_step_is_current_then_done_as_the_position_passes_it() {
        assert_eq!(step_amounts(1.0, 1), (1.0, 0.0));
        assert_eq!(step_amounts(2.0, 1), (0.0, 1.0));
        assert_eq!(step_amounts(1.0, 3), (0.0, 0.0));
        let (current, done) = step_amounts(1.25, 1);
        assert!((current - 0.75).abs() < 1e-6 && (done - 0.25).abs() < 1e-6);
        assert_eq!(step_amounts(3.0, 1), (0.0, 1.0));
    }
}
