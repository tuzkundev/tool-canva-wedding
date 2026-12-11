//! Step 1 "Thông tin đơn": template link with automatic (debounced) check, customer content, paper
//! invitation OCR, photos and number of copies.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{RichText, Ui};
use wedding_core::ai::extract_content::CopySide;
use wedding_core::canva::mcp::McpSession;
use wedding_core::orders::workflow::{TemplateCheck, check_template};

use super::card_ocr::CardOcr;
use super::pdf_form::PdfForm;
use super::tiles::{add_tile, choice, photo_tile};
use super::{Env, is_image, pick_images};
use crate::runtime::{Runtime, Task};
use crate::theme::{self, Tone};

const CHECK_DEBOUNCE: Duration = Duration::from_millis(500);

pub enum CheckState {
    Idle,
    Running {
        link: String,
        task: Task<TemplateCheck>,
    },
    Done(TemplateCheck),
    Failed(String),
}

/// Where dropped files go on this screen (rects from the last frame).
#[derive(Default, Clone, Copy)]
pub struct DropZones {
    pub card: Option<egui::Rect>,
    pub photos: Option<egui::Rect>,
}

pub struct OrderInput {
    pub link: String,
    link_edited: Option<Instant>,
    last_checked: String,
    pub check: CheckState,
    pub content: String,
    pub card: CardOcr,
    pub pdf: PdfForm,
    /// Short message to show as a toast on the next frame (e.g. a PDF form was read).
    notice: Option<String>,
    pub photos: Vec<PathBuf>,
    /// Ticked invitations; neither ticked means the single shared copy ("Bản chung").
    pub groom_family: bool,
    pub bride_family: bool,
    /// Scroll the invitation choice into view on the next frame (set by the demo pre-fill).
    pub reveal_choice: bool,
    pub zones: DropZones,
}

impl Default for OrderInput {
    fn default() -> Self {
        Self {
            link: String::new(),
            link_edited: None,
            last_checked: String::new(),
            check: CheckState::Idle,
            content: String::new(),
            card: CardOcr::Idle,
            pdf: PdfForm::Idle,
            notice: None,
            photos: Vec::new(),
            groom_family: false,
            bride_family: false,
            reveal_choice: false,
            zones: DropZones::default(),
        }
    }
}

/// Chip text describing the content, like `updateContentKind` in app.js.
pub fn content_kind(text: &str) -> Option<String> {
    let mut kinds = Vec::new();
    if text.contains("docs.google.com/spreadsheets") {
        kinds.push("Google Sheet form");
    } else if text.contains("Dữ liệu form của khách từ file PDF") {
        kinds.push("Form PDF");
    } else if !text.trim().is_empty() {
        kinds.push("Tin nhắn");
    }
    if text.contains("drive.google.com") {
        kinds.push("có link ảnh Drive");
    }
    (!kinds.is_empty()).then(|| kinds.join(" · "))
}

