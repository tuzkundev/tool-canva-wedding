//! Step 3 "Hoàn tất": links of the new Canva designs (copy / open) and the notes after filling.
use std::collections::BTreeMap;

use egui::{RichText, Ui};
use wedding_core::orders::workflow::FillResult;

use super::{Env, open_url, thumbnails};
use crate::confetti::Celebration;
use crate::theme::{self, Tone, Weight};
use crate::{anim, effects};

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

const BADGE: f32 = 64.0;

/// The success badge. With a celebration it pops in, its ring ripples and the check draws itself
/// while confetti bursts out of it; afterwards (or without one) it is static.
fn success_badge(ui: &mut Ui, celebration: Option<&mut Celebration>) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(BADGE), egui::Sense::hover());
    let ctx = ui.ctx().clone();
    let elapsed = match celebration {
        Some(c) => {
            let elapsed = c.elapsed(&ctx);
            if !c.finished(&ctx) {
                c.paint(&ctx, rect.center(), ctx.screen_rect());
            }
            elapsed
        }
        None => f32::MAX,
    };
    let painter = ui.painter();
    let pop = anim::ease_out_back(anim::phase(elapsed, 0.0, 0.45));
    let ripple = anim::phase(elapsed, 0.1, 0.9);
    if ripple < 1.0 {
        painter.circle_stroke(
            rect.center(),
            BADGE / 2.0 + 26.0 * anim::ease_out_cubic(ripple),
            egui::Stroke::new(2.0, theme::OK_BRIGHT.gamma_multiply(0.5 * (1.0 - ripple))),
        );
    }
    painter.circle_filled(rect.center(), BADGE / 2.0 * pop, theme::OK_SOFT);
    painter.circle_filled(rect.center(), (BADGE / 2.0 - 8.0) * pop, theme::OK_BRIGHT);
    effects::check(
        painter,
        rect.center(),
        BADGE * 0.56,
        anim::ease_out_cubic(anim::phase(elapsed, 0.25, 0.4)),
        egui::Stroke::new(3.5, egui::Color32::WHITE),
    );
}

pub fn ui(
    ui: &mut Ui,
    result: &FillResult,
    field_labels: &BTreeMap<String, String>,
    celebration: Option<&mut Celebration>,
    env: &mut Env<'_>,
) {
    theme::card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            success_badge(ui, celebration);
            ui.add_space(4.0);
            ui.label(
                RichText::new("Thiệp đã sẵn sàng")
                    .font(theme::font_bold(26.0))
                    .extra_letter_spacing(-0.4)
                    .color(theme::TEXT),
            );
            ui.label(RichText::new("Mở thiệp trong Canva để kiểm tra lần cuối, rồi xuất MP4 hoặc chia sẻ link như bình thường.").color(theme::MUTED));
        });
        ui.add_space(10.0);
        for (i, design) in result.designs.iter().enumerate() {
            let url = design
                .edit_url
                .clone()
                .or_else(|| design.url.clone())
                .unwrap_or_default();
            anim::enter(ui, ui.id().with(("design", i)), 0.25 + 0.07 * i as f32, |ui| {
                theme::panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 240.0).max(200.0));
                            ui.label(RichText::new(&design.label).medium());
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
        theme::panel(ui, |ui| {
            egui::CollapsingHeader::new(
                RichText::new(format!("{} ảnh không dùng", result.unused_photos.len()))
                    .medium()
                    .size(13.0),
            )
            .id_salt("unused-photos")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for p in &result.unused_photos {
                        let (rect, response) = ui
                            .allocate_exact_size(egui::vec2(88.0, 88.0), egui::Sense::hover());
                        thumbnails::paint_photo(ui, rect, &p.thumb_path, env.thumbs, env.rt, theme::R_THUMB);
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
