//! Content blocks: cards, inner panels, notes, chips, status pills and small text helpers.
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Shape, Stroke, Ui, vec2};

use super::{
    ACCENT_INK, ACCENT_LINE, ACCENT_SOFT, DANGER, DANGER_BRIGHT, DANGER_LINE, DANGER_SOFT, FAINT,
    GLASS, INFO_LINE, INFO_SOFT, LINE, LINE_STRONG, MUTED, OK, OK_BRIGHT, OK_LINE, OK_SOFT, R_CARD,
    R_PANEL, SKELETON, SURFACE, SURFACE_2, TEXT, WARN, WARN_BRIGHT, WARN_LINE, WARN_SOFT, Weight,
    font_bold,
};
use crate::effects::{self, Elevation};
use crate::anim;

const PILL: CornerRadius = CornerRadius::same(255);

/// White rounded card with a hairline and a soft shadow; cards of a screen rise in one after another.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    anim::rise(ui, |ui| {
        let shadow = ui.painter().add(Shape::Noop);
        let out = Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(R_CARD))
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        ui.painter().set(
            shadow,
            effects::shadow(out.response.rect, R_CARD, Elevation::Card, 1.0),
        );
        out.inner
    })
}

/// Soft inner panel inside a card (a row, a box of the map editor, a drop zone).
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(SURFACE_2)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(R_PANEL))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
}

/// A place files can be dropped on: a dashed soft panel that lights up with a flowing gradient
/// border while files hover over it (`hover`).
pub fn drop_zone<R>(
    ui: &mut Ui,
    salt: impl std::hash::Hash,
    hover: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let id = ui.id().with(("drop-zone", salt));
    let background = ui.painter().add(Shape::Noop);
    let out = Frame::new()
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let rect = out.response.rect;
    let t = anim::tween_bool(ui.ctx(), id, hover, anim::BASE);
    let radius = CornerRadius::same(R_PANEL);
    let fill = effects::mix(SURFACE_2, ACCENT_SOFT, t);
    ui.painter()
        .set(background, Shape::rect_filled(rect, radius, fill));
    if t < 1.0 {
        let stroke = Stroke::new(1.2, LINE_STRONG.gamma_multiply(1.0 - t));
        effects::dashed_outline(ui.painter(), rect, f32::from(R_PANEL), stroke);
    }
    if t > 0.0 {
        let time = anim::now(ui.ctx());
        let pulse = 2.0 + anim::breathe(time, 1.2);
        effects::flowing_border(ui.painter(), rect.shrink(1.0), f32::from(R_PANEL), pulse, time, t);
        anim::smooth(ui.ctx());
    }
    out
}

/// Card heading "① Template Canva" with an optional right-side widget.
pub fn card_head(ui: &mut Ui, number: Option<u8>, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        if let Some(n) = number {
            let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
            effects::gradient_rect(ui.painter(), rect, 13.0, |p| {
                let t = ((p.x - rect.left()) + (p.y - rect.top())) / 52.0;
                effects::button_gradient(t)
            });
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                n.to_string(),
                font_bold(13.0),
                Color32::WHITE,
            );
            ui.add_space(2.0);
        }
        ui.label(RichText::new(title).size(16.5).bold().color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(6.0);
}

/// Small label above an input.
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).medium().color(TEXT));
}

fn chip_colored(ui: &mut Ui, text: &str, fill: Color32, color: Color32) -> egui::Response {
    // Painted by hand: a fixed height whatever layout it sits in.
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), super::font_medium(12.0), color);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 20.0, 24.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, PILL, fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Muted,
    Ok,
    Warn,
    Bad,
    Info,
}

impl Tone {
    /// (fill, border, title/text colour, bright dot).
    fn colors(self) -> (Color32, Color32, Color32, Color32) {
        match self {
            Tone::Accent => (ACCENT_SOFT, ACCENT_LINE, ACCENT_INK, super::ACCENT),
            Tone::Muted => (SKELETON, LINE, MUTED, FAINT),
            Tone::Info => (INFO_SOFT, INFO_LINE, TEXT, super::BLUE),
            Tone::Ok => (OK_SOFT, OK_LINE, OK, OK_BRIGHT),
            Tone::Warn => (WARN_SOFT, WARN_LINE, WARN, WARN_BRIGHT),
            Tone::Bad => (DANGER_SOFT, DANGER_LINE, DANGER, DANGER_BRIGHT),
        }
    }

    /// Dark body text that stays readable on the tone's tint.
    fn body(self) -> Color32 {
        match self {
            Tone::Warn => Color32::from_rgb(0x5F, 0x38, 0x00),
            Tone::Ok => Color32::from_rgb(0x06, 0x4E, 0x3B),
            Tone::Bad => Color32::from_rgb(0x86, 0x16, 0x2D),
            Tone::Accent => ACCENT_INK,
            Tone::Muted | Tone::Info => TEXT,
        }
    }
}