fn file_key(path: &std::path::Path) -> (String, u64) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    (name, std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

impl OrderInput {
    /// The families ticked in "Thiệp cần tạo" (empty for the shared copy).
    pub fn sides(&self) -> Vec<CopySide> {
        let mut sides = Vec::new();
        if self.groom_family {
            sides.push(CopySide::NhaTrai);
        }
        if self.bride_family {
            sides.push(CopySide::NhaGai);
        }
        sides
    }

    /// Adds image files, skipping ones already added (same name and size, like the web app).
    pub fn add_photos(&mut self, paths: Vec<PathBuf>) {
        let mut known: Vec<(String, u64)> = self.photos.iter().map(|p| file_key(p)).collect();
        for path in paths.into_iter().filter(|p| is_image(p)) {
            let key = file_key(&path);
            if !known.contains(&key) {
                known.push(key);
                self.photos.push(path);
            }
        }
    }

    /// Clears the order but keeps the template link and its check (like resetOrder in app.js).
    pub fn reset_keeping_link(&mut self) {
        let fresh = OrderInput {
            link: std::mem::take(&mut self.link),
            check: std::mem::replace(&mut self.check, CheckState::Idle),
            ..OrderInput::default()
        };
        *self = OrderInput {
            last_checked: fresh.link.trim().to_string(),
            ..fresh
        };
    }

    /// Starts checking the template link now, replacing (and so cancelling) an older check.
    pub fn check_now(&mut self, rt: &Runtime, mcp: &Arc<McpSession>) {
        let link = self.link.trim().to_string();
        self.link_edited = None;
        if link.is_empty() {
            return;
        }
        self.last_checked = link.clone();
        let mcp = mcp.clone();
        let for_task = link.clone();
        self.check = CheckState::Running {
            link,
            task: rt.spawn(async move { check_template(&for_task, &mcp).await }),
        };
    }

    /// Runs the debounced check and collects finished background work. Returns how long until the
    /// debounce fires, so the caller can schedule a repaint.
    pub fn poll(&mut self, rt: &Runtime, mcp: &Arc<McpSession>) -> Option<Duration> {
        self.card.poll();
        if let Some(message) = self.pdf.poll(&mut self.content) {
            self.notice = Some(message);
        }
        if let CheckState::Running { link, task } = &mut self.check {
            if let Some(result) = task.poll() {
                // A result for a link the user has since changed is stale: ignore it.
                let fresh = *link == self.link.trim();
                self.check = match result {
                    _ if !fresh => CheckState::Idle,
                    Ok(check) => CheckState::Done(check),
                    Err(error) => CheckState::Failed(format!("{error:#}")),
                };
            }
        }
        let edited = self.link_edited?;
        let link = self.link.trim();
        if link.is_empty() || link == self.last_checked {
            self.link_edited = None;
            return None;
        }
        let elapsed = edited.elapsed();
        if elapsed >= CHECK_DEBOUNCE {
            self.check_now(rt, mcp);
            None
        } else {
            Some(CHECK_DEBOUNCE - elapsed)
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        env: &mut Env<'_>,
        mcp: &Arc<McpSession>,
        drop_hover: Option<egui::Pos2>,
    ) {
        theme::heading(
            ui,
            "Tạo thiệp cho đơn mới",
            "Dán link template, nội dung khách gửi và ảnh. Công cụ sẽ đọc, chọn ảnh và để bạn xem lại trước khi điền.",
        );
        theme::card(ui, |ui| self.template_card(ui, env, mcp));
        ui.add_space(10.0);
        theme::card(ui, |ui| self.content_card(ui, env, drop_hover));
        ui.add_space(10.0);
        theme::card(ui, |ui| self.photos_card(ui, env, drop_hover));
        ui.add_space(10.0);
        theme::card(ui, |ui| self.copies_card(ui));
    }

    fn template_card(&mut self, ui: &mut Ui, env: &mut Env<'_>, mcp: &Arc<McpSession>) {
        theme::card_head(ui, Some(1), "Template Canva", |_| {});
        ui.label(RichText::new("Link template").size(13.0).strong());
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.link)
                .hint_text("https://www.canva.com/design/…/edit")
                .desired_width(ui.available_width() - 110.0);
            if ui.add(edit).changed() {
                self.link_edited = Some(Instant::now());
            }
            if theme::ghost_button(ui, "Kiểm tra", true).clicked() {
                self.check_now(env.rt, mcp);
            }
        });
        match &self.check {
            CheckState::Idle => {}
            CheckState::Running { .. } => theme::spinner_text(ui, "Đang đọc template…"),
            CheckState::Failed(message) => theme::error_text(ui, message),
            CheckState::Done(check) => template_info(ui, check),
        }
    }

    fn content_card(&mut self, ui: &mut Ui, env: &mut Env<'_>, drop_hover: Option<egui::Pos2>) {
        if let Some(message) = self.notice.take() {
            env.toast.show(message);
        }
        let kind = content_kind(&self.content);
        theme::card_head(ui, Some(2), "Nội dung khách gửi", |ui| {
            if let Some(kind) = &kind {
                theme::chip(ui, kind, Tone::Accent);
            }
        });
        ui.label(
            RichText::new("Dán link Google Sheet form, tải form PDF, hoặc dán tin nhắn Zalo/Messenger")
                .size(13.0)
                .strong(),
        );
        ui.add(
            egui::TextEdit::multiline(&mut self.content)
                .hint_text("https://docs.google.com/spreadsheets/d/…/edit\nhoặc: Cô dâu Nguyễn Thị Lan, chú rể Trần Văn Minh, cưới ngày 20/12/2026 lúc 11h tại…")
                .desired_rows(7)
                .desired_width(f32::INFINITY),
        );
        theme::hint(
            ui,
            "Sheet cần bật chia sẻ \"Bất kỳ ai có đường liên kết\". Link ảnh Google Drive trong nội dung sẽ được tự tải nếu bạn không chọn ảnh.",
        );
        ui.add_space(6.0);
        self.pdf.ui(ui, env.rt);
        let hover = drop_hover.is_some_and(|p| self.zones.card.is_some_and(|r| r.contains(p)));
        self.zones.card = Some(self.card.ui(ui, env, &mut self.content, hover));
    }

    fn photos_card(&mut self, ui: &mut Ui, env: &mut Env<'_>, drop_hover: Option<egui::Pos2>) {
        let count = self.photos.len();
        theme::card_head(ui, Some(3), "Ảnh khách gửi", |ui| {
            if count > 0 {
                theme::chip(ui, &format!("{count} ảnh"), Tone::Accent)
            } else {
                theme::chip(ui, "Chưa có ảnh", Tone::Muted)
            };
        });
        let in_card = self
            .zones
            .card
            .is_some_and(|r| drop_hover.is_some_and(|p| r.contains(p)));
        let hover = drop_hover.is_some() && !in_card;
        let mut remove = None;
        let response = egui::Frame::new()
            .stroke(if hover {
                egui::Stroke::new(1.5, theme::ACCENT)
            } else {
                egui::Stroke::NONE
            })
            .fill(if hover {
                theme::ACCENT_SOFT
            } else {
                egui::Color32::TRANSPARENT
            })
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    if add_tile(ui).clicked() {
                        let picked = pick_images("Chọn ảnh khách gửi");
                        self.add_photos(picked);
                    }
                    for (i, path) in self.photos.iter().enumerate() {
                        if photo_tile(ui, env, path) {
                            remove = Some(i);
                        }
                    }
                });
            })
            .response;
        self.zones.photos = Some(response.rect);
        if let Some(i) = remove {
            self.photos.remove(i);
        }
        theme::hint(
            ui,
            "JPG, PNG, WEBP, HEIC. Gửi dư cũng được, AI sẽ chọn ảnh đẹp và chia đều theo bộ ảnh.",
        );
    }

    fn copies_card(&mut self, ui: &mut Ui) {
        theme::card_head(ui, Some(4), "Thiệp cần tạo", |_| {});
        // Wraps on a narrow window instead of pushing the last tile off the card.
        let layout = egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true);
        let tiles = ui.with_layout(layout, |ui| {
            if choice(
                ui,
                self.groom_family,
                true,
                "Nhà trai",
                "Đọc cột Nhà trai của form: lễ thành hôn, giờ, địa điểm nhà trai",
            ) {
                self.groom_family = !self.groom_family;
            }
            if choice(
                ui,
                self.bride_family,
                true,
                "Nhà gái",
                "Đọc cột Nhà gái của form: lễ vu quy, giờ, địa điểm nhà gái",
            ) {
                self.bride_family = !self.bride_family;
            }
            if choice(
                ui,
                !self.groom_family && !self.bride_family,
                false,
                "Bản chung",
                "Một thiệp cho đơn không chia nhà (tin nhắn một lễ chung)",
            ) {
                self.groom_family = false;
                self.bride_family = false;
            }
        });
        if std::mem::take(&mut self.reveal_choice) {
            ui.scroll_to_rect(tiles.response.rect, Some(egui::Align::Center));
        }
        theme::hint(
            ui,
            "Tích một nhà để tạo thiệp nhà đó, tích cả hai để tạo 2 thiệp. Mỗi thiệp chỉ đọc cột của nhà mình và các dòng chung (tên cô dâu chú rể, bố mẹ hai bên).",
        );
    }
}

