//! What the template check found, shown under the link on step 1: the kind of template, its text
//! boxes and photos, and anything to watch out for.
use egui::{RichText, Ui};
use wedding_core::orders::workflow::TemplateCheck;

use crate::theme::{self, Tone, Weight};

pub fn template_info(ui: &mut Ui, check: &TemplateCheck) {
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
                ui.label(RichText::new(if title.is_empty() { "Template" } else { title }).medium());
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
                ui.label(RichText::new("Template đã gắn nhãn").medium());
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
