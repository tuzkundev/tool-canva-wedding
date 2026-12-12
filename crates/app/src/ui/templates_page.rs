//! Quản lý mẫu: list of template maps, "AI đề xuất" for a pasted link, and the map editor with
//! "Lưu nháp" / "Duyệt bản đồ". The sharing status (Cloudflare KV) is shown at the top.
use std::sync::Arc;

use egui::{RichText, Ui};
use wedding_core::canva::mcp::McpSession;
use wedding_core::templates::checks::MapView;
use wedding_core::templates::map::TemplateMapStatus;
use wedding_core::templates::service::{
    TemplateSummary, get_map, list_maps, propose_map, save_map,
};
use wedding_core::templates::store::{SharingStatus, sharing_status};

use super::templates_editor::{MapEditor, status_chip};
use super::{Env, Toast};
use crate::runtime::{Runtime, Task, poll_slot};
use crate::theme::{self, Tone, Weight};
use crate::anim;

pub struct TemplatesPage {
    mcp: Arc<McpSession>,
    link: String,
    proposing: Option<Task<MapView>>,
    rows: Vec<TemplateSummary>,
    loading: Option<Task<Vec<TemplateSummary>>>,
    list_error: Option<String>,
    editor: Option<MapEditor>,
    opening: Option<Task<MapView>>,
    stale_check: Option<(String, Task<MapView>)>,
    saving: Option<(bool, Task<MapView>)>,
    confirm_approve: Option<usize>,
}

impl Default for TemplatesPage {
    fn default() -> Self {
        Self {
            mcp: Arc::new(McpSession::new()),
            link: String::new(),
            proposing: None,
            rows: Vec::new(),
            loading: None,
            list_error: None,
            editor: None,
            opening: None,
            stale_check: None,
            saving: None,
            confirm_approve: None,
        }
    }
}

impl TemplatesPage {
    pub fn reload(&mut self, rt: &Runtime) {
        self.loading = Some(rt.spawn(async { Ok(list_maps().await?.0) }));
    }

    /// Opens a map; whether the template changed needs a Canva read, so it is checked afterwards.
    pub fn open(&mut self, rt: &Runtime, design_id: &str) {
        let (id, mcp) = (design_id.to_string(), self.mcp.clone());
        self.opening = Some(rt.spawn(async move { get_map(&id, false, &mcp).await }));
        let (id, mcp) = (design_id.to_string(), self.mcp.clone());
        self.stale_check = Some((
            design_id.to_string(),
            rt.spawn(async move { get_map(&id, true, &mcp).await }),
        ));
    }

    fn poll(&mut self, rt: &Runtime, toast: &mut Toast) {
        if let Some(result) = poll_slot(&mut self.loading) {
            match result {
                Ok(rows) => {
                    self.rows = rows;
                    self.list_error = None;
                }
                Err(error) => self.list_error = Some(format!("{error:#}")),
            }
        }
        match poll_slot(&mut self.opening) {
            Some(Ok(view)) => self.editor = Some(MapEditor::new(view)),
            Some(Err(error)) => toast.show(format!("{error:#}")),
            None => {}
        }
        if let Some((id, task)) = &mut self.stale_check {
            if let Some(result) = task.poll() {
                if let (Ok(view), Some(editor)) = (result, &mut self.editor) {
                    if editor.view.map.design_id == *id {
                        editor.view.stale = view.stale;
                    }
                }
                self.stale_check = None;
            }
        }
        match poll_slot(&mut self.proposing) {
            Some(Ok(view)) => {
                self.editor = Some(MapEditor::new(view));
                self.reload(rt);
            }
            Some(Err(error)) => toast.show(format!("{error:#}")),
            None => {}
        }
        if let Some((approve, task)) = &mut self.saving {
            let approve = *approve;
            if let Some(result) = task.poll() {
                self.saving = None;
                match result {
                    Ok(view) => {
                        self.editor = Some(MapEditor::new(view));
                        toast.show(if approve {
                            "Đã duyệt bản đồ. Đơn mới dùng mẫu này sẽ điền theo bản đồ."
                        } else {
                            "Đã lưu nháp."
                        });
                        self.reload(rt);
                    }
                    Err(error) => toast.show(format!("{error:#}")),
                }
            }
        }
    }