fn template_info(ui: &mut Ui, check: &TemplateCheck) {
    let warnings = match check {
        TemplateCheck::Edit {
            title,
            text_count,
            image_count,
            page_count,
            warnings,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if title.is_empty() { "Template" } else { title }).strong());
                theme::chip(ui, "AI tự nhận diện", Tone::Accent);
            });
            theme::hint(
                ui,
                &format!(
                    "{page_count} trang · {text_count} ô chữ · {image_count} ảnh. Chưa gắn nhãn: AI sẽ tự chọn ô chữ và ảnh cưới mẫu cần thay."
                ),
            );
            warnings
        }
        TemplateCheck::Autofill {
            text_fields,
            image_slots,
            warnings,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Template đã gắn nhãn").strong());
                theme::chip(ui, "Autofill", Tone::Ok);
            });
            let fields = if text_fields.is_empty() {
                "không có ô chữ".to_string()
            } else {
                text_fields.join(", ")
            };
            theme::hint(
                ui,
                &format!(
                    "{} ô chữ · {} ô ảnh: {fields}",
                    text_fields.len(),
                    image_slots.len()
                ),
            );
            warnings
        }
    };
    theme::note_list(ui, Tone::Warn, "Cần chú ý", warnings);
}

#[cfg(test)]
mod tests {
    use super::content_kind;

    #[test]
    fn content_kind_matches_web_app() {
        assert_eq!(content_kind(""), None);
        assert_eq!(content_kind("Cô dâu Thuý Nga"), Some("Tin nhắn".into()));
        assert_eq!(
            content_kind("https://docs.google.com/spreadsheets/d/x"),
            Some("Google Sheet form".into())
        );
        assert_eq!(
            content_kind("ảnh: https://drive.google.com/x"),
            Some("Tin nhắn · có link ảnh Drive".into())
        );
    }
}
