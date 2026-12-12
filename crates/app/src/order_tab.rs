//! One order in its own tab: the 3-step wizard state, its running workflow and milestone detection.
use std::sync::Arc;
use std::time::Duration;

use wedding_core::canva::mcp::McpSession;
use wedding_core::orders::progress::steps;
use wedding_core::orders::workflow::{
    AnalyzeInput, FillResult, OrderReview, analyze_order, fill_order,
};

use crate::confetti::Celebration;
use crate::runtime::{Job, Runtime, StepRow};
use crate::ui::order_input::OrderInput;
use crate::ui::review::ReviewState;
use crate::ui::step_list;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Input,
    Review,
    Result,
}

impl Step {
    pub fn number(self) -> u8 {
        match self {
            Step::Input => 1,
            Step::Review => 2,
            Step::Result => 3,
        }
    }

    pub fn primary_label(self) -> &'static str {
        match self {
            Step::Input => "Đọc nội dung & chọn ảnh",
            Step::Review => "Điền vào Canva",
            Step::Result => "Làm đơn mới",
        }
    }
}

pub const ANALYZE_BUSY: &str = "Đang đọc template, nội dung và chọn ảnh (thường 30–90 giây)";
pub const FILL_BUSY: &str = "Đang tải ảnh lên Canva và tạo thiệp (khoảng 1–3 phút)";

pub enum Running {
    Analyze(Job<OrderReview>),
    Fill(Job<FillResult>),
}

impl Running {
    pub fn title(&self) -> &'static str {
        match self {
            Running::Analyze(_) => ANALYZE_BUSY,
            Running::Fill(_) => FILL_BUSY,
        }
    }

    pub fn steps(&self) -> &[StepRow] {
        match self {
            Running::Analyze(job) => &job.steps,
            Running::Fill(job) => &job.steps,
        }
    }

    pub fn elapsed(&self) -> Duration {
        match self {
            Running::Analyze(job) => job.started.elapsed(),
            Running::Fill(job) => job.started.elapsed(),
        }
    }

    fn current(&self) -> Option<&StepRow> {
        match self {
            Running::Analyze(job) => job.current(),
            Running::Fill(job) => job.current(),
        }
    }
}

enum Done {
    Analyzed(anyhow::Result<OrderReview>, Vec<StepRow>),
    Filled(anyhow::Result<FillResult>, Vec<StepRow>),
}

/// Something worth a notification happened in a tab.
pub enum Milestone {
    Analyzed,
    Filled(Option<String>),
    Failed(String),
}

