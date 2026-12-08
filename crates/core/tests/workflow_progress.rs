use std::sync::Arc;

use tokio::sync::mpsc;
use wedding_core::ai::gemini::{self, GeminiWait};
use wedding_core::orders::progress::{Progress, StepState, StepTracker, steps};

fn drain(rx: &mut mpsc::UnboundedReceiver<Progress>) -> Vec<Progress> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[test]
fn plan_announces_every_step_as_pending_in_order() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let trackers = StepTracker::plan(&tx, steps::ANALYZE);
    let events = drain(&mut rx);
    assert_eq!(events.len(), 9);
    assert!(events.iter().all(|e| e.state == StepState::Pending && e.detail.is_none()));
    let labels: Vec<&str> = events.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Đọc template",
            "Tải nội dung form",
            "Tải ảnh Google Drive",
            "Chuẩn bị ảnh",
            "Đọc nội dung",
            "Phân loại ảnh",
            "Nhận diện ảnh mẫu",
            "Đo tone ảnh mẫu",
            "Xếp ảnh vào ô"
        ]
    );
    assert_eq!(trackers[3].key(), "prepare_photos");
    let fill: Vec<&str> = steps::FILL.iter().map(|(_, l)| *l).collect();
    assert_eq!(fill, ["Tải ảnh lên Canva", "Tạo thiệp", "Kiểm tra chữ"]);
}

#[test]
fn counts_waits_and_finishes_a_step() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let step = StepTracker::new(&tx, steps::PREPARE_PHOTOS);
    step.start();
    step.count(18, 40);
    step.waiting(20);
    step.done();
    let events = drain(&mut rx);
    let states: Vec<&StepState> = events.iter().map(|e| &e.state).collect();
    assert_eq!(states[0], &StepState::Pending);
    assert_eq!(states[1], &StepState::Running);
    assert_eq!(events[2].detail.as_deref(), Some("18/40"));
    assert_eq!(states[3], &StepState::Waiting { seconds: 20 });
    assert!(matches!(states[4], StepState::Done { .. }));
    // The detail stays with the finished step.
    assert_eq!(events[4].detail.as_deref(), Some("18/40"));
}

#[test]
fn a_finished_step_ignores_late_updates() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let step = StepTracker::new(&tx, steps::UPLOAD_PHOTOS);
    step.skip();
    step.count(1, 2);
    step.fail("muộn");
    let events = drain(&mut rx);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].state, StepState::Skipped);
    assert_eq!(step.state(), StepState::Skipped);
}

#[test]
fn detail_on_a_pending_step_starts_it() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let step = StepTracker::new(&tx, steps::CREATE_DESIGNS);
    step.detail("bản 1/2");
    let events = drain(&mut rx);
    assert_eq!(events[1].state, StepState::Running);
    assert_eq!(events[1].detail.as_deref(), Some("bản 1/2"));
}

#[test]
fn wait_observer_switches_between_waiting_and_running() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let step = StepTracker::new(&tx, steps::READ_CONTENT);
    step.start();
    let observer = step.wait_observer();
    observer(GeminiWait::Waiting(0));
    observer(GeminiWait::Resumed);
    observer(GeminiWait::Resumed); // already running: no event
    let states: Vec<StepState> = drain(&mut rx).into_iter().map(|e| e.state).collect();
    assert_eq!(states, [StepState::Pending, StepState::Running, StepState::Waiting { seconds: 0 }, StepState::Running]);
}

#[tokio::test]
async fn run_reports_done_or_the_error() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let ok = StepTracker::new(&tx, steps::CLASSIFY_PHOTOS);
    assert_eq!(ok.run(async { Ok(7) }).await.unwrap(), 7);
    assert!(matches!(ok.state(), StepState::Done { .. }));

    let failing = StepTracker::new(&tx, steps::READ_TEMPLATE);
    let error = failing.run(async { Err::<(), _>(anyhow::anyhow!("Link Canva không hợp lệ.")) }).await.unwrap_err();
    assert_eq!(error.to_string(), "Link Canva không hợp lệ.");
    assert_eq!(failing.state(), StepState::Failed("Link Canva không hợp lệ.".to_string()));
    assert!(drain(&mut rx).len() >= 6);
}

#[tokio::test]
async fn observe_waits_scopes_nest() {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let outer_seen = seen.clone();
    let outer: gemini::WaitObserver = Arc::new(move |e| outer_seen.lock().unwrap().push(("outer", e)));
    let inner_seen = seen.clone();
    let inner: gemini::WaitObserver = Arc::new(move |e| inner_seen.lock().unwrap().push(("inner", e)));
    // Without a Gemini call nothing is reported; the scopes simply run their futures.
    let value = gemini::observe_waits(outer, async { gemini::observe_waits(inner, async { 5 }).await }).await;
    assert_eq!(value, 5);
    assert!(seen.lock().unwrap().is_empty());
}
