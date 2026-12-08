//! Warm light theme close to the former web UI (cream background, wine-red accent), Vietnamese fonts
//! and the small building blocks every screen uses (cards, notes, chips, pills, buttons).
use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText,
    Stroke, TextStyle, Ui,
};

pub const BG: Color32 = Color32::from_rgb(0xf6, 0xf2, 0xec);
pub const SURFACE: Color32 = Color32::WHITE;
pub const SURFACE_2: Color32 = Color32::from_rgb(0xfb, 0xf8, 0xf4);
pub const TEXT: Color32 = Color32::from_rgb(0x2a, 0x22, 0x20);
pub const MUTED: Color32 = Color32::from_rgb(0x7d, 0x71, 0x6b);
pub const LINE: Color32 = Color32::from_rgb(0xe9, 0xe1, 0xd8);
pub const LINE_STRONG: Color32 = Color32::from_rgb(0xd9, 0xcd, 0xc1);
pub const ACCENT: Color32 = Color32::from_rgb(0x8c, 0x2f, 0x45);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x74, 0x25, 0x3a);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xf6, 0xe8, 0xeb);
pub const OK: Color32 = Color32::from_rgb(0x2f, 0x7a, 0x52);
pub const OK_SOFT: Color32 = Color32::from_rgb(0xe6, 0xf2, 0xea);
pub const WARN: Color32 = Color32::from_rgb(0x8a, 0x5a, 0x00);
pub const WARN_SOFT: Color32 = Color32::from_rgb(0xfd, 0xf3, 0xdf);
pub const WARN_LINE: Color32 = Color32::from_rgb(0xe9, 0xc7, 0x7c);
pub const DANGER: Color32 = Color32::from_rgb(0xa3, 0x26, 0x2f);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(0xfb, 0xe9, 0xea);

pub const SERIF: &str = "serif";

const PRIMARY_FONTS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/Library/Fonts/Arial Unicode.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/ArialHB.ttc",
];
const SERIF_FONTS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Georgia Bold.ttf",
    "/System/Library/Fonts/Supplemental/Georgia.ttf",
];
/// Symbols such as ⟳ and ⏳ that Arial Unicode lacks.
const SYMBOL_FONTS: &[&str] = &["/System/Library/Fonts/Apple Symbols.ttf"];

fn load_first(paths: &[&str]) -> Option<(String, Vec<u8>)> {
    paths
        .iter()
        .find_map(|p| std::fs::read(p).ok().map(|bytes| (p.to_string(), bytes)))
}

/// Loads a Vietnamese-capable system font as the primary proportional font. egui's bundled fonts stay
/// as fallbacks (emoji), so the app still renders when none of the system fonts exist.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, paths: &[&str], families: &[FontFamily], first: bool| -> bool {
        let Some((path, bytes)) = load_first(paths) else {
            eprintln!("[font] Không tìm thấy font {name} ({})", paths.join(", "));
            return false;
        };
        eprintln!("[font] {name}: {path}");
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
        for family in families {
            let list = fonts.families.entry(family.clone()).or_default();
            if first {
                list.insert(0, name.to_string())
            } else {
                list.push(name.to_string())
            }
        }
        true
    };
    let has_primary = add(
        "primary",
        PRIMARY_FONTS,
        &[FontFamily::Proportional, FontFamily::Monospace],
        true,
    );
    add(
        "symbols",
        SYMBOL_FONTS,
        &[FontFamily::Proportional, FontFamily::Monospace],
        false,
    );
    let has_serif = add("serif", SERIF_FONTS, &[], false);
    let mut serif = Vec::new();
    if has_serif {
        serif.push("serif".to_string());
    }
    if has_primary {
        serif.push("primary".to_string());
    }
    serif.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(FontFamily::Name(SERIF.into()), serif);
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(26.0, FontFamily::Name(SERIF.into())),
            ),
            (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE;
        v.faint_bg_color = SURFACE_2;
        // No override_text_color: it would also paint placeholders dark; labels use noninteractive fg.
        v.weak_text_color = Some(Color32::from_rgb(0xa8, 0x9d, 0x96));
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT_SOFT;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.bg_fill = SURFACE;
        v.widgets.inactive.weak_bg_fill = SURFACE;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE_STRONG);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.bg_fill = SURFACE;
        v.widgets.hovered.weak_bg_fill = SURFACE;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.bg_fill = ACCENT_SOFT;
        v.widgets.active.weak_bg_fill = ACCENT_SOFT;
        v.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
        // Also the colour of `RichText::strong()`: keep strong text dark, like headings on the web.
        v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.open.bg_fill = SURFACE;
        v.widgets.open.weak_bg_fill = SURFACE;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(4);
        }
    });
}

