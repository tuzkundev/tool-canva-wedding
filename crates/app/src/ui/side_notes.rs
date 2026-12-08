//! Side notes of the review step, the same notes and texts as `renderSideNotes` in the web app.
use egui::{RichText, Ui};
use wedding_core::orders::store::PhotoSource;
use wedding_core::orders::workflow::OrderReview;
use wedding_core::templates::checks::MapStatus;

use super::review::ReviewState;
use super::{Env, open_url};
use crate::theme::{self, Tone};

fn photo_source_note(ui: &mut Ui, r: &OrderReview, env: &mut Env<'_>) {
    let links = |ui: &mut Ui, env: &mut Env<'_>| {
        for url in &r.photo_links {
            if ui
                .link(RichText::new(url).size(13.0).color(theme::ACCENT))
                .clicked()
            {
                open_url(env.toast, url);
            }
        }
    };
    match r.photo_source {
        PhotoSource::Drive => theme::note(
            ui,
            Tone::Ok,
            &format!("Đã tự tải {} ảnh từ Google Drive", r.photos.len()),
            |ui| links(ui, env),
        ),
        PhotoSource::None if !r.image_slots.is_empty() => {
            let has_links = !r.photo_links.is_empty();
            let title = if has_links {
                "Chưa có ảnh: link ảnh không tự tải được"
            } else {
                "Chưa có ảnh nào"
            };
            theme::note(ui, Tone::Warn, title, |ui| {
                links(ui, env);
                ui.label(
                    RichText::new(if has_links {
                        "Tải ảnh về, quay lại bước 1 và thêm ảnh."
                    } else {
                        "Quay lại bước 1 và thêm ảnh khách gửi."
                    })
                    .size(13.0),
                );
            });
        }
        _ => {}
    }
}

/// Whether the text came from the template's approved map; offers Quản lý mẫu when it did not.
fn template_map_note(ui: &mut Ui, r: &OrderReview, env: &mut Env<'_>) {
    let mut open = |ui: &mut Ui, text: &str| {
        if ui
            .link(RichText::new(text).size(13.0).strong().color(theme::ACCENT))
            .clicked()
        {
            *env.open_template = Some(r.design_id.clone());
        }
    };
    match r.template_map {
        Some(MapStatus::Approved) => theme::note_list(
            ui,
            Tone::Ok,
            "Mẫu đã duyệt",
            &["Chữ được điền theo bản đồ đã duyệt của mẫu này.".into()],
        ),
        Some(MapStatus::Stale) => theme::note(
            ui,
            Tone::Warn,
            "Mẫu đã đổi, cần duyệt lại",
            |ui| {
                theme::bullets(
                    ui,
                    &["Mẫu trong Canva khác lúc duyệt nên AI tự đoán từng ô cho đơn này.".into()],
                );
                open(ui, "Mở Quản lý mẫu");
            },
        ),
        Some(MapStatus::Unapproved) => theme::note(ui, Tone::Info, "Mẫu chưa duyệt", |ui| {
            theme::bullets(
                ui,
                &[
                    "AI tự đoán từng ô chữ. Duyệt mẫu một lần để các đơn sau điền ổn định hơn."
                        .into(),
                ],
            );
            open(ui, "Duyệt mẫu này");
        }),
        None => {}
    }
}

pub fn side_notes(ui: &mut Ui, state: &ReviewState, env: &mut Env<'_>) {
    let r = &state.review;
    theme::note_list(ui, Tone::Warn, "Cần hỏi lại khách", &r.content_checks);
    template_map_note(ui, r, env);
    let off_tone = state.mismatched_slots().len();
    if off_tone > 0 {
        theme::note_list(ui, Tone::Bad, &format!("{off_tone} ô ảnh lệch tone"), &[
            "Khách không có ảnh đủ hợp tone cho các ô viền đỏ. Bấm ô để xem ảnh hợp nhất, hoặc chỉnh màu trong Canva sau.".into(),
        ]);
    } else if r.tone.is_some() {
        theme::note_list(
            ui,
            Tone::Ok,
            "Ảnh đã hợp tone với thiệp",
            &["Mọi ô ảnh đều nhận ảnh có tone gần với ảnh mẫu.".into()],
        );
    }
    let flagged = state.flagged_count();
    if flagged > 0 {
        theme::note_list(ui, Tone::Warn, &format!("{flagged} ô cần kiểm tra"), &[
            "Các ô tô vàng vẫn chứa thông tin của mẫu hoặc chưa có dữ liệu. Điền hoặc để trống để giữ chữ mẫu.".into(),
        ]);
    }
    photo_source_note(ui, r, env);
    theme::note_list(
        ui,
        Tone::Info,
        "Khách gửi nhưng template không có ô",
        &r.unmatched,
    );
    theme::note_list(ui, Tone::Warn, "Cần sửa tay trong Canva", &r.warnings);
}
