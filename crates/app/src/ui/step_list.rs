//! Live list of workflow steps: ✓ done (duration), ⟳ running (detail), ⏳ waiting for Gemini,
//! · pending, "bỏ qua" for skipped steps and ✗ with the message for a failed step.
use std::time::Duration;

use egui::{RichText, Ui};
use wedding_core::orders::progress::StepState;

use crate::runtime::StepRow;
use crate::theme;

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

/// Draws the steps inside a card with a title such as "Đang đọc template, nội dung và chọn ảnh".
pub fn ui(ui: &mut Ui, title: &str, rows: &[StepRow], elapsed: Option<Duration>) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            if elapsed.is_some() {
                ui.add(egui::Spinner::new().color(theme::ACCENT));
            }
            ui.label(RichText::new(title).size(16.0).strong());
            if let Some(elapsed) = elapsed {
                ui.label(RichText::new(format!("· {}s", elapsed.as_secs())).color(theme::MUTED));
            }
        });
        ui.add_space(6.0);
        egui::Grid::new(ui.id().with("steps"))
            .num_columns(3)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for row in rows {
                    step_row(ui, row);
                    ui.end_row();
                }
            });
    });
}

fn step_row(ui: &mut Ui, row: &StepRow) {
    let detail = row.detail.clone().unwrap_or_default();
    let (icon, color, label_color, status): (&str, egui::Color32, egui::Color32, String) =
        match &row.state {
            StepState::Pending => ("·", theme::MUTED, theme::MUTED, String::new()),
            StepState::Running => ("⟳", theme::ACCENT, theme::TEXT, detail),
            StepState::Waiting { seconds } => (
                "⏳",
                theme::WARN,
                theme::TEXT,
                wait_text(*seconds).unwrap_or_default(),
            ),
            StepState::Done { millis } => {
                let text = if detail.is_empty() {
                    seconds(*millis)
                } else {
                    format!("{} · {detail}", seconds(*millis))
                };
                ("✓", theme::OK, theme::TEXT, text)
            }
            StepState::Skipped => ("–", theme::MUTED, theme::MUTED, "bỏ qua".to_string()),
            StepState::Failed(message) => ("✗", theme::DANGER, theme::DANGER, message.clone()),
        };
    ui.horizontal(|ui| {
        ui.set_min_width(20.0);
        if matches!(row.state, StepState::Running) {
            ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT));
        } else {
            ui.label(RichText::new(icon).strong().color(color));
        }
    });
    ui.label(RichText::new(&row.label).color(label_color));
    let status_color = match row.state {
        StepState::Failed(_) => theme::DANGER,
        StepState::Waiting { .. } => theme::WARN,
        _ => theme::MUTED,
    };
    ui.add(egui::Label::new(RichText::new(status).size(13.0).color(status_color)).wrap());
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
