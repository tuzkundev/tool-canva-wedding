//! Live list of workflow steps: ✓ done (duration), ⟳ running (detail), ⏳ waiting for Gemini,
//! · pending, "bỏ qua" for skipped steps and ✗ with the message for a failed step.
use std::time::Duration;

use egui::{RichText, Ui};
use wedding_core::orders::progress::StepState;

use crate::runtime::StepRow;
use crate::theme::{self, Weight, font_medium};
use crate::{anim, effects};

/// Short tab status for a running step: "⟳ Chuẩn bị ảnh [18/40]".
pub fn running_label(row: &StepRow) -> String {
    let detail = row
        .detail
        .as_deref()
        .map(|d| format!(" [{d}]"))
        .unwrap_or_default();
    match row.state {
        StepState::Waiting { seconds } => format!(
            "⏳ {}{}",
            row.label,
            wait_text(seconds)
                .map(|w| format!(" · {w}"))
                .unwrap_or_default()
        ),
        _ => format!("⟳ {}{detail}", row.label),
    }
}

fn wait_text(seconds: u64) -> Option<String> {
    Some(if seconds == 0 {
        "đang chờ lượt Gemini".to_string()
    } else {
        format!("đang chờ lượt Gemini {seconds}s")
    })
}

fn seconds(millis: u64) -> String {
    format!("{:.1}s", millis as f64 / 1000.0)
}

/// Share of the workflow that is finished (a running step counts as half done), 0..1.
pub fn progress_fraction(rows: &[StepRow]) -> f32 {
    if rows.is_empty() {
        return 0.0;
    }
    let done: f32 = rows
        .iter()
        .map(|r| match r.state {
            StepState::Done { .. } | StepState::Skipped => 1.0,
            StepState::Running | StepState::Waiting { .. } => 0.5,
            StepState::Pending | StepState::Failed(_) => 0.0,
        })
        .sum();
    done / rows.len() as f32
}

/// Draws the steps inside a card with a title such as "Đang đọc template, nội dung và chọn ảnh".
pub fn ui(ui: &mut Ui, title: &str, rows: &[StepRow], elapsed: Option<Duration>) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            if elapsed.is_some() {
                theme::spinner(ui, 20.0);
            }
            ui.label(RichText::new(title).size(16.5).bold().color(theme::TEXT));
            if let Some(elapsed) = elapsed {
                ui.label(RichText::new(format!("· {}s", elapsed.as_secs())).color(theme::MUTED));
            }
        });
        ui.add_space(4.0);
        theme::progress_bar(ui, "steps", progress_fraction(rows), elapsed.is_some());
        ui.add_space(8.0);
        let label_width = rows
            .iter()
            .map(|row| {
                ui.painter()
                    .layout_no_wrap(row.label.clone(), font_medium(14.5), theme::TEXT)
                    .size()
                    .x
            })
            .fold(0.0, f32::max)
            .min(ui.available_width() * 0.5);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, row) in rows.iter().enumerate() {
            anim::enter(ui, ui.id().with(("step", row.key)), 0.035 * i as f32, |ui| {
                step_row(ui, row, label_width)
            });
        }
    });
}

const ICON: f32 = 22.0;

/// The state icon: an arc spinner, a breathing dot while waiting for Gemini, a check that draws
/// itself when the step finishes, a cross, or a quiet dot.
fn step_icon(ui: &mut Ui, row: &StepRow) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(ICON), egui::Sense::hover());
    let ctx = ui.ctx();
    let (center, time) = (rect.center(), anim::now(ctx));
    let painter = ui.painter();
    match &row.state {
        StepState::Pending => {
            painter.circle_stroke(center, 4.0, egui::Stroke::new(1.5, theme::LINE_STRONG));
        }
        StepState::Running => {
            effects::spinner(painter, center, 7.5, 2.5, time);
            anim::smooth(ctx);
        }
        StepState::Waiting { .. } => {
            let breath = anim::breathe(time, 2.8);
            painter.circle_filled(center, 6.0 + 4.0 * breath, theme::WARN_BRIGHT.gamma_multiply(0.22 * (1.0 - 0.5 * breath)));
            painter.circle_filled(center, 4.5, theme::WARN_BRIGHT);
            anim::ambient(ctx);
        }
        StepState::Done { .. } => {
            let drawn = anim::appear(ctx, ui.id().with(("done", row.key)), 0.0, anim::SLOW);
            painter.circle_filled(center, 9.0 * anim::ease_out_back(drawn), theme::OK_BRIGHT);
            effects::check(painter, center, 13.0, drawn, egui::Stroke::new(2.0, egui::Color32::WHITE));
        }
        StepState::Skipped => {
            painter.line_segment(
                [center - egui::vec2(4.0, 0.0), center + egui::vec2(4.0, 0.0)],
                egui::Stroke::new(1.5, theme::FAINT),
            );
        }
        StepState::Failed(_) => {
            painter.circle_filled(center, 9.0, theme::DANGER_BRIGHT);
            effects::cross(painter, center, 7.0, egui::Stroke::new(2.0, egui::Color32::WHITE));
        }
    }
}

