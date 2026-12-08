//! "Khách gửi ảnh thiệp giấy?": AI reads a paper invitation; the user ticks which items go into the
//! content box.
use std::path::PathBuf;

use egui::{RichText, Ui};
use wedding_core::ai::read_invitation_card::CardItem;
use wedding_core::orders::workflow::read_card;

use super::{Env, is_image, pick_images};
use crate::runtime::{Runtime, Task};
use crate::theme::{self, Tone};

const MAX_CARD_PHOTOS: usize = 6;
const THUMB: f32 = 64.0;

#[derive(Default)]
pub enum CardOcr {
    #[default]
    Idle,
    Reading {
        files: Vec<PathBuf>,
        task: Task<Vec<CardItem>>,
    },
    Read {
        files: Vec<PathBuf>,
        items: Vec<CardItem>,
        checked: Vec<bool>,
    },
    Failed {
        files: Vec<PathBuf>,
        message: String,
    },
}

/// Text appended to the content box, exactly like app.js: the current content (trailing whitespace
/// trimmed), a blank line, then "Thông tin từ thiệp giấy:" and one "label: value" line per item.
pub fn append_items(content: &str, items: &[&CardItem]) -> String {
    let lines: Vec<String> = items
        .iter()
        .map(|i| format!("{}: {}", i.label, i.value))
        .collect();
    let block = std::iter::once("Thông tin từ thiệp giấy:".to_string())
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n");
    let current = content.trim_end();
    if current.is_empty() {
        block
    } else {
        format!("{current}\n\n{block}")
    }
}

impl CardOcr {
    pub fn is_busy(&self) -> bool {
        matches!(self, CardOcr::Reading { .. })
    }

