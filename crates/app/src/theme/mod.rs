//! The design system: a light theme in Canva's tone (cyan → blue → purple brand gradient on a cool
//! off-white page, white surfaces with large radii, hairlines and soft shadows), the fonts, and the
//! building blocks every screen uses (`blocks`, `buttons`, `controls`). Screens take colours, fonts
//! and widgets from here instead of hard-coding them.
mod blocks;
mod buttons;
mod controls;
mod fonts;

use egui::{
    Color32, CornerRadius, FontFamily, FontId, RichText, Stroke, TextStyle, Ui,
    epaint::Shadow,
};

pub use blocks::{
    fit_cap,
    Tone, bullets, card, card_head, chip, drop_zone, empty_state, error_text, field_label, note,
    PILL_CHROME, note_list, panel, pill, pill_text_width, spinner_text,
};
pub use buttons::{ghost_button, link, primary_button, small_ghost, small_primary};
pub use controls::{checkbox, mark, progress_bar, segmented, spinner};
pub use fonts::install_fonts;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// Page and surfaces.
pub const BG: Color32 = rgb(0xF6F7FB);
pub const SURFACE: Color32 = Color32::WHITE;
pub const SURFACE_2: Color32 = rgb(0xF7F8FC);
/// Translucent white of the bars that sit on the aurora background.
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(196, 196, 196, 196);
/// Dark band behind white text on a photo, and the light veil over a photo that is already used.
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 130);
pub const VEIL: Color32 = Color32::from_rgba_premultiplied(100, 100, 100, 100);
pub const SKELETON: Color32 = rgb(0xECEEF5);
pub const LINE: Color32 = rgb(0xE6E8F0);
pub const LINE_STRONG: Color32 = rgb(0xD5D9E4);
pub const SHADOW: Color32 = rgb(0x171940);

// Text.
pub const TEXT: Color32 = rgb(0x0E1318);
pub const MUTED: Color32 = rgb(0x5E6673);
pub const FAINT: Color32 = rgb(0x9AA1AE);

// Brand. `ACCENT` fills and icons; `ACCENT_INK` is the darker purple for small text (AA on tints).
pub const CYAN: Color32 = rgb(0x00C4CC);
pub const BLUE: Color32 = rgb(0x5A32FA);
pub const ACCENT: Color32 = rgb(0x8B3DFF);
pub const ACCENT_HOVER: Color32 = rgb(0x7D2AE8);
pub const ACCENT_INK: Color32 = rgb(0x6B21D9);
pub const ACCENT_SOFT: Color32 = rgb(0xF3EBFF);
pub const ACCENT_LINE: Color32 = rgb(0xDCC8FF);
pub const BRAND: [Color32; 3] = [CYAN, BLUE, ACCENT];
pub const BUTTON: [Color32; 3] = [BLUE, ACCENT, ACCENT_HOVER];

// Status. The plain name is the text colour (AA on white and on its tint), `_BRIGHT` is for dots,
// icons and fills, `_SOFT`/`_LINE` are the tint and its border.
pub const OK: Color32 = rgb(0x067A55);
pub const OK_BRIGHT: Color32 = rgb(0x12B886);
pub const OK_SOFT: Color32 = rgb(0xE6F8F1);
pub const OK_LINE: Color32 = rgb(0xBDEBD8);
pub const WARN: Color32 = rgb(0x9A5B00);
pub const WARN_BRIGHT: Color32 = rgb(0xF5A524);
pub const WARN_SOFT: Color32 = rgb(0xFFF6E0);
pub const WARN_LINE: Color32 = rgb(0xF6DC9F);
pub const DANGER: Color32 = rgb(0xC8243F);
pub const DANGER_BRIGHT: Color32 = rgb(0xF0425E);
pub const DANGER_SOFT: Color32 = rgb(0xFFECEF);
pub const DANGER_LINE: Color32 = rgb(0xF8C6CF);
pub const INFO_SOFT: Color32 = rgb(0xF3F5FF);
pub const INFO_LINE: Color32 = rgb(0xDCE1FB);

