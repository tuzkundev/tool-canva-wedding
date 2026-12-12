//! Order tabs: the horizontal strip of tab pills, and inside a tab the current step and the
//! bottom action bar (back, progress or error, "Bước N/3", primary button).
use egui::{RichText, Ui};

use super::{Env, result, review, step_list};
use crate::effects::{self, Elevation};
use crate::order_tab::{OrderTab, Step};
use crate::runtime::Runtime;
use crate::theme::{self, Weight, font_medium};
use crate::anim;

pub enum TabAction {
    Select(usize),
    Close(usize),
    New,
}

const TAB_HEIGHT: f32 = 36.0;
const TAB_RADIUS: u8 = 18;
const CLOSE_SIZE: f32 = 20.0;

/// Colours (text, tint) of a tab's state chip.
fn state_colors(tab: &OrderTab) -> (egui::Color32, egui::Color32) {
    if tab.is_busy() {
        (theme::ACCENT_INK, theme::ACCENT_SOFT)
    } else if tab.error.is_some() {
        (theme::DANGER, theme::DANGER_SOFT)
    } else {
        (theme::OK, theme::OK_SOFT)
    }
}

/// One pill of the strip. Returns its rect and what was clicked.
fn tab_pill(ui: &mut Ui, tab: &OrderTab, index: usize, selected: bool) -> (egui::Rect, Option<TabAction>) {
    let id = egui::Id::new(("tab", tab.id));
    let painter = ui.painter().clone();
    let layout = |text: String, font: egui::FontId| {
        painter.layout_no_wrap(text, font, egui::Color32::PLACEHOLDER)
    };
    let title = layout(tab.title(), font_medium(13.5));
    let state = tab.state_label().map(|s| layout(s, font_medium(11.5)));
    let dot = if tab.attention { 14.0 } else { 0.0 };
    let state_width = state.as_ref().map_or(0.0, |g| g.size().x + 16.0 + 8.0);
    let width = 14.0 + dot + title.size().x + state_width + 8.0 + CLOSE_SIZE + 8.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TAB_HEIGHT), egui::Sense::click());
    let ctx = ui.ctx();
    // A new tab pops in.
    let pop = anim::appear(ctx, id.with("pop"), 0.0, anim::BASE);
    let mut painter = painter;
    painter.multiply_opacity(pop);
    let shift = egui::vec2(0.0, 8.0 * (1.0 - pop));
    let rect_shown = rect.translate(shift);
    let active = anim::tween_bool(ctx, id.with("active"), selected, anim::BASE);
    let hover = anim::tween_bool(ctx, id.with("hover"), response.hovered(), anim::FAST);
    let rest = theme::SURFACE.gamma_multiply(0.45 + 0.4 * hover);
    painter.rect(
        rect_shown,
        egui::CornerRadius::same(TAB_RADIUS),
        rest.gamma_multiply(1.0 - active),
        egui::Stroke::new(1.0, theme::LINE.gamma_multiply(1.0 - active)),
        egui::StrokeKind::Inside,
    );
    let mut x = rect_shown.left() + 14.0;
    let mid = rect_shown.center().y;
    if tab.attention {
        let pulse = anim::breathe(anim::now(ctx), 1.6);
        painter.circle_filled(egui::pos2(x + 4.0, mid), 4.0 + 3.0 * pulse, theme::ACCENT.gamma_multiply(0.25 * (1.0 - pulse)));
        painter.circle_filled(egui::pos2(x + 4.0, mid), 4.0, theme::ACCENT);
        anim::ambient(ctx);
        x += dot;
    }
    let title_color = effects::mix(effects::mix(theme::MUTED, theme::TEXT, hover), theme::TEXT, active);
    painter.galley(egui::pos2(x, mid - title.size().y / 2.0), title.clone(), title_color);
    x += title.size().x + 8.0;
    if let Some(state) = state {
        let (color, tint) = state_colors(tab);
        let chip = egui::Rect::from_min_size(
            egui::pos2(x, mid - 10.0),
            egui::vec2(state.size().x + 16.0, 20.0),
        );
        painter.rect_filled(chip, egui::CornerRadius::same(10), tint);
        painter.galley(chip.center() - state.size() / 2.0, state, color);
        x = chip.right() + 8.0;
    }
    let close = egui::Rect::from_center_size(
        egui::pos2(x + CLOSE_SIZE / 2.0, mid),
        egui::Vec2::splat(CLOSE_SIZE),
    );
    let on_close = response
        .hover_pos()
        .is_some_and(|p| close.translate(-shift).expand(3.0).contains(p));
    let close_hover = anim::tween_bool(ctx, id.with("close"), on_close, anim::FAST);
    painter.circle_filled(close.center(), CLOSE_SIZE / 2.0, theme::ACCENT_SOFT.gamma_multiply(close_hover));
    effects::cross(
        &painter,
        close.center(),
        7.0,
        egui::Stroke::new(1.5, effects::mix(theme::FAINT, theme::ACCENT_INK, close_hover)),
    );
    let name = tab.title();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
    });
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if on_close { "Đóng tab" } else { "Mở đơn này" });
    let action = response.clicked().then(|| {
        if on_close {
            TabAction::Close(index)
        } else {
            TabAction::Select(index)
        }
    });
    (rect, action)
}

