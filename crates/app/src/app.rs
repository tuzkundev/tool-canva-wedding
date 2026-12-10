//! The app window: top bar, order tabs (many can run at once) and the Quản lý mẫu page.
use std::time::Duration;

use egui::RichText;

use crate::demo::Demo;
use crate::notify;
use crate::order_tab::{Milestone, OrderTab, Step};
use crate::runtime::Runtime;
use crate::theme;
use crate::ui::tabs::{self, TabAction};
use crate::ui::templates_page::TemplatesPage;
use crate::ui::thumbnails::Thumbnails;
use crate::ui::top_bar::{Page, TopBar};
use crate::ui::{Env, Toast, file_drop};

const RUNNING_REPAINT: Duration = Duration::from_millis(100);

pub struct App {
    rt: Runtime,
    tabs: Vec<OrderTab>,
    active: usize,
    next_id: u64,
    next_number: usize,
    page: Page,
    shown_page: Option<Page>,
    top_bar: TopBar,
    templates: TemplatesPage,
    thumbs: Thumbnails,
    toast: Toast,
    confirm_close: Option<u64>,
    open_template: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> std::io::Result<Self> {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx);
        let rt = Runtime::new(cc.egui_ctx.clone())?;
        // Orders older than the retention period are removed once per start, like the web server did.
        rt.spawn_detached(async {
            match wedding_core::orders::store::cleanup_old_orders().await {
                Ok(n) if n > 0 => eprintln!("[orders] Đã xoá {n} đơn cũ."),
                Ok(_) => {}
                Err(error) => eprintln!("[orders] Không dọn được đơn cũ: {error:#}"),
            }
        });
        let mut app = Self {
            rt,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            next_number: 1,
            page: Page::Orders,
            shown_page: None,
            top_bar: TopBar::default(),
            templates: TemplatesPage::default(),
            thumbs: Thumbnails::default(),
            toast: Toast::default(),
            confirm_close: None,
            open_template: None,
        };
        app.new_tab();
        let demo = Demo::from_env();
        for _ in 1..demo.tabs {
            app.new_tab();
        }
        app.active = 0;
        for tab in &mut app.tabs {
            demo.prefill(tab, &app.rt);
        }
        if demo.templates_page {
            app.page = Page::Templates;
        }
        Ok(app)
    }

    fn new_tab(&mut self) {
        self.tabs
            .push(OrderTab::new(self.next_id, self.next_number));
        self.next_id += 1;
        self.next_number += 1;
        self.active = self.tabs.len() - 1;
    }

    fn close_tab(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.tabs.remove(i); // dropping the tab aborts its running work
        if self.tabs.is_empty() {
            self.new_tab();
        }
        if self.active >= self.tabs.len() || self.active > i {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
    }

    /// Polls every tab; notifies at milestones and marks tabs the user is not looking at.
    fn poll_tabs(&mut self) -> Option<Duration> {
        let mut next = None;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let (milestone, debounce) = tab.poll(&self.rt);
            next = match (next, debounce) {
                (Some(a), Some(b)) => Some(std::cmp::min(a, b)),
                (a, b) => a.or(b),
            };
            let Some(milestone) = milestone else { continue };
            let name = tab.title();
            match &milestone {
                Milestone::Analyzed => notify::analysis_done(&name),
                Milestone::Filled(link) => notify::fill_done(&name, link.as_deref()),
                Milestone::Failed(message) => notify::failed(&name, message),
            }
            if i != self.active || self.page != Page::Orders {
                tab.attention = true;
            }
        }
        if self.page == Page::Orders {
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.attention = false;
            }
        }
        next
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let Some((files, pos)) = file_drop::take_dropped(ctx) else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if self.page != Page::Orders || tab.step != Step::Input || tab.is_busy() {
            self.toast
                .show("Thả ảnh hoặc file PDF vào bước 1 của một đơn.");
            return;
        }
        // A dropped PDF is the customer's form, wherever it lands on step 1.
        let (pdfs, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| crate::ui::pdf_form::is_pdf(f));
        if !pdfs.is_empty() {
            tab.input.pdf.start(&self.rt, pdfs);
        }
        if files.is_empty() {
            return;
        }
        let into_card = pos.is_some_and(|p| tab.input.zones.card.is_some_and(|r| r.contains(p)));
        if into_card {
            tab.input.card.start(&self.rt, files);
        } else {
            tab.input.add_photos(files);
        }
    }

    fn orders_page(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("tab-strip")
            .frame(panel_frame(theme::BG, 8))
            .show(ctx, |ui| match tabs::strip(ui, &self.tabs, self.active) {
                Some(TabAction::Select(i)) => self.active = i,
                Some(TabAction::New) => self.new_tab(),
                Some(TabAction::Close(i)) => {
                    let tab = &self.tabs[i];
                    if tab.is_busy() {
                        self.confirm_close = Some(tab.id)
                    } else {
                        self.close_tab(tab.id)
                    }
                }
                None => {}
            });
        let drop_hover = file_drop::hovering(ctx);
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        egui::TopBottomPanel::bottom("action-bar")
            .frame(panel_frame(theme::SURFACE, 10).stroke(egui::Stroke::new(1.0, theme::LINE)))
            .exact_height(60.0)
            .show(ctx, |ui| tabs::action_bar(ui, tab, &self.rt));
        egui::SidePanel::left("stepper")
            .exact_width(230.0)
            .resizable(false)
            .frame(panel_frame(theme::BG, 12))
            .show(ctx, |ui| tabs::stepper(ui, tab.step));
        egui::CentralPanel::default()
            .frame(panel_frame(theme::BG, 20))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("tab-body", tab.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(1000.0);
                        let mut env = Env {
                            rt: &self.rt,
                            thumbs: &mut self.thumbs,
                            toast: &mut self.toast,
                            open_template: &mut self.open_template,
                        };
                        // Files dragged over the window: the hovered panel is highlighted (pointer read from macOS).
                        let hover = drop_hover.map(|p| p.unwrap_or(egui::Pos2::new(-1.0, -1.0)));
                        tabs::content(ui, tab, &mut env, hover);
                    });
            });
    }

    fn confirm_close_modal(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_close else { return };
        let name = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(OrderTab::title)
            .unwrap_or_default();
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::new("confirm-close")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(RichText::new(format!("Đóng \"{name}\"?")).strong());
            ui.label("Đơn này đang chạy. Đóng tab sẽ dừng việc đang làm và bỏ kết quả.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, "Đóng tab", true).clicked() {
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
        if let Some(close) = choice {
            self.confirm_close = None;
            if close {
                self.close_tab(id);
            }
        }
    }
}

