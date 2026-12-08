//! Step 3 "Hoàn tất": links of the new Canva designs (copy / open) and the notes after filling.
use std::collections::BTreeMap;

use egui::{RichText, Ui};
use wedding_core::orders::workflow::FillResult;

use super::{Env, open_url, thumbnails};
use crate::theme::{self, Tone};

fn short(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > 70 {
        format!("{}…", chars[..70].iter().collect::<String>())
    } else {
        text.to_string()
    }
}

fn copy_to_clipboard(text: &str) -> Result<(), arboard::Error> {
    arboard::Clipboard::new()?.set_text(text.to_string())
}

pub fn ui(
    ui: &mut Ui,
    result: &FillResult,
    field_labels: &BTreeMap<String, String>,
    env: &mut Env<'_>,
) {
    theme::card(ui, |ui| {
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 26.0, theme::OK_SOFT);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "✓", egui::FontId::proportional(26.0), theme::OK);
            ui.label(RichText::new("Thiệp đã sẵn sàng").font(egui::FontId::new(26.0, egui::FontFamily::Name(theme::SERIF.into()))));
            ui.label(RichText::new("Mở thiệp trong Canva để kiểm tra lần cuối, rồi xuất MP4 hoặc chia sẻ link như bình thường.").color(theme::MUTED));
        });
        ui.add_space(8.0);
        for design in &result.designs {
            let url = design
                .edit_url
                .clone()
                .or_else(|| design.url.clone())
                .unwrap_or_default();
            egui::Frame::new()
                .fill(theme::SURFACE_2)
                .stroke(egui::Stroke::new(1.0, theme::LINE))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 230.0).max(200.0));
                            ui.label(RichText::new(&design.label).strong());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&url).size(12.0).color(theme::MUTED),
                                )
                                .truncate(),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::small_primary(ui, "Mở trong Canva", !url.is_empty()).clicked()
                            {
                                open_url(env.toast, &url);
                            }
                            if theme::small_ghost(ui, "Sao chép", !url.is_empty()).clicked() {
                                match copy_to_clipboard(&url) {
                                    Ok(()) => env.toast.show("Đã sao chép link"),
                                    Err(error) => {
                                        env.toast.show(format!("Không sao chép được link: {error}"))
                                    }
                                }
                            }
                        });
                    });
                });
        }
    });
    ui.add_space(10.0);
    let missing: Vec<String> = result
        .designs
        .iter()
        .filter(|d| !d.missing.is_empty())
        .map(|d| {
            format!(
                "{}: {}",
                d.label,
                d.missing
                    .iter()
                    .map(|f| short(field_labels.get(f).unwrap_or(f)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            )
        })
        .collect();
    theme::note_list(ui, Tone::Warn, "Cần hỏi lại khách", &result.content_checks);
    theme::note_list(
        ui,
        Tone::Bad,
        "Kiểm tra chữ sau khi điền: cần xem lại trong Canva",
        &result.text_issues,
    );
    if result.text_issues.is_empty() {
        theme::note_list(
            ui,
            Tone::Ok,
            "Đã kiểm tra chữ sau khi điền",
            &["Mọi ô đã điền đúng, không ô nào dài hơn chữ mẫu.".into()],
        );
    }
    theme::note_list(
        ui,
        Tone::Bad,
        "Ảnh lệch tone với thiệp (chỉnh tay trong Canva nếu cần)",
        &result.tone_mismatch,
    );
    theme::note_list(
        ui,
        Tone::Warn,
        "Ô vẫn giữ chữ mẫu, sửa tay trong Canva",
        &missing,
    );
    theme::note_list(ui, Tone::Warn, "Cần sửa tay trong Canva", &result.warnings);
    theme::note_list(
        ui,
        Tone::Info,
        "Khách gửi nhưng template không có ô",
        &result.unmatched,
    );
    theme::note_list(
        ui,
        Tone::Info,
        "Ô ảnh để trống (giữ ảnh mẫu)",
        &result.empty_slots,
    );
    if !result.unused_photos.is_empty() {
        egui::Frame::new()
            .fill(theme::SURFACE)
            .stroke(egui::Stroke::new(1.0, theme::LINE))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::CollapsingHeader::new(
                    RichText::new(format!("{} ảnh không dùng", result.unused_photos.len()))
                        .strong()
                        .size(13.0),
                )
                .id_salt("unused-photos")
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for p in &result.unused_photos {
                            let (rect, response) = ui
                                .allocate_exact_size(egui::vec2(88.0, 88.0), egui::Sense::hover());
                            thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, 6);
                            response.on_hover_text(&p.name);
                        }
                    });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn short_cuts_at_seventy_characters() {
        let long = "ạ".repeat(80);
        assert_eq!(short(&long).chars().count(), 71);
        assert_eq!(short("Lễ Vu Quy"), "Lễ Vu Quy");
    }
}
