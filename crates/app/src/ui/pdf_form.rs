//! "Tải form PDF": reads a customer form sent as a PDF (same table as the Google Sheet form) and puts
//! its rows into the content box in the Google Sheet form layout, where the user can check and edit them.
use std::path::{Path, PathBuf};

use egui::Ui;
use wedding_core::forms::pdf_form::read_pdf_form;

use crate::runtime::{Runtime, Task};
use crate::theme;

#[derive(Default)]
pub enum PdfForm {
    #[default]
    Idle,
    Reading { name: String, task: Task<String> },
    Failed(String),
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub fn pick_pdf() -> Option<PathBuf> {
    rfd::FileDialog::new().set_title("Chọn file PDF form của khách").add_filter("PDF", &["pdf"]).pick_file()
}

/// Content after adding a form read from a PDF: the current content, a blank line, then the form.
pub fn append_form(content: &str, form: &str) -> String {
    let current = content.trim_end();
    if current.is_empty() { form.to_string() } else { format!("{current}\n\n{form}") }
}

impl PdfForm {
    pub fn is_busy(&self) -> bool {
        matches!(self, PdfForm::Reading { .. })
    }

    /// Starts reading the first PDF among `paths`; does nothing while another PDF is being read.
    pub fn start(&mut self, rt: &Runtime, paths: Vec<PathBuf>) {
        let Some(path) = paths.into_iter().find(|p| is_pdf(p)) else { return };
        if self.is_busy() {
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        *self = PdfForm::Reading { name, task: rt.spawn(async move { read_pdf_form(&path).await }) };
    }

    /// Collects a finished read: on success the form is appended to `content` and a toast names the file.
    pub fn poll(&mut self, content: &mut String) -> Option<String> {
        let PdfForm::Reading { name, task } = self else { return None };
        let result = task.poll()?;
        let name = std::mem::take(name);
        match result {
            Ok(form) => {
                *content = append_form(content, &form);
                *self = PdfForm::Idle;
                Some(format!("Đã đọc form từ \"{name}\" vào nội dung"))
            }
            Err(error) => {
                *self = PdfForm::Failed(format!("{error:#}"));
                None
            }
        }
    }

    /// Button row under the content box, with the reading spinner or the error.
    pub fn ui(&mut self, ui: &mut Ui, rt: &Runtime) {
        ui.horizontal(|ui| {
            if theme::small_ghost(ui, "Tải form PDF", !self.is_busy()).clicked() {
                if let Some(path) = pick_pdf() {
                    self.start(rt, vec![path]);
                }
            }
            // Wraps beside the button instead of widening the page on a narrow window.
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Khách gửi form dạng file PDF? Tải lên hoặc kéo thả file vào đây, AI chép bảng vào ô nội dung như form Google Sheet.")
                        .size(13.0)
                        .color(theme::MUTED),
                )
                .wrap(),
            );
        });
        match self {
            PdfForm::Idle => {}
            PdfForm::Reading { name, .. } => theme::spinner_text(ui, &format!("Đang đọc form \"{name}\" (khoảng 10–30 giây)…")),
            PdfForm::Failed(message) => theme::error_text(ui, message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_goes_after_existing_content() {
        assert_eq!(append_form("Ghi chú: in 200 thiệp  \n", "Dữ liệu form"), "Ghi chú: in 200 thiệp\n\nDữ liệu form");
        assert_eq!(append_form(" \n", "Dữ liệu form"), "Dữ liệu form");
    }

    #[test]
    fn recognises_pdf_by_extension() {
        assert!(is_pdf(Path::new("/x/Form Cưới.PDF")));
        assert!(!is_pdf(Path::new("/x/anh.jpg")));
    }
}
