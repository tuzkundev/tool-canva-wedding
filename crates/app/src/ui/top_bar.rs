//! Top bar: brand, page navigation and status pills (Canva, Gemini, shared template maps), with the
//! Canva login flow (browser + loopback redirect).
use std::time::{Duration, Instant};

use anyhow::Context;
use egui::{RichText, Ui};
use wedding_core::canva::oauth;
use wedding_core::config;
use wedding_core::templates::store::{SharingStatus, sharing_status};

use crate::runtime::{Runtime, Task, poll_slot};
use crate::theme;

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

    pub fn ui(&mut self, ui: &mut Ui, rt: &Runtime, page: &mut Page) {
        self.refresh();
        ui.horizontal_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(9), theme::ACCENT);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "✦",
                egui::FontId::proportional(15.0),
                egui::Color32::WHITE,
            );
            ui.label(RichText::new("Điền thiệp cưới").font(egui::FontId::new(
                19.0,
                egui::FontFamily::Name(theme::SERIF.into()),
            )));
            ui.add_space(16.0);
            for (target, label) in [(Page::Orders, "Tạo đơn"), (Page::Templates, "Quản lý mẫu")]
            {
                let active = *page == target;
                let text = RichText::new(label).strong().color(if active {
                    theme::ACCENT
                } else {
                    theme::MUTED
                });
                if ui.selectable_label(active, text).clicked() {
                    *page = target;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (sharing, shared_ok) = sharing_label(&sharing_status());
                let pill = theme::pill(ui, &sharing, shared_ok);
                if let SharingStatus::Error(message) = sharing_status() {
                    pill.on_hover_text(message);
                }
                let gemini = config::is_gemini_configured();
                theme::pill(
                    ui,
                    if gemini {
                        "Gemini sẵn sàng"
                    } else {
                        "Thiếu Gemini key"
                    },
                    gemini,
                );
                if !oauth::is_canva_configured() {
                    ui.label(
                        RichText::new("Thiếu CANVA_CLIENT_ID/SECRET trong .env")
                            .size(13.0)
                            .color(theme::WARN),
                    );
                } else if self.login.is_some() {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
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
                    if ui
                        .link(
                            RichText::new(label)
                                .strong()
                                .size(13.0)
                                .color(theme::ACCENT),
                        )
                        .clicked()
                    {
                        self.start_login(rt);
                    }
                }
                theme::pill(
                    ui,
                    if self.canva_connected {
                        "Canva đã kết nối"
                    } else {
                        "Canva chưa kết nối"
                    },
                    self.canva_connected,
                );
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