fn step_row(ui: &mut Ui, row: &StepRow, label_width: f32) {
    let detail = row.detail.clone().unwrap_or_default();
    let (label_color, status_color, status) = match &row.state {
        StepState::Pending => (theme::MUTED, theme::MUTED, String::new()),
        StepState::Running => (theme::TEXT, theme::ACCENT_INK, detail),
        StepState::Waiting { seconds } => {
            (theme::TEXT, theme::WARN, wait_text(*seconds).unwrap_or_default())
        }
        StepState::Done { millis } => {
            let text = if detail.is_empty() {
                seconds(*millis)
            } else {
                format!("{} · {detail}", seconds(*millis))
            };
            (theme::TEXT, theme::MUTED, text)
        }
        StepState::Skipped => (theme::MUTED, theme::MUTED, "bỏ qua".to_string()),
        StepState::Failed(message) => (theme::DANGER, theme::DANGER, message.clone()),
    };
    let background = ui.painter().add(egui::Shape::Noop);
    let rect = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                step_icon(ui, row);
                let (label, _) = ui.allocate_exact_size(egui::vec2(label_width, ICON), egui::Sense::hover());
                ui.painter().with_clip_rect(label.intersect(ui.clip_rect())).text(
                    label.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &row.label,
                    font_medium(14.5),
                    label_color,
                );
                ui.add(egui::Label::new(RichText::new(status).size(13.0).color(status_color)).wrap());
            });
        })
        .response
        .rect;
    // The active row is tinted: a light sweeps across a running step, a waiting one breathes calmly.
    let time = anim::now(ui.ctx());
    let shape = match row.state {
        StepState::Running => {
            let sweep = (time * 0.55).fract() as f32 * 1.8 - 0.4;
            let width = rect.width().max(1.0);
            effects::gradient_rect_shape(ui.ctx().pixels_per_point(), rect, 10.0, |p| {
                let x = (p.x - rect.left()) / width;
                let band = (1.0 - ((x - sweep) / 0.3).abs()).max(0.0);
                effects::mix(theme::ACCENT_SOFT, theme::SURFACE, band * band * 0.85)
            })
        }
        StepState::Waiting { .. } => egui::Shape::rect_filled(
            rect,
            egui::CornerRadius::same(10),
            theme::WARN_SOFT.gamma_multiply(0.55 + 0.45 * anim::breathe(time, 2.8)),
        ),
        _ => egui::Shape::Noop,
    };
    ui.painter().set(background, shape);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(state: StepState, detail: Option<&str>) -> StepRow {
        StepRow {
            key: "prepare_photos",
            label: "Chuẩn bị ảnh".into(),
            state,
            detail: detail.map(Into::into),
        }
    }

    #[test]
    fn progress_counts_finished_steps_and_half_of_the_running_one() {
        assert_eq!(progress_fraction(&[]), 0.0);
        let rows = [
            row(StepState::Done { millis: 900 }, None),
            row(StepState::Skipped, None),
            row(StepState::Running, None),
            row(StepState::Pending, None),
        ];
        assert!((progress_fraction(&rows) - 0.625).abs() < 1e-6);
        assert_eq!(progress_fraction(&[row(StepState::Done { millis: 1 }, None)]), 1.0);
    }

    #[test]
    fn running_label_shows_detail_and_waits() {
        assert_eq!(
            running_label(&row(StepState::Running, Some("18/40"))),
            "⟳ Chuẩn bị ảnh [18/40]"
        );
        assert_eq!(
            running_label(&row(StepState::Running, None)),
            "⟳ Chuẩn bị ảnh"
        );
        assert_eq!(
            running_label(&row(StepState::Waiting { seconds: 12 }, None)),
            "⏳ Chuẩn bị ảnh · đang chờ lượt Gemini 12s"
        );
    }
}
