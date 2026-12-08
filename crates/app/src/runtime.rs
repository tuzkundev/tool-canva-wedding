//! One multi-thread tokio runtime for the whole app, and the plumbing between async work and the UI:
//! a [`Task`] delivers one result through a oneshot channel; a [`Job`] also streams workflow
//! [`Progress`] events. The UI polls both every frame; nothing here blocks the UI thread.
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::anyhow;
use tokio::sync::{mpsc, oneshot};
use wedding_core::orders::progress::{Progress, ProgressTx, StepDef, StepState};

pub struct Runtime {
    rt: tokio::runtime::Runtime,
    ctx: egui::Context,
    in_flight: Arc<AtomicUsize>,
}

/// Counts a spawned future as in flight until it finishes or is aborted.
struct InFlight(Arc<AtomicUsize>);

impl InFlight {
    fn new(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter.clone())
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Runtime {
    pub fn new(ctx: egui::Context) -> std::io::Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("wedding-worker")
            .build()?;
        Ok(Self {
            rt,
            ctx,
            in_flight: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// Runs `future` on the runtime; the UI is repainted as soon as it finishes.
    pub fn spawn<T, F>(&self, future: F) -> Task<T>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let (tx, rx) = oneshot::channel();
        let guard = InFlight::new(&self.in_flight);
        let ctx = self.ctx.clone();
        let handle = self.rt.spawn(async move {
            let _guard = guard;
            let _ = tx.send(future.await);
            ctx.request_repaint();
        });
        Task {
            rx,
            abort: handle.abort_handle(),
            _cancel: None,
        }
    }

    /// Runs a future that the compiler cannot prove `Send` (the order workflows: their stream
    /// combinators hit rustc's higher-ranked lifetime limitation, rust-lang/rust#102211). It is
    /// built and driven on a blocking-pool thread with `Handle::block_on`, which needs no `Send`;
    /// dropping the [`Task`] still cancels it through a oneshot signal.
    fn spawn_unsend<T, F, Fut>(&self, start: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = anyhow::Result<T>>,
    {
        let (tx, rx) = oneshot::channel();
        let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
        let guard = InFlight::new(&self.in_flight);
        let ctx = self.ctx.clone();
        let handle = self.rt.handle().clone();
        let task = self.rt.spawn_blocking(move || {
            let _guard = guard;
            let result = handle.block_on(async move {
                tokio::select! {
                    result = start() => Some(result),
                    _ = cancel_rx => None,
                }
            });
            if let Some(result) = result {
                let _ = tx.send(result);
                ctx.request_repaint();
            }
        });
        Task {
            rx,
            abort: task.abort_handle(),
            _cancel: Some(cancel_tx),
        }
    }

    /// Runs fire-and-forget work that reports through logs only.
    pub fn spawn_detached<F>(&self, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let guard = InFlight::new(&self.in_flight);
        self.rt.spawn(async move {
            let _guard = guard;
            future.await;
        });
    }

    /// Runs a blocking closure (image decoding) on tokio's blocking pool.
    pub fn spawn_blocking<T, F>(&self, work: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce() -> anyhow::Result<T> + Send + 'static,
    {
        self.spawn(async move {
            tokio::task::spawn_blocking(work)
                .await
                .map_err(|e| anyhow!("Tác vụ nền bị gián đoạn: {e}"))?
        })
    }

    /// Runs a workflow that reports progress for the steps `defs` (shown as pending right away).
    pub fn spawn_job<T, F, Fut>(&self, defs: &[StepDef], start: F) -> Job<T>
    where
        T: Send + 'static,
        F: FnOnce(ProgressTx) -> Fut + Send + 'static,
        Fut: Future<Output = anyhow::Result<T>>,
    {
        let (tx, progress) = mpsc::unbounded_channel();
        let task = self.spawn_unsend(move || start(tx));
        let steps = defs
            .iter()
            .map(|(key, label)| StepRow {
                key,
                label: label.to_string(),
                state: StepState::Pending,
                detail: None,
            })
            .collect();
        Job {
            task,
            progress,
            steps,
            started: Instant::now(),
        }
    }

    /// Whether any spawned work is still running (the UI then repaints periodically).
    pub fn is_busy(&self) -> bool {
        self.in_flight.load(Ordering::SeqCst) > 0
    }
}

/// The pending result of a spawned future. Dropping it aborts the future, so stale work (an
/// outdated template check, a closed tab) never reports back.
pub struct Task<T> {
    rx: oneshot::Receiver<anyhow::Result<T>>,
    abort: tokio::task::AbortHandle,
    /// Dropped with the task: tells a blocking-pool future to stop.
    _cancel: Option<oneshot::Sender<()>>,
}

impl<T> Task<T> {
    /// `None` while running, then the result once (later calls report an interruption).
    pub fn poll(&mut self) -> Option<anyhow::Result<T>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => {
                Some(Err(anyhow!("Tác vụ bị dừng bất thường. Hãy thử lại.")))
            }
        }
    }
}

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

/// Polls an optional task and clears it once it finished.
pub fn poll_slot<T>(slot: &mut Option<Task<T>>) -> Option<anyhow::Result<T>> {
    let result = slot.as_mut()?.poll()?;
    *slot = None;
    Some(result)
}

#[derive(Debug, Clone)]
pub struct StepRow {
    pub key: &'static str,
    pub label: String,
    pub state: StepState,
    pub detail: Option<String>,
}

/// A running workflow: its result plus the live state of every step.
pub struct Job<T> {
    task: Task<T>,
    progress: mpsc::UnboundedReceiver<Progress>,
    pub steps: Vec<StepRow>,
    pub started: Instant,
}

impl<T> Job<T> {
    /// Applies queued progress events, then returns the result once the workflow finished.
    pub fn poll(&mut self) -> Option<anyhow::Result<T>> {
        while let Ok(p) = self.progress.try_recv() {
            match self.steps.iter_mut().find(|s| s.key == p.key) {
                Some(row) => {
                    row.state = p.state;
                    row.detail = p.detail;
                }
                None => self.steps.push(StepRow {
                    key: p.key,
                    label: p.label,
                    state: p.state,
                    detail: p.detail,
                }),
            }
        }
        self.task.poll()
    }

    /// The step currently running or waiting, if any.
    pub fn current(&self) -> Option<&StepRow> {
        self.steps
            .iter()
            .rev()
            .find(|s| matches!(s.state, StepState::Running | StepState::Waiting { .. }))
    }
}