pub struct OrderTab {
    pub id: u64,
    pub number: usize,
    pub step: Step,
    pub input: OrderInput,
    pub running: Option<Running>,
    /// Steps of the last failed run, kept on screen next to the error.
    pub failed_steps: Option<(&'static str, Vec<StepRow>)>,
    pub error: Option<String>,
    pub review: Option<ReviewState>,
    pub result: Option<FillResult>,
    /// Plays once when the result screen of a finished fill is first shown.
    pub celebration: Option<Celebration>,
    /// Finished something since the user last looked at this tab.
    pub attention: bool,
    pub mcp: Arc<McpSession>,
}

impl OrderTab {
    pub fn new(id: u64, number: usize) -> Self {
        Self {
            id,
            number,
            step: Step::Input,
            input: OrderInput::default(),
            running: None,
            failed_steps: None,
            error: None,
            review: None,
            result: None,
            celebration: None,
            attention: false,
            mcp: Arc::new(McpSession::new()),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// Couple names once known (bride/groom values of the review, else the two name lines the
    /// customer's message starts with), else "Đơn mới N".
    pub fn title(&self) -> String {
        let from_review = self
            .review
            .as_ref()
            .and_then(|r| r.review.copies.first())
            .and_then(|copy| {
                let value = |key: &str| {
                    copy.values
                        .get(key)
                        .map(|v| v.trim().to_string())
                        .filter(|v| !v.is_empty())
                };
                Some(format!(
                    "{} & {}",
                    value("bride_name")?,
                    value("groom_name")?
                ))
            });
        let started =
            self.review.is_some() || self.running.is_some() || self.failed_steps.is_some();
        from_review
            .or_else(|| {
                started
                    .then(|| couple_from_content(&self.input.content))
                    .flatten()
            })
            .unwrap_or_else(|| format!("Đơn mới {}", self.number))
    }

    /// State shown after the tab title.
    pub fn state_label(&self) -> Option<String> {
        if let Some(running) = &self.running {
            return Some(
                running
                    .current()
                    .map(step_list::running_label)
                    .unwrap_or_else(|| "⟳ Đang bắt đầu".to_string()),
            );
        }
        if self.error.is_some() {
            return Some("⚠ Lỗi".to_string());
        }
        match self.step {
            Step::Input => None,
            Step::Review => Some("✓ Chờ xem lại".to_string()),
            Step::Result => Some("✓ Đã điền Canva".to_string()),
        }
    }

    /// Validates step 1 like `analyze()` in app.js, then starts the analysis.
    pub fn start_analyze(&mut self, rt: &Runtime) {
        if self.is_busy() {
            return;
        }
        let message = if self.input.link.trim().is_empty() {
            Some("Hãy dán link template Canva trước.")
        } else if self.input.card.is_busy() {
            Some("Đang đọc ảnh thiệp, đợi xong rồi bấm lại.")
        } else if self.input.pdf.is_busy() {
            Some("Đang đọc form PDF, đợi xong rồi bấm lại.")
        } else if self.input.content.trim().is_empty() && self.input.photos.is_empty() {
            Some("Hãy dán nội dung khách gửi hoặc thêm ảnh.")
        } else {
            None
        };
        if let Some(message) = message {
            self.error = Some(message.to_string());
            return;
        }
        let input = AnalyzeInput {
            design_link: self.input.link.trim().to_string(),
            content: self.input.content.clone(),
            sides: self.input.sides(),
            photo_paths: self.input.photos.clone(),
        };
        let mcp = self.mcp.clone();
        self.error = None;
        self.failed_steps = None;
        self.running = Some(Running::Analyze(
            rt.spawn_job(&steps::ANALYZE, move |tx| async move {
                analyze_order(input, &mcp, &tx).await
            }),
        ));
    }

    pub fn start_fill(&mut self, rt: &Runtime) {
        if self.is_busy() {
            return;
        }
        let Some(review) = &self.review else { return };
        let (order_id, edits) = (review.review.order_id.clone(), review.edits());
        let mcp = self.mcp.clone();
        self.error = None;
        self.failed_steps = None;
        self.running = Some(Running::Fill(
            rt.spawn_job(&steps::FILL, move |tx| async move {
                fill_order(&order_id, edits, &mcp, &tx).await
            }),
        ));
    }

    pub fn back(&mut self) {
        if !self.is_busy() {
            self.step = Step::Input;
            self.error = None;
            self.failed_steps = None;
        }
    }

    /// "Làm đơn mới": clears everything but the template link (like resetOrder).
    pub fn reset(&mut self) {
        self.input.reset_keeping_link();
        self.review = None;
        self.result = None;
        self.celebration = None;
        self.error = None;
        self.failed_steps = None;
        self.step = Step::Input;
    }

    /// Collects finished work; returns a milestone when the running workflow just ended.
    pub fn poll(&mut self, rt: &Runtime) -> (Option<Milestone>, Option<Duration>) {
        let debounce = self.input.poll(rt, &self.mcp);
        let done = match &mut self.running {
            None => None,
            Some(Running::Analyze(job)) => job.poll().map(|r| Done::Analyzed(r, job.steps.clone())),
            Some(Running::Fill(job)) => job.poll().map(|r| Done::Filled(r, job.steps.clone())),
        };
        let milestone = done.map(|done| {
            self.running = None;
            match done {
                Done::Analyzed(Ok(review), _) => {
                    self.review = Some(ReviewState::new(review));
                    self.step = Step::Review;
                    Milestone::Analyzed
                }
                Done::Filled(Ok(result), _) => {
                    let link = result
                        .designs
                        .iter()
                        .find_map(|d| d.edit_url.clone().or_else(|| d.url.clone()));
                    self.show_result(result);
                    Milestone::Filled(link)
                }
                Done::Analyzed(Err(error), rows) => {
                    self.fail("Đọc nội dung & chọn ảnh bị lỗi", rows, error)
                }
                Done::Filled(Err(error), rows) => self.fail("Điền vào Canva bị lỗi", rows, error),
            }
        });
        (milestone, debounce)
    }

    /// Moves to step 3 with `result` and arms the celebration.
    pub fn show_result(&mut self, result: FillResult) {
        self.result = Some(result);
        self.celebration = Some(Celebration::new(self.id));
        self.step = Step::Result;
    }

    fn fail(&mut self, title: &'static str, rows: Vec<StepRow>, error: anyhow::Error) -> Milestone {
        let message = format!("{error:#}");
        self.error = Some(message.clone());
        self.failed_steps = Some((title, rows));
        Milestone::Failed(message)
    }
}

fn looks_like_name(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    (1..=5).contains(&words.len())
        && !line.contains(':')
        && !line.chars().any(|c| c.is_ascii_digit())
        && words
            .iter()
            .all(|w| w.chars().next().is_some_and(char::is_uppercase))
}

/// "Thuý Nga & Trần Dương" when the message starts with two short name lines.
pub fn couple_from_content(content: &str) -> Option<String> {
    let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
    let (first, second) = (lines.next()?, lines.next()?);
    (looks_like_name(first) && looks_like_name(second)).then(|| format!("{first} & {second}"))
}

#[cfg(test)]
mod tests {
    use super::couple_from_content;

    #[test]
    fn couple_names_come_from_the_first_two_name_lines() {
        assert_eq!(
            couple_from_content("Thuý Nga\nTrần Dương\nHôn lễ tổ chức tại …"),
            Some("Thuý Nga & Trần Dương".into())
        );
        assert_eq!(couple_from_content("Cô dâu: Lan\nChú rể: Minh"), None);
        assert_eq!(
            couple_from_content("https://docs.google.com/spreadsheets/d/x"),
            None
        );
        assert_eq!(couple_from_content("Thuý Nga\n10h30 Thứ bảy"), None);
    }
}