    /// Starts reading up to six image files (others are ignored); does nothing while already reading.
    pub fn start(&mut self, rt: &Runtime, paths: Vec<PathBuf>) {
        let files: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| is_image(p))
            .take(MAX_CARD_PHOTOS)
            .collect();
        if files.is_empty() || self.is_busy() {
            return;
        }
        let owned = files.clone();
        *self = CardOcr::Reading {
            files,
            task: rt.spawn(async move { read_card(&owned).await }),
        };
    }

    pub fn poll(&mut self) {
        let CardOcr::Reading { files, task } = self else {
            return;
        };
        let Some(result) = task.poll() else { return };
        let files = std::mem::take(files);
        *self = match result {
            Ok(items) => CardOcr::Read {
                checked: vec![true; items.len()],
                files,
                items,
            },
            Err(error) => CardOcr::Failed {
                files,
                message: format!("{error:#}"),
            },
        };
    }

    fn files(&self) -> &[PathBuf] {
        match self {
            CardOcr::Idle => &[],
            CardOcr::Reading { files, .. }
            | CardOcr::Read { files, .. }
            | CardOcr::Failed { files, .. } => files,
        }
    }

    /// Draws the panel; returns its rect so dropped files can be routed to it.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        env: &mut Env<'_>,
        content: &mut String,
        drop_hover: bool,
    ) -> egui::Rect {
        let stroke = if drop_hover {
            egui::Stroke::new(1.5, theme::ACCENT)
        } else {
            egui::Stroke::new(1.0, theme::LINE_STRONG)
        };
        let fill = if drop_hover {
            theme::ACCENT_SOFT
        } else {
            theme::SURFACE_2
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 140.0).max(120.0));
                        ui.label(RichText::new("Khách gửi ảnh thiệp giấy?").strong());
                        theme::hint(ui, "Tải ảnh thiệp (mặt trước, mặt sau) lên, AI đọc thông tin để bạn chọn mục nào đưa vào nội dung.");
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::small_ghost(ui, "Đọc ảnh thiệp", !self.is_busy()).clicked() {
                            let picked = pick_images("Chọn ảnh thiệp giấy");
                            self.start(env.rt, picked);
                        }
                    });
                });
                self.body(ui, env, content);
            })
            .response
            .rect
    }

    fn thumbs(&self, ui: &mut Ui, env: &mut Env<'_>) {
        let files: Vec<PathBuf> = self
            .files()
            .iter()
            .filter(|f| !super::thumbnails::is_heic(f))
            .cloned()
            .collect();
        if files.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for file in &files {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(THUMB, THUMB), egui::Sense::click());
                super::thumbnails::paint_photo(ui, rect, file, env.thumbs, env.rt, 6);
                if response.on_hover_text(file.display().to_string()).clicked() {
                    super::open_url(env.toast, &file.display().to_string());
                }
            }
        });
    }

    fn body(&mut self, ui: &mut Ui, env: &mut Env<'_>, content: &mut String) {
        if matches!(self, CardOcr::Idle) {
            return;
        }
        ui.add_space(6.0);
        self.thumbs(ui, env);
        let mut clear = false;
        match self {
            CardOcr::Idle => {}
            CardOcr::Reading { .. } => {
                theme::spinner_text(ui, "Đang đọc thông tin trên thiệp (khoảng 10–30 giây)…")
            }
            CardOcr::Failed { message, .. } => theme::error_text(ui, message),
            CardOcr::Read { items, .. } if items.is_empty() => {
                theme::note(
                    ui,
                    Tone::Warn,
                    "Không đọc được thông tin nào",
                    |ui| {
                        ui.label("Ảnh có thể mờ hoặc không phải thiệp cưới. Hãy thử ảnh rõ hơn, hoặc gõ tay vào ô nội dung.");
                    },
                );
            }
            CardOcr::Read { items, checked, .. } => {
                theme::hint(
                    ui,
                    &format!(
                        "AI đọc được {} mục. Bỏ tích mục không muốn dùng, có thể sửa chữ sau khi thêm vào nội dung.",
                        items.len()
                    ),
                );
                egui::Grid::new(ui.id().with("ocr-items"))
                    .num_columns(3)
                    .spacing([10.0, 4.0])
                    .striped(false)
                    .show(ui, |ui| {
                        for (item, on) in items.iter().zip(checked.iter_mut()) {
                            ui.checkbox(on, "");
                            let style = |t: &str| {
                                if *on {
                                    RichText::new(t)
                                } else {
                                    RichText::new(t).strikethrough().color(theme::MUTED)
                                }
                            };
                            ui.label(style(&item.label).strong().size(13.0));
                            ui.label(style(&item.value).size(13.0));
                            ui.end_row();
                        }
                    });
                let n = checked.iter().filter(|c| **c).count();
                ui.horizontal(|ui| {
                    let all = n == checked.len();
                    if theme::small_ghost(
                        ui,
                        if all {
                            "Bỏ chọn tất cả"
                        } else {
                            "Chọn tất cả"
                        },
                        true,
                    )
                    .clicked()
                    {
                        checked.iter_mut().for_each(|c| *c = !all);
                    }
                    if theme::small_ghost(ui, "Huỷ", true).clicked() {
                        clear = true;
                    }
                    if theme::small_primary(ui, &format!("Thêm {n} mục vào nội dung"), n > 0)
                        .clicked()
                    {
                        let picked: Vec<&CardItem> = items
                            .iter()
                            .zip(checked.iter())
                            .filter(|(_, c)| **c)
                            .map(|(i, _)| i)
                            .collect();
                        *content = append_items(content, &picked);
                        env.toast
                            .show(format!("Đã thêm {} mục vào nội dung", picked.len()));
                        clear = true;
                    }
                });
            }
        }
        if clear {
            *self = CardOcr::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &str, value: &str) -> CardItem {
        CardItem {
            label: label.into(),
            value: value.into(),
        }
    }

    #[test]
    fn appends_block_after_existing_content() {
        let (a, b) = (item("Cô dâu", "Thuý Nga"), item("Chú rể", "Trần Dương"));
        assert_eq!(
            append_items("Xin chào  \n", &[&a, &b]),
            "Xin chào\n\nThông tin từ thiệp giấy:\nCô dâu: Thuý Nga\nChú rể: Trần Dương"
        );
    }

    #[test]
    fn empty_content_gets_only_the_block() {
        let a = item("Lễ Vu Quy", "ngày 18 tháng 11 năm Bính Ngọ");
        assert_eq!(
            append_items("  \n", &[&a]),
            "Thông tin từ thiệp giấy:\nLễ Vu Quy: ngày 18 tháng 11 năm Bính Ngọ"
        );
    }
}