/// The strip of order tabs with "+ Đơn mới": pills with a white indicator that slides to the
/// active tab.
pub fn strip(ui: &mut Ui, tabs: &[OrderTab], active: usize) -> Option<TabAction> {
    let mut action = None;
    egui::ScrollArea::horizontal()
        .id_salt("tab-strip")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let origin = ui.cursor().left();
                let indicator = ui.painter().add(egui::Shape::Noop);
                let mut active_rect = None;
                for (i, tab) in tabs.iter().enumerate() {
                    let (rect, clicked) = tab_pill(ui, tab, i, i == active);
                    if i == active {
                        active_rect = Some(rect);
                    }
                    if clicked.is_some() {
                        action = clicked;
                    }
                }
                if let Some(target) = active_rect {
                    // Relative to the strip, so scrolling does not make the indicator lag.
                    let (left, right) = anim::glide(
                        ui.ctx(),
                        ui.id().with("tab-indicator"),
                        target.left() - origin,
                        target.right() - origin,
                    );
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(origin + left, target.top()),
                        egui::pos2(origin + right, target.bottom()),
                    );
                    ui.painter().set(
                        indicator,
                        egui::Shape::Vec(vec![
                            effects::shadow(rect, TAB_RADIUS, Elevation::Raised, 1.0),
                            egui::Shape::rect_filled(rect, egui::CornerRadius::same(TAB_RADIUS), theme::SURFACE),
                            egui::Shape::rect_stroke(
                                rect,
                                egui::CornerRadius::same(TAB_RADIUS),
                                egui::Stroke::new(1.0, theme::ACCENT_LINE),
                                egui::StrokeKind::Inside,
                            ),
                        ]),
                    );
                }
                ui.add_space(4.0);
                if theme::small_primary(ui, "+ Đơn mới", true).clicked() {
                    action = Some(TabAction::New);
                }
            });
        });
    action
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
            let width = (ui.available_width() - 330.0).max(200.0);
            ui.add_sized(
                [width, 20.0],
                egui::Label::new(RichText::new(error).color(theme::DANGER).medium()).truncate(),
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
        Step::Result => {
            let labels = tab.review.as_ref().map(|s| &s.review.field_labels);
            match &tab.result {
                Some(r) => result::ui(
                    ui,
                    r,
                    labels.unwrap_or(&Default::default()),
                    tab.celebration.as_mut(),
                    env,
                ),
                None => tab.step = Step::Input,
            }
        }
    }
}