    fn save(&mut self, rt: &Runtime, approve: bool) {
        let Some(editor) = &self.editor else { return };
        if self.saving.is_some() {
            return;
        }
        let (id, input, mcp) = (
            editor.view.map.design_id.clone(),
            editor.save_input(approve),
            self.mcp.clone(),
        );
        self.saving = Some((
            approve,
            rt.spawn(async move { save_map(&id, &input, &mcp).await }),
        ));
    }

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env<'_>) {
        self.poll(env.rt, env.toast);
        theme::heading(
            ui,
            "Quản lý mẫu",
            "Mỗi mẫu chỉ cần duyệt một lần: AI đề xuất ô nào là tên, ngày, địa điểm; bạn sửa rồi bấm Duyệt. Các đơn sau điền đúng theo bản đồ đã duyệt.",
        );
        sharing_note(ui);
        theme::card(ui, |ui| self.propose_card(ui, env));
        ui.add_space(theme::CARD_GAP);
        theme::card(ui, |ui| self.list_card(ui, env));
        ui.add_space(theme::CARD_GAP);
        if self.opening.is_some() {
            theme::spinner_text(ui, "Đang mở bản đồ…");
        }
        if self.editor.is_some() {
            theme::card(ui, |ui| self.editor_card(ui, env));
        }
        self.confirm(ui.ctx(), env.rt);
    }

    fn propose_card(&mut self, ui: &mut Ui, env: &mut Env<'_>) {
        theme::card_head(ui, None, "Thêm mẫu hoặc lập lại bản đồ", |_| {});
        theme::field_label(ui, "Link template Canva");
        ui.horizontal(|ui| {
            let busy = self.proposing.is_some();
            ui.add(
                egui::TextEdit::singleline(&mut self.link)
                    .hint_text("https://www.canva.com/design/…/edit")
                    .margin(theme::INPUT_MARGIN)
                    .desired_width(ui.available_width() - 190.0),
            );
            if theme::primary_button(
                ui,
                if busy {
                    "AI đang đọc mẫu…"
                } else {
                    "AI đề xuất"
                },
                !busy,
            )
            .clicked()
            {
                let link = self.link.trim().to_string();
                if link.is_empty() {
                    env.toast.show("Dán link template trước.");
                } else {
                    let mcp = self.mcp.clone();
                    self.proposing =
                        Some(env.rt.spawn(async move { propose_map(&link, &mcp).await }));
                }
            }
        });
        if self.proposing.is_some() {
            theme::spinner_text(ui, "AI đọc mọi ô chữ của mẫu, mất khoảng 30–60 giây.");
        } else {
            theme::hint(ui, "AI đọc mọi ô chữ của mẫu, mất khoảng 30–60 giây.");
        }
    }

    fn list_card(&mut self, ui: &mut Ui, env: &mut Env<'_>) {
        let approved = self
            .rows
            .iter()
            .filter(|t| t.status == TemplateMapStatus::Approved)
            .count();
        let count = format!("{approved}/{} đã duyệt", self.rows.len());
        theme::card_head(ui, None, "Các mẫu đã có bản đồ", |ui| {
            theme::chip(ui, &count, Tone::Muted);
        });
        if self.loading.is_some() && self.rows.is_empty() {
            theme::spinner_text(ui, "Đang tải danh sách mẫu…");
        }
        if let Some(error) = &self.list_error {
            theme::error_text(ui, error);
        }
        if self.rows.is_empty() && self.loading.is_none() && self.list_error.is_none() {
            theme::empty_state(
                ui,
                "Chưa có mẫu nào. Dán link template ở trên rồi bấm \"AI đề xuất\".",
            );
        }
        let mut open = None;
        for (i, t) in self.rows.iter().enumerate() {
            let row = ui.id().with(("template-row", &t.design_id));
            anim::enter(ui, row, 0.035 * i.min(8) as f32, |ui| {
                let background = ui.painter().add(egui::Shape::Noop);
                let rect = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 180.0).max(200.0));
                                ui.label(RichText::new(&t.title).medium().color(theme::TEXT));
                                ui.label(
                                    RichText::new(format!(
                                        "{} ô điền theo khuôn · {} ô chữ · {}",
                                        t.fill_count, t.box_count, t.design_id
                                    ))
                                    .size(12.0)
                                    .color(theme::MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::small_ghost(ui, "Mở", true).clicked() {
                                    open = Some(t.design_id.clone());
                                }
                                status_chip(ui, t.status);
                            });
                        });
                    })
                    .response
                    .rect;
                // The row under the pointer is softly highlighted.
                let hover = anim::tween_bool(ui.ctx(), row.with("hover"), ui.rect_contains_pointer(rect), anim::FAST);
                ui.painter().set(
                    background,
                    egui::Shape::rect_filled(
                        rect,
                        egui::CornerRadius::same(theme::R_CONTROL),
                        theme::SURFACE_2.gamma_multiply(hover),
                    ),
                );
            });
            if i + 1 < self.rows.len() {
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    ui.cursor().top() - ui.spacing().item_spacing.y / 2.0,
                    egui::Stroke::new(1.0, theme::LINE),
                );
            }
        }
        if let Some(id) = open {
            self.open(env.rt, &id);
        }
    }

    fn editor_card(&mut self, ui: &mut Ui, env: &mut Env<'_>) {
        let saving = self.saving.as_ref().map(|(approve, _)| *approve);
        let Some(editor) = &mut self.editor else {
            return;
        };
        let (title, status) = (editor.view.map.title.clone(), editor.view.map.status);
        theme::card_head(ui, None, &title, |ui| status_chip(ui, status));
        if self.stale_check.is_some() {
            theme::spinner_text(ui, "Đang kiểm tra mẫu trong Canva có thay đổi không…");
        }
        editor.ui(ui);
        let unchecked = editor.unchecked_count();
        let mut action = None;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let approve_label = if saving == Some(true) {
                    "Đang kiểm tra mẫu…"
                } else {
                    "Duyệt bản đồ"
                };
                if theme::primary_button(ui, approve_label, saving.is_none()).clicked() {
                    action = Some(true);
                }
                let save_label = if saving == Some(false) {
                    "Đang lưu…"
                } else {
                    "Lưu nháp"
                };
                if theme::ghost_button(ui, save_label, saving.is_none()).clicked() {
                    action = Some(false);
                }
            });
        });
        match action {
            Some(true) if unchecked > 0 => self.confirm_approve = Some(unchecked),
            Some(approve) => self.save(env.rt, approve),
            None => {}
        }
    }

    fn confirm(&mut self, ctx: &egui::Context, rt: &Runtime) {
        let Some(n) = self.confirm_approve else {
            return;
        };
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::new("confirm-approve")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(format!(
                "Còn {n} ô chưa dựng lại được chữ mẫu (đánh dấu △/✗). Vẫn duyệt bản đồ?"
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, "Vẫn duyệt", true).clicked() {
                    choice = Some(true);
                }
                if theme::ghost_button(ui, "Huỷ", true).clicked() {
                    choice = Some(false);
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some(false);
        }
        if let Some(approve) = choice {
            self.confirm_approve = None;
            if approve {
                self.save(rt, true);
            }
        }
    }
}

fn sharing_note(ui: &mut Ui) {
    match sharing_status() {
        SharingStatus::Shared => theme::note(ui, Tone::Ok, "Mẫu dùng chung: Bật", |ui| {
            ui.label("Bản đồ đã duyệt được chia sẻ qua Cloudflare KV cho mọi máy dùng app.");
        }),
        SharingStatus::LocalOnly => theme::note(
            ui,
            Tone::Warn,
            "Mẫu dùng chung: Chỉ trên máy này",
            |ui| {
                ui.label("Chưa có Cloudflare KV token khi đóng gói app, nên bản đồ chỉ lưu trên máy này.");
            },
        ),
        SharingStatus::Error(message) => theme::note(
            ui,
            Tone::Bad,
            "Mẫu dùng chung: lỗi kết nối Cloudflare KV",
            |ui| {
                ui.label(format!(
                    "Đang dùng bản lưu trên máy này. Chi tiết: {message}"
                ));
            },
        ),
    }
}
