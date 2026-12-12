//! Top bar: brand, page navigation and status pills (Canva, Gemini, shared template maps), with the
//! Canva login flow (browser + loopback redirect).
use std::time::{Duration, Instant};

use anyhow::Context;
use egui::{RichText, Ui};
use wedding_core::canva::oauth;
use wedding_core::config;
use wedding_core::templates::store::{SharingStatus, sharing_status};

use crate::runtime::{Runtime, Task, poll_slot};
use crate::{anim, effects, theme};

const STATUS_REFRESH: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Orders,
    Templates,
}

pub struct TopBar {
    canva_connected: bool,
    checked_at: Option<Instant>,
    login: Option<Task<()>>,
    login_error: Option<String>,
}

impl Default for TopBar {
    fn default() -> Self {
        Self {
            canva_connected: oauth::is_canva_connected(),
            checked_at: Some(Instant::now()),
            login: None,
            login_error: None,
        }
    }
}

/// Label and whether it is "good" for the shared-maps pill.
pub fn sharing_label(status: &SharingStatus) -> (String, bool) {
    match status {
        SharingStatus::Shared => ("Mẫu dùng chung: Bật".to_string(), true),
        SharingStatus::LocalOnly => ("Mẫu dùng chung: Chỉ trên máy này".to_string(), false),
        SharingStatus::Error(_) => ("Mẫu dùng chung: lỗi kết nối".to_string(), false),
    }
}

impl TopBar {
    fn start_login(&mut self, rt: &Runtime) {
        self.login_error = None;
        self.login = Some(rt.spawn(async {
            let (url, wait) = oauth::start_login().await?;
            open::that(&url).context("Không mở được trình duyệt để đăng nhập Canva")?;
            wait.await.context("Đăng nhập Canva bị gián đoạn")?
        }));
    }

    fn refresh(&mut self) {
        if self
            .checked_at
            .is_none_or(|t| t.elapsed() >= STATUS_REFRESH)
        {
            self.canva_connected = oauth::is_canva_connected();
            self.checked_at = Some(Instant::now());
        }
        if let Some(result) = poll_slot(&mut self.login) {
            self.checked_at = None;
            self.canva_connected = oauth::is_canva_connected();
            if let Err(error) = result {
                self.login_error = Some(format!("{error:#}"));
            }
        }
    }

    /// Room the Canva connect item between the pills needs: the missing-credentials label, the
    /// waiting spinner with its label, or the connect link.
    fn connect_width(&self) -> f32 {
        if !oauth::is_canva_configured() {
            270.0
        } else if self.login.is_some() {
            200.0
        } else {
            90.0
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, rt: &Runtime, page: &mut Page) {
        self.refresh();
        ui.horizontal_centered(|ui| {
            brand_mark(ui);
            ui.label(
                RichText::new("Điền thiệp cưới")
                    .font(theme::font_bold(18.0))
                    .extra_letter_spacing(-0.2)
                    .color(theme::TEXT),
            );
            ui.add_space(14.0);
            const PAGES: [(Page, &str); 2] = [(Page::Orders, "Tạo đơn"), (Page::Templates, "Quản lý mẫu")];
            let selected = PAGES.iter().position(|(p, _)| p == page).unwrap_or(0);
            let labels = PAGES.map(|(_, label)| label);
            if let Some(clicked) = theme::segmented(ui, "pages", &labels, selected) {
                *page = PAGES[clicked].0;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let status = sharing_status();
                let (sharing, shared_ok) = sharing_label(&status);
                let gemini = config::is_gemini_configured();
                let gemini_text = if gemini {
                    "Gemini sẵn sàng"
                } else {
                    "Thiếu Gemini key"
                };
                let canva_text = if self.canva_connected {
                    "Canva đã kết nối"
                } else {
                    "Canva chưa kết nối"
                };
                // On a narrow window the longest pills are cut (full text on hover) so nothing
                // overlaps the page switch.
                let widths =
                    [sharing.as_str(), gemini_text, canva_text].map(|t| theme::pill_text_width(ui, t));
                let spacing = ui.spacing().item_spacing.x;
                let fixed = 3.0 * theme::PILL_CHROME + self.connect_width() + 5.0 * spacing;
                let cap = theme::fit_cap(&widths, ui.available_width() - fixed).max(40.0);
                let pill = theme::pill(ui, &sharing, shared_ok, cap);
                if let SharingStatus::Error(message) = status {
                    pill.on_hover_text(message);
                }
                theme::pill(ui, gemini_text, gemini, cap);
                if !oauth::is_canva_configured() {
                    ui.label(
                        RichText::new("Thiếu CANVA_CLIENT_ID/SECRET trong .env")
                            .size(13.0)
                            .color(theme::WARN),
                    );
                } else if self.login.is_some() {
                    theme::spinner(ui, 16.0);
                    ui.label(
                        RichText::new("Đang chờ đăng nhập Canva…")
                            .size(13.0)
                            .color(theme::MUTED),
                    );
                } else {
                    let label = if self.canva_connected {
                        "Kết nối lại"
                    } else {
                        "Kết nối Canva"
                    };
                    if theme::link(ui, label).clicked() {
                        self.start_login(rt);
                    }
                }
                theme::pill(ui, canva_text, self.canva_connected, cap);
                if let Some(error) = &self.login_error {
                    ui.add(
                        egui::Label::new(RichText::new(error).size(12.0).color(theme::DANGER))
                            .truncate(),
                    )
                    .on_hover_text(error);
                }
            });
        });
    }
}

/// The brand mark: a rounded square in the brand gradient that slowly flows, with a sparkle.
fn brand_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
    let time = anim::now(ui.ctx());
    let painter = ui.painter();
    effects::glow(painter, rect, 11, theme::ACCENT, 0.7);
    let drift = (time * 0.12) as f32;
    // A soft sheen wanders across the mark.
    let sheen = egui::vec2((time * 0.5).cos() as f32, (time * 0.5).sin() as f32) * 9.0;
    effects::gradient_rect(painter, rect, 11.0, |p| {
        let t = ((p.x - rect.left()) + (p.y - rect.top())) / (rect.width() * 2.0);
        let light = (1.0 - (p - rect.center() - sheen).length() / 20.0).max(0.0);
        effects::mix(effects::brand(t * 0.9 + drift), egui::Color32::WHITE, light * 0.22)
    });
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "✦",
        theme::font_regular(16.0),
        egui::Color32::WHITE,
    );
}
