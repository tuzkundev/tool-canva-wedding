//! Optional start-up pre-fill for demos and automated UI checks, read from environment variables
//! (all unset in normal use):
//! - `WEDDING_DEMO_LINK`: template link put into step 1 of every opening tab.
//! - `WEDDING_DEMO_CONTENT`: customer content for step 1 (`@/path/file.txt` reads a file).
//! - `WEDDING_DEMO_PHOTOS`: photo files for step 1, separated by `:`.
//! - `WEDDING_DEMO_SIDES`: invitations to tick, e.g. `trai`, `gai` or `trai,gai`; also scrolls the choice into view.
//! - `WEDDING_DEMO_PDF`: a PDF form read into the content box, as if dropped on step 1.
//! - `WEDDING_DEMO_TABS`: number of tabs to open (1–6, default 1).
//! - `WEDDING_DEMO_START=1`: start the analysis of every pre-filled tab right away.
//! - `WEDDING_DEMO_PAGE=templates`: open on Quản lý mẫu.
//! - `WEDDING_DEMO_RESULT=<seconds>`: after that many seconds (`0` = at once) the first tab shows the
//!   result screen and its celebration with a made-up result. Nothing is sent to Canva and the
//!   links on that screen are placeholders.
//! - `WEDDING_DEMO_SWITCH_TAB=<seconds>`: after that many seconds the last tab becomes the active one.
//! - `WEDDING_DEMO_REVEAL=photos`: when a tab reaches the review step, scroll to its photo card.
//! - `WEDDING_DEMO_SIZE=<width>x<height>`: size of the window at start (e.g. `960x640`).
//! - `WEDDING_DEMO_ANIMATE=1`: keep ambient motion running while the window is not focused (for
//!   screenshots taken from a terminal).
//!
//! Nothing is ever filled into Canva automatically.
use std::time::Duration;

use wedding_core::ai::extract_content::CopySide;
use wedding_core::orders::workflow::{FillResult, FilledDesign};

use crate::order_tab::OrderTab;
use crate::runtime::Runtime;

pub struct Demo {
    link: Option<String>,
    content: Option<String>,
    photos: Vec<std::path::PathBuf>,
    pdf: Option<std::path::PathBuf>,
    sides: Option<String>,
    start: bool,
    pub tabs: usize,
    pub templates_page: bool,
    pub animate: bool,
    reveal_photos: bool,
    result_after: Option<f64>,
    switch_tab_after: Option<f64>,
}

/// The window size asked for with `WEDDING_DEMO_SIZE`, if any.
pub fn window_size() -> Option<[f32; 2]> {
    let value = var("WEDDING_DEMO_SIZE")?;
    let (width, height) = value.trim().split_once('x')?;
    let size = [width.parse::<f32>().ok()?, height.parse::<f32>().ok()?];
    size.iter().all(|v| v.is_finite() && *v >= 200.0).then_some(size)
}

fn seconds(name: &str) -> Option<f64> {
    var(name)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
}

/// The made-up result of `WEDDING_DEMO_RESULT`: two invitations with placeholder links.
fn sample_result() -> FillResult {
    let design = |side, label: &str, id: &str| FilledDesign {
        side,
        label: label.to_string(),
        missing: Vec::new(),
        edit_url: Some(format!("https://www.canva.com/design/{id}/edit")),
        url: None,
    };
    FillResult {
        designs: vec![
            design(CopySide::NhaGai, "Thiệp nhà gái", "DEMO-NHA-GAI"),
            design(CopySide::NhaTrai, "Thiệp nhà trai", "DEMO-NHA-TRAI"),
        ],
        content_checks: vec!["Khách chưa gửi giờ đón khách của tiệc nhà trai.".to_string()],
        unmatched: vec!["Lời cảm ơn cuối thiệp".to_string()],
        empty_slots: Vec::new(),
        tone_mismatch: Vec::new(),
        text_issues: Vec::new(),
        unused_photos: Vec::new(),
        warnings: Vec::new(),
    }
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl Demo {
    pub fn from_env() -> Self {
        let content = var("WEDDING_DEMO_CONTENT").and_then(|c| match c.strip_prefix('@') {
            Some(path) => std::fs::read_to_string(path)
                .map_err(|e| eprintln!("[demo] Không đọc được {path}: {e}"))
                .ok(),
            None => Some(c),
        });
        Self {
            link: var("WEDDING_DEMO_LINK"),
            content,
            photos: var("WEDDING_DEMO_PHOTOS")
                .map(|p| p.split(':').map(std::path::PathBuf::from).collect())
                .unwrap_or_default(),
            pdf: var("WEDDING_DEMO_PDF").map(std::path::PathBuf::from),
            sides: var("WEDDING_DEMO_SIDES"),
            start: var("WEDDING_DEMO_START").as_deref() == Some("1"),
            tabs: var("WEDDING_DEMO_TABS")
                .and_then(|n| n.parse().ok())
                .unwrap_or(1)
                .clamp(1, 6),
            templates_page: var("WEDDING_DEMO_PAGE").as_deref() == Some("templates"),
            animate: var("WEDDING_DEMO_ANIMATE").as_deref() == Some("1"),
            reveal_photos: var("WEDDING_DEMO_REVEAL").as_deref() == Some("photos"),
            result_after: seconds("WEDDING_DEMO_RESULT"),
            switch_tab_after: seconds("WEDDING_DEMO_SWITCH_TAB"),
        }
    }

    /// Runs the timed hooks once their delay has passed; does nothing when none is set.
    pub fn tick(&mut self, ctx: &egui::Context, tabs: &mut [OrderTab], active: &mut usize) {
        let now = ctx.input(|i| i.time);
        let due = |after: &mut Option<f64>| match *after {
            Some(at) if now >= at => {
                *after = None;
                true
            }
            Some(at) => {
                ctx.request_repaint_after(Duration::from_secs_f64(at - now));
                false
            }
            None => false,
        };
        if self.reveal_photos {
            if let Some(review) = tabs.iter_mut().find_map(|t| t.review.as_mut()) {
                review.reveal_photos = true;
                self.reveal_photos = false;
            }
        }
        if due(&mut self.result_after) {
            if let Some(tab) = tabs.first_mut() {
                eprintln!("[demo] Hiện màn hình kết quả mẫu");
                tab.show_result(sample_result());
            }
        }
        if due(&mut self.switch_tab_after) {
            eprintln!("[demo] Chuyển sang tab cuối");
            *active = tabs.len().saturating_sub(1);
        }
    }

    pub fn prefill(&self, tab: &mut OrderTab, rt: &Runtime) {
        if let Some(link) = &self.link {
            tab.input.link = link.clone();
            tab.input.check_now(rt, &tab.mcp);
        }
        if let Some(content) = &self.content {
            tab.input.content = content.clone();
        }
        tab.input.add_photos(self.photos.clone());
        if let Some(sides) = &self.sides {
            tab.input.groom_family = sides.contains("trai");
            tab.input.bride_family = sides.contains("gai");
            tab.input.reveal_choice = true;
        }
        if let Some(pdf) = &self.pdf {
            tab.input.pdf.start(rt, vec![pdf.clone()]);
        }
        if self.start && (self.link.is_some() || self.content.is_some()) {
            eprintln!("[demo] Bắt đầu phân tích {}", tab.title());
            tab.start_analyze(rt);
        }
    }
}