pub fn chip(ui: &mut Ui, text: &str, tone: Tone) -> egui::Response {
    let (fill, _, color, _) = tone.colors();
    chip_colored(ui, text, fill, color)
}

fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 6.5, color.gamma_multiply(0.18));
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

const PILL_FONT: f32 = 12.5;
/// Width of a status pill around its text (dot, gaps and padding).
pub const PILL_CHROME: f32 = 38.0;

/// Width of a pill's text when nothing is cut.
pub fn pill_text_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), super::font_regular(PILL_FONT), TEXT)
        .size()
        .x
}

/// The widest text each of several pills may have so that together they fit in `budget`: short
/// texts stay whole and only the longest ones are cut.
pub fn fit_cap(widths: &[f32], budget: f32) -> f32 {
    let total = |cap: f32| widths.iter().map(|w| w.min(cap)).sum::<f32>();
    let widest = widths.iter().copied().fold(0.0, f32::max);
    if total(widest) <= budget {
        return widest;
    }
    let (mut low, mut high) = (0.0, widest);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if total(mid) <= budget {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

/// Status pill with a coloured dot (green when `ok`, amber otherwise). A text wider than
/// `max_text` is cut with "…" and shown in full on hover.
pub fn pill(ui: &mut Ui, text: &str, ok: bool, max_text: f32) -> egui::Response {
    let (fill, stroke, color, bright) = if ok {
        (GLASS, LINE, TEXT, OK_BRIGHT)
    } else {
        (WARN_SOFT, WARN_LINE, WARN, WARN_BRIGHT)
    };
    // Painted by hand so the dot stays left of the text in a right-to-left bar too.
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        super::font_regular(PILL_FONT),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_text);
    let galley = ui.fonts(|f| f.layout_job(job));
    let cut = galley.elided;
    let size = vec2(PILL_CHROME + galley.size().x, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, PILL, fill, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    let center = egui::pos2(rect.left() + 15.0, rect.center().y);
    painter.circle_filled(center, 6.5, bright.gamma_multiply(0.18));
    painter.circle_filled(center, 3.5, bright);
    painter.galley(
        egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if cut {
        response.on_hover_text(text)
    } else {
        response
    }
}

/// A tinted note block with a status dot, a title and free content.
pub fn note<R>(ui: &mut Ui, tone: Tone, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (fill, stroke, color, bright) = tone.colors();
    let inner = anim::rise(ui, |ui| {
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke))
            .corner_radius(CornerRadius::same(R_PANEL))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.visuals_mut().override_text_color = Some(tone.body());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    dot(ui, bright);
                    ui.label(RichText::new(title).size(13.5).medium().color(color));
                });
                add(ui)
            })
            .inner
    });
    ui.add_space(4.0);
    inner
}

/// A note listing text lines; nothing is shown when `items` is empty.
pub fn note_list(ui: &mut Ui, tone: Tone, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    note(ui, tone, title, |ui| bullets(ui, items));
}

pub fn bullets(ui: &mut Ui, items: &[String]) {
    for item in items {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("•").size(13.0));
            ui.label(RichText::new(item).size(13.0));
        });
    }
}

/// Inline error text.
pub fn error_text(ui: &mut Ui, message: &str) {
    ui.label(RichText::new(message).medium().color(DANGER));
}

pub fn spinner_text(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        super::spinner(ui, 16.0);
        ui.label(RichText::new(text).color(MUTED));
    });
}

/// Quiet placeholder for an empty list: a dashed ring and a hint.
pub fn empty_state(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
        effects::dashed_outline(ui.painter(), rect, 14.0, Stroke::new(1.5, LINE_STRONG));
        ui.painter()
            .circle_filled(rect.center(), 3.0, LINE_STRONG);
        ui.label(RichText::new(text).size(13.0).color(MUTED));
    });
}

#[cfg(test)]
mod tests {
    use super::fit_cap;

    #[test]
    fn only_the_longest_pills_are_cut_to_fit() {
        let widths = [200.0, 100.0, 90.0];
        assert_eq!(fit_cap(&widths, 500.0), 200.0, "everything fits");
        let cap = fit_cap(&widths, 340.0);
        assert!((cap - 150.0).abs() < 0.01, "only the 200 one is cut: {cap}");
        let cap = fit_cap(&widths, 240.0);
        assert!((cap - 80.0).abs() < 0.01, "all three share the space: {cap}");
        assert_eq!(fit_cap(&[], 100.0), 0.0);
        assert!(fit_cap(&widths, -5.0) < 0.01);
    }
}