fn panel_frame(fill: egui::Color32, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(margin.saturating_add(8), margin))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let debounce = self.poll_tabs();
        self.handle_dropped_files(ctx);
        if let Some(design_id) = self.open_template.take() {
            self.page = Page::Templates;
            self.templates.open(&self.rt, &design_id);
        }
        egui::TopBottomPanel::top("top-bar")
            .frame(panel_frame(theme::BG, 10).stroke(egui::Stroke::new(1.0, theme::LINE)))
            .exact_height(56.0)
            .show(ctx, |ui| self.top_bar.ui(ui, &self.rt, &mut self.page));
        if self.page == Page::Templates && self.shown_page != Some(Page::Templates) {
            self.templates.reload(&self.rt);
        }
        self.shown_page = Some(self.page);
        match self.page {
            Page::Orders => self.orders_page(ctx),
            Page::Templates => {
                egui::CentralPanel::default()
                    .frame(panel_frame(theme::BG, 20))
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("templates-page")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(1000.0);
                                let mut env = Env {
                                    rt: &self.rt,
                                    thumbs: &mut self.thumbs,
                                    toast: &mut self.toast,
                                    open_template: &mut self.open_template,
                                };
                                self.templates.ui(ui, &mut env);
                            });
                    });
            }
        }
        self.confirm_close_modal(ctx);
        self.toast.ui(ctx);
        if self.rt.is_busy() || file_drop::hovering(ctx).is_some() {
            ctx.request_repaint_after(RUNNING_REPAINT);
        }
        if let Some(wait) = debounce {
            ctx.request_repaint_after(wait);
        }
    }
}
