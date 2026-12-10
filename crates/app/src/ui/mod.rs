//! Screens and widgets of the app.
pub mod card_ocr;
pub mod file_drop;
pub mod order_input;
pub mod pdf_form;
pub mod photo_pool;
pub mod result;
pub mod review;
pub mod side_notes;
pub mod step_list;
pub mod tabs;
pub mod templates_editor;
pub mod templates_page;
pub mod thumbnails;
pub mod tiles;
pub mod top_bar;

use std::time::{Duration, Instant};

use crate::runtime::Runtime;
use thumbnails::Thumbnails;

/// Short message at the bottom of the window (like the web app's toast).
#[derive(Default)]
pub struct Toast {
    message: Option<(String, Instant)>,
}

impl Toast {
    pub fn show(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), Instant::now()));
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        let Some((message, since)) = &self.message else {
            return;
        };
        let left = Duration::from_millis(2800).saturating_sub(since.elapsed());
        if left.is_zero() {
            self.message = None;
            return;
        }
        ctx.request_repaint_after(left);
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -86.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(crate::theme::TEXT)
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(message.as_str()).color(egui::Color32::WHITE))
                    });
            });
    }
}

/// Shared services the screens need while drawing.
pub struct Env<'a> {
    pub rt: &'a Runtime,
    pub thumbs: &'a mut Thumbnails,
    pub toast: &'a mut Toast,
    /// Set by a screen to open Quản lý mẫu on this design.
    pub open_template: &'a mut Option<String>,
}

/// Opens a link in the default browser; failures become a toast.
pub fn open_url(toast: &mut Toast, url: &str) {
    if let Err(error) = open::that(url) {
        toast.show(format!("Không mở được link: {error}"));
    }
}

/// Image files the workflow accepts (same set as the web app's file pickers).
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "heic", "heif"];

pub fn is_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn pick_images(title: &str) -> Vec<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Ảnh", IMAGE_EXTENSIONS)
        .pick_files()
        .unwrap_or_default()
}