/// Aurora blobs: home position (fraction of the window), radius (fraction of the longer side) and
/// premultiplied colour (cyan, purple, blue and a little pink for warmth).
pub const AURORA: [([f32; 2], f32, Color32); 4] = [
    ([0.10, 0.08], 0.42, Color32::from_rgba_premultiplied(0, 33, 35, 44)),
    ([0.90, 0.04], 0.46, Color32::from_rgba_premultiplied(22, 10, 40, 40)),
    ([0.72, 0.98], 0.48, Color32::from_rgba_premultiplied(9, 5, 26, 27)),
    ([0.08, 0.94], 0.36, Color32::from_rgba_premultiplied(22, 9, 17, 22)),
];

// Radii.
pub const R_CARD: u8 = 18;
pub const R_PANEL: u8 = 14;
pub const R_CONTROL: u8 = 10;
pub const R_THUMB: u8 = 12;

/// Vertical gap between the cards of a screen.
pub const CARD_GAP: f32 = 14.0;

/// Inner margin of text inputs.
pub const INPUT_MARGIN: egui::Margin = egui::Margin::symmetric(12, 9);

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(fonts::MEDIUM.into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(fonts::BOLD.into()))
}

/// Font weights for `RichText` (egui's own `strong()` only changes the colour).
pub trait Weight {
    fn medium(self) -> RichText;
    fn bold(self) -> RichText;
}

impl Weight for RichText {
    fn medium(self) -> RichText {
        self.family(FontFamily::Name(fonts::MEDIUM.into())).strong()
    }

    fn bold(self) -> RichText {
        self.family(FontFamily::Name(fonts::BOLD.into())).strong()
    }
}

pub fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.text_styles = [
            (TextStyle::Heading, font_bold(26.0)),
            (TextStyle::Body, font_regular(14.5)),
            (TextStyle::Button, font_regular(14.0)),
            (TextStyle::Small, font_regular(12.0)),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.menu_margin = egui::Margin::same(8);
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE;
        v.faint_bg_color = SURFACE_2;
        // No override_text_color: it would also paint placeholders dark; labels use noninteractive fg.
        v.weak_text_color = Some(FAINT);
        v.hyperlink_color = ACCENT_INK;
        v.selection.bg_fill = ACCENT_LINE;
        // Also the focus ring of text inputs and the text of selected items.
        v.selection.stroke = Stroke::new(1.5, ACCENT_INK);
        v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(R_CARD);
        v.menu_corner_radius = CornerRadius::same(R_PANEL);
        let floating = Shadow {
            offset: [0, 14],
            blur: 40,
            spread: 0,
            color: SHADOW.gamma_multiply(0.16),
        };
        v.window_shadow = floating;
        v.popup_shadow = floating;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.bg_fill = SURFACE;
        v.widgets.inactive.weak_bg_fill = SURFACE;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE_STRONG);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.bg_fill = SURFACE;
        v.widgets.hovered.weak_bg_fill = ACCENT_SOFT;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, ACCENT_INK);
        v.widgets.active.bg_fill = ACCENT_SOFT;
        v.widgets.active.weak_bg_fill = ACCENT_SOFT;
        v.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
        // Also the colour of `RichText::strong()`: keep strong text dark.
        v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.open.bg_fill = SURFACE;
        v.widgets.open.weak_bg_fill = SURFACE;
        v.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(R_CONTROL);
        }
    });
}

/// Page title with a muted sub line; the first block of a screen's entrance.
pub fn heading(ui: &mut Ui, title: &str, sub: &str) {
    crate::anim::rise(ui, |ui| {
        ui.label(
            RichText::new(title)
                .font(font_bold(27.0))
                .extra_letter_spacing(-0.4)
                .color(TEXT),
        );
        if !sub.is_empty() {
            ui.label(RichText::new(sub).size(14.5).color(MUTED));
        }
    });
    ui.add_space(8.0);
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).color(MUTED));
}
