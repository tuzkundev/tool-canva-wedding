//! Order tabs: the horizontal tab strip, and inside a tab the stepper, the current step and the
//! bottom action bar (back, progress or error, "Bước N/3", primary button).
use egui::{RichText, Ui};

use super::{Env, result, review, step_list};
use crate::order_tab::{OrderTab, Step};
use crate::runtime::Runtime;
use crate::theme;

pub enum TabAction {
    Select(usize),
    Close(usize),
    New,
}

/// The strip of order tabs with "+ Đơn mới".
pub fn strip(ui: &mut Ui, tabs: &[OrderTab], active: usize) -> Option<TabAction> {
    let mut action = None;
    egui::ScrollArea::horizontal()
        .id_salt("tab-strip")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, tab) in tabs.iter().enumerate() {
                    let selected = i == active;
                    let frame = egui::Frame::new()
                        .fill(if selected {
                            theme::SURFACE
                        } else {
                            theme::SURFACE_2
                        })
                        .stroke(egui::Stroke::new(
                            1.0,
                            if selected { theme::ACCENT } else { theme::LINE },
                        ))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(10, 6));
                    let mut close_rect = egui::Rect::NOTHING;
                    let response = frame
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if tab.attention {
                                    ui.label(RichText::new("●").color(theme::ACCENT).size(11.0));
                                }
                                ui.label(RichText::new(tab.title()).strong().color(if selected {
                                    theme::TEXT
                                } else {
                                    theme::MUTED
                                }));
                                if let Some(state) = tab.state_label() {
                                    let color = if tab.error.is_some() && !tab.is_busy() {
                                        theme::DANGER
                                    } else if tab.is_busy() {
                                        theme::ACCENT
                                    } else {
                                        theme::OK
                                    };
                                    ui.label(RichText::new(state).size(12.0).color(color));
                                }
                                close_rect = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("×").size(15.0).color(theme::MUTED),
                                        )
                                        .selectable(false),
                                    )
                                    .rect;
                            });
                        })
                        .response;
                    // One click target for the whole tab; the × area inside it closes the tab.
                    let click = ui.interact(
                        response.rect,
                        egui::Id::new(("tab", tab.id)),
                        egui::Sense::click(),
                    );
                    let on_close = click
                        .hover_pos()
                        .is_some_and(|p| close_rect.expand(3.0).contains(p));
                    if on_close {
                        ui.painter()
                            .circle_filled(close_rect.center(), 9.0, theme::ACCENT_SOFT);
                        ui.painter().text(
                            close_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "×",
                            egui::FontId::proportional(15.0),
                            theme::ACCENT,
                        );
                    }
                    let click = click.on_hover_text(if on_close {
                        "Đóng tab"
                    } else {
                        "Mở đơn này"
                    });
                    if click.clicked() {
                        action = Some(if on_close {
                            TabAction::Close(i)
                        } else {
                            TabAction::Select(i)
                        });
                    }
                }
                if theme::small_primary(ui, "+ Đơn mới", true).clicked() {
                    action = Some(TabAction::New);
                }
            });
        });
    action
}

/// Left stepper ① Thông tin đơn → ② Xem lại → ③ Hoàn tất.
pub fn stepper(ui: &mut Ui, step: Step) {
    const ITEMS: [(&str, &str); 3] = [
        ("Thông tin đơn", "Template, nội dung, ảnh"),
        ("Xem lại", "Sửa chữ, đổi ảnh"),
        ("Hoàn tất", "Link thiệp trong Canva"),
    ];
    ui.add_space(24.0);
    for (i, (title, sub)) in ITEMS.iter().enumerate() {
        let n = i as u8 + 1;
        let (active, done) = (n == step.number(), n < step.number());
        egui::Frame::new()
            .fill(if active {
                theme::SURFACE
            } else {
                egui::Color32::TRANSPARENT
            })
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    let (fill, stroke, text, glyph) = if done {
                        (theme::OK, theme::OK, egui::Color32::WHITE, "✓".to_string())
                    } else if active {
                        (
                            theme::ACCENT,
                            theme::ACCENT,
                            egui::Color32::WHITE,
                            n.to_string(),
                        )
                    } else {
                        (
                            theme::SURFACE,
                            theme::LINE_STRONG,
                            theme::MUTED,
                            n.to_string(),
                        )
                    };
                    ui.painter()
                        .circle(rect.center(), 14.0, fill, egui::Stroke::new(1.5, stroke));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        egui::FontId::proportional(13.0),
                        text,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(*title).strong().size(14.0).color(
                            if active || done {
                                theme::TEXT
                            } else {
                                theme::MUTED
                            },
                        ));
                        ui.label(RichText::new(*sub).size(12.0).color(theme::MUTED));
                    });
                });
            });
        ui.add_space(4.0);
    }
}

/// Bottom bar of a tab. Busy state disables the buttons like `setBusy` in app.js.
pub fn action_bar(ui: &mut Ui, tab: &mut OrderTab, rt: &Runtime) {
    ui.horizontal_centered(|ui| {
        let busy = tab.is_busy();
        if tab.step == Step::Review && theme::ghost_button(ui, "← Quay lại", !busy).clicked() {
            tab.back();
        }
        if let Some(running) = &tab.running {
            theme::spinner_text(
                ui,
                &format!("{} · {}s", running.title(), running.elapsed().as_secs()),
            );
        } else if let Some(error) = &tab.error {
            let width = (ui.available_width() - 300.0).max(200.0);
            ui.add_sized(
                [width, 20.0],
                egui::Label::new(RichText::new(error).color(theme::DANGER).strong()).truncate(),
            )
            .on_hover_text(error);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::primary_button(ui, tab.step.primary_label(), !busy).clicked() {
                match tab.step {
                    Step::Input => tab.start_analyze(rt),
                    Step::Review => tab.start_fill(rt),
                    Step::Result => tab.reset(),
                }
            }
            ui.label(
                RichText::new(format!("Bước {}/3", tab.step.number()))
                    .color(theme::MUTED)
                    .size(13.0),
            );
        });
    });
}

/// The body of a tab: the step list while a workflow runs, otherwise the current step.
pub fn content(ui: &mut Ui, tab: &mut OrderTab, env: &mut Env<'_>, drop_hover: Option<egui::Pos2>) {
    if let Some(running) = &tab.running {
        step_list::ui(
            ui,
            running.title(),
            running.steps(),
            Some(running.elapsed()),
        );
        return;
    }
    if let (Some((title, rows)), Some(error)) = (&tab.failed_steps, &tab.error) {
        step_list::ui(ui, title, rows, None);
        theme::note(ui, theme::Tone::Bad, "Lỗi", |ui| {
            ui.label(RichText::new(error).size(13.0));
        });
        ui.add_space(8.0);
    } else if let Some(error) = &tab.error {
        theme::note(ui, theme::Tone::Bad, "Lỗi", |ui| {
            ui.label(RichText::new(error).size(13.0));
        });
    }
    match tab.step {
        Step::Input => {
            let mcp = tab.mcp.clone();
            tab.input.ui(ui, env, &mcp, drop_hover);
        }
        Step::Review => match &mut tab.review {
            Some(state) => review::ui(ui, state, env),
            None => tab.step = Step::Input,
        },
        Step::Result => match (&tab.result, &tab.review) {
            (Some(r), Some(state)) => result::ui(ui, r, &state.review.field_labels, env),
            (Some(r), None) => result::ui(ui, r, &Default::default(), env),
            _ => tab.step = Step::Input,
        },
    }
}
