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
//!
//! Nothing is ever filled into Canva automatically.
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