/// White rounded card with a soft border, like `.card`.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(22, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Card heading "① Template Canva" with an optional right-side widget.
pub fn card_head(ui: &mut Ui, number: Option<u8>, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        if let Some(n) = number {
            chip_colored(ui, &n.to_string(), ACCENT_SOFT, ACCENT);
        }
        ui.label(RichText::new(title).size(16.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(4.0);
}

pub fn heading(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).font(FontId::new(26.0, FontFamily::Name(SERIF.into()))));
    if !sub.is_empty() {
        ui.label(RichText::new(sub).color(MUTED));
    }
    ui.add_space(6.0);
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).color(MUTED));
}

pub fn chip_colored(ui: &mut Ui, text: &str, fill: Color32, color: Color32) -> egui::Response {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).strong().color(color))
        })
        .response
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
    fn colors(self) -> (Color32, Color32, Color32) {
        // (fill, border, text)
        match self {
            Tone::Accent => (ACCENT_SOFT, ACCENT_SOFT, ACCENT),
            Tone::Muted | Tone::Info => (SURFACE_2, LINE, MUTED),
            Tone::Ok => (OK_SOFT, Color32::from_rgb(0xc5, 0xe2, 0xcf), OK),
            Tone::Warn => (WARN_SOFT, Color32::from_rgb(0xf0, 0xd8, 0xa8), WARN),
            Tone::Bad => (DANGER_SOFT, Color32::from_rgb(0xf1, 0xc4, 0xc8), DANGER),
        }
    }
}

pub fn chip(ui: &mut Ui, text: &str, tone: Tone) -> egui::Response {
    let (fill, _, color) = tone.colors();
    chip_colored(ui, text, fill, color)
}

/// Status pill with a coloured dot, like `.pill.ok` / `.pill.bad`.
pub fn pill(ui: &mut Ui, text: &str, ok: bool) -> egui::Response {
    let (fill, stroke, color, dot) = if ok {
        (SURFACE, LINE, TEXT, OK)
    } else {
        (WARN_SOFT, Color32::from_rgb(0xf0, 0xd8, 0xa8), WARN, WARN)
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, dot);
                ui.label(RichText::new(text).size(13.0).color(color));
            });
        })
        .response
}

/// A coloured note block (`.note.warn` etc.) with a title and free content.
pub fn note<R>(ui: &mut Ui, tone: Tone, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (fill, stroke, color) = tone.colors();
    let (fill, text) = match tone {
        Tone::Info | Tone::Muted => (SURFACE, TEXT),
        Tone::Warn => (fill, Color32::from_rgb(0x5c, 0x3d, 0x00)),
        Tone::Ok => (fill, Color32::from_rgb(0x1f, 0x55, 0x37)),
        Tone::Bad => (fill, Color32::from_rgb(0x7a, 0x1c, 0x24)),
        Tone::Accent => (fill, color),
    };
    let inner = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(text);
            ui.label(RichText::new(title).size(13.0).strong());
            add(ui)
        })
        .inner;
    ui.add_space(4.0);
    inner
}

/// A note listing text lines; nothing is shown when `items` is empty (like `note()` in app.js).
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

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 36.0));
    let response = ui.add_enabled(enabled, button);
    if response.hovered() && enabled {
        ui.painter().rect_filled(
            response.rect,
            CornerRadius::same(10),
            ACCENT_HOVER.gamma_multiply(0.25),
        );
    }
    response
}

pub fn small_primary(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(
        RichText::new(text)
            .size(13.0)
            .strong()
            .color(Color32::WHITE),
    )
    .fill(ACCENT)
    .corner_radius(CornerRadius::same(8));
    ui.add_enabled(enabled, button)
}

pub fn ghost_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).strong())
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 36.0));
    ui.add_enabled(enabled, button)
}

pub fn small_ghost(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(13.0))
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(8));
    ui.add_enabled(enabled, button)
}

/// Inline error text like `.progress.error`.
pub fn error_text(ui: &mut Ui, message: &str) {
    ui.label(RichText::new(message).color(DANGER).strong());
}

pub fn spinner_text(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().color(ACCENT));
        ui.label(RichText::new(text).color(MUTED));
    });
}
