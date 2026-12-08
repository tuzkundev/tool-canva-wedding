//! Progress events of the order workflow: one [`Progress`] per step state change, sent through an
//! unbounded channel the UI drains. A closed channel (UI tab gone) is ignored: the work still finishes.
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::ai::gemini::{self, GeminiWait, WaitObserver};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Running,
    /// Waiting for a Gemini turn: `0` = queued behind other requests, otherwise a rate-limit back-off.
    Waiting { seconds: u64 },
    Done { millis: u64 },
    Skipped,
    Failed(String),
}

impl StepState {
    pub fn is_finished(&self) -> bool {
        matches!(self, StepState::Done { .. } | StepState::Skipped | StepState::Failed(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub key: &'static str,
    pub label: String,
    pub state: StepState,
    /// e.g. "18/40", "12 ô chữ, 5 ô ảnh".
    pub detail: Option<String>,
}

pub type ProgressTx = tokio::sync::mpsc::UnboundedSender<Progress>;

/// One step of the step list, as (key, label).
pub type StepDef = (&'static str, &'static str);

pub mod steps {
    use super::StepDef;

    pub const READ_TEMPLATE: StepDef = ("read_template", "Đọc template");
    pub const LOAD_FORM: StepDef = ("load_form", "Tải nội dung form");
    pub const DRIVE_PHOTOS: StepDef = ("drive_photos", "Tải ảnh Google Drive");
    pub const PREPARE_PHOTOS: StepDef = ("prepare_photos", "Chuẩn bị ảnh");
    pub const READ_CONTENT: StepDef = ("read_content", "Đọc nội dung");
    pub const CLASSIFY_PHOTOS: StepDef = ("classify_photos", "Phân loại ảnh");
    pub const DETECT_TEMPLATE_PHOTOS: StepDef = ("detect_template_photos", "Nhận diện ảnh mẫu");
    pub const MEASURE_TEMPLATE_TONES: StepDef = ("measure_template_tones", "Đo tone ảnh mẫu");
    pub const ASSIGN_PHOTOS: StepDef = ("assign_photos", "Xếp ảnh vào ô");
    pub const UPLOAD_PHOTOS: StepDef = ("upload_photos", "Tải ảnh lên Canva");
    pub const CREATE_DESIGNS: StepDef = ("create_designs", "Tạo thiệp");
    pub const CHECK_TEXT: StepDef = ("check_text", "Kiểm tra chữ");

    /// Steps of `analyze_order`, in display order.
    pub const ANALYZE: [StepDef; 9] = [
        READ_TEMPLATE,
        LOAD_FORM,
        DRIVE_PHOTOS,
        PREPARE_PHOTOS,
        READ_CONTENT,
        CLASSIFY_PHOTOS,
        DETECT_TEMPLATE_PHOTOS,
        MEASURE_TEMPLATE_TONES,
        ASSIGN_PHOTOS,
    ];
    /// Steps of `fill_order`, in display order.
    pub const FILL: [StepDef; 3] = [UPLOAD_PHOTOS, CREATE_DESIGNS, CHECK_TEXT];
}

#[derive(Debug)]
struct StepInner {
    state: StepState,
    detail: Option<String>,
    started: Option<Instant>,
}

/// Reports the state of one step. Cheap to clone; clones share the step's state, so a step can be
/// updated from concurrent tasks (e.g. a "n/N" counter) and from Gemini wait observers.
#[derive(Debug, Clone)]
pub struct StepTracker {
    tx: ProgressTx,
    key: &'static str,
    label: &'static str,
    inner: Arc<Mutex<StepInner>>,
}

impl StepTracker {
    /// A step that starts in `Pending` (announced right away).
    pub fn new(tx: &ProgressTx, (key, label): StepDef) -> Self {
        let step = Self { tx: tx.clone(), key, label, inner: Arc::new(Mutex::new(StepInner { state: StepState::Pending, detail: None, started: None })) };
        step.emit(&step.lock());
        step
    }

    /// Announces every step of a workflow as `Pending`, in order, and returns their trackers.
    pub fn plan<const N: usize>(tx: &ProgressTx, defs: [StepDef; N]) -> [StepTracker; N] {
        defs.map(|def| StepTracker::new(tx, def))
    }

    pub fn key(&self) -> &'static str {
        self.key
    }

    pub fn state(&self) -> StepState {
        self.lock().state.clone()
    }

    fn lock(&self) -> MutexGuard<'_, StepInner> {
        // A panic while holding this lock cannot leave the state inconsistent (plain field writes).
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn emit(&self, inner: &StepInner) {
        let _ = self.tx.send(Progress { key: self.key, label: self.label.to_string(), state: inner.state.clone(), detail: inner.detail.clone() });
    }

    fn update(&self, change: impl FnOnce(&mut StepInner)) {
        let mut inner = self.lock();
        if inner.state.is_finished() {
            return; // a finished step never changes again (e.g. a late counter tick)
        }
        let before = (inner.state.clone(), inner.detail.clone());
        change(&mut inner);
        if before != (inner.state.clone(), inner.detail.clone()) {
            self.emit(&inner);
        }
    }

    pub fn start(&self) {
        self.update(|s| {
            s.state = StepState::Running;
            s.started.get_or_insert_with(Instant::now);
        });
    }

    /// Sets the detail text (keeps the state; starts the step when it is still pending).
    pub fn detail(&self, detail: impl Into<String>) {
        let detail = detail.into();
        self.update(|s| {
            if s.state == StepState::Pending {
                s.state = StepState::Running;
                s.started.get_or_insert_with(Instant::now);
            }
            s.detail = Some(detail);
        });
    }

    /// Reports "n/N" progress.
    pub fn count(&self, n: usize, total: usize) {
        self.detail(format!("{n}/{total}"));
    }

    pub fn waiting(&self, seconds: u64) {
        self.update(|s| {
            s.started.get_or_insert_with(Instant::now);
            s.state = StepState::Waiting { seconds };
        });
    }

    fn resumed(&self) {
        self.update(|s| {
            if matches!(s.state, StepState::Waiting { .. }) {
                s.state = StepState::Running;
            }
        });
    }

    pub fn done(&self) {
        self.update(|s| {
            let millis = s.started.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
            s.state = StepState::Done { millis };
        });
    }

    pub fn done_with(&self, detail: impl Into<String>) {
        let detail = detail.into();
        self.update(|s| {
            let millis = s.started.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
            s.state = StepState::Done { millis };
            s.detail = Some(detail);
        });
    }

    pub fn skip(&self) {
        self.update(|s| s.state = StepState::Skipped);
    }

    pub fn fail(&self, message: impl Into<String>) {
        let message = message.into();
        self.update(|s| s.state = StepState::Failed(message));
    }

    /// Observer that shows Gemini waits on this step.
    pub fn wait_observer(&self) -> WaitObserver {
        let step = self.clone();
        Arc::new(move |event| match event {
            GeminiWait::Waiting(seconds) => step.waiting(seconds),
            GeminiWait::Resumed => step.resumed(),
        })
    }

    /// Runs `future` as this step: Running, Gemini waits shown as Waiting, then Done or Failed.
    pub async fn run<T, F>(&self, future: F) -> anyhow::Result<T>
    where
        F: Future<Output = anyhow::Result<T>>,
    {
        self.start();
        match gemini::observe_waits(self.wait_observer(), future).await {
            Ok(value) => {
                self.done();
                Ok(value)
            }
            Err(error) => {
                self.fail(format!("{error:#}"));
                Err(error)
            }
        }
    }
}
