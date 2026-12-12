//! Time-based animation: easing curves, tweens and "appear" timers keyed by `egui::Id`, the staggered
//! entrance of a screen ("scene") and the repaint policy.
//!
//! Repaint policy: a transition (tween, appear) repaints every frame while it runs and then stops.
//! Continuous motion (spinner, shimmer, aurora) repaints only while the window is focused, so an idle
//! window in the background costs nothing.
use std::hash::{Hash, Hasher};
use std::time::Duration;

use egui::{Context, Id, Ui, Vec2};

/// Durations in seconds for UI transitions.
pub const FAST: f32 = 0.16;
pub const BASE: f32 = 0.26;
pub const SLOW: f32 = 0.42;

/// Frame interval of ambient motion (aurora, button sheen): 20 fps is enough for slow drifts.
const AMBIENT_FRAME: Duration = Duration::from_millis(50);
const STAGGER: f32 = 0.05;
const MAX_STAGGER_STEPS: usize = 6;
const RISE: f32 = 0.40;

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Overshoots a little past 1 before settling: for things that pop in.
pub fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (C1 + 1.0) * u * u * u + C1 * u * u
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Progress 0..1 of a phase that starts at `from` seconds and lasts `secs`.
pub fn phase(elapsed: f32, from: f32, secs: f32) -> f32 {
    ((elapsed - from) / secs.max(f32::EPSILON)).clamp(0.0, 1.0)
}

/// Smooth 0..1..0 breathing with the given period in seconds.
pub fn breathe(time: f64, period: f32) -> f32 {
    let x = (time / f64::from(period)).fract() as f32;
    0.5 - 0.5 * (x * std::f32::consts::TAU).cos()
}

pub fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

#[derive(Clone, Copy)]
struct AlwaysAnimate(bool);

/// Demo captures only: keep ambient motion running although the window is not frontmost.
pub fn set_always_animate(ctx: &Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL, AlwaysAnimate(on)));
}

/// Whether continuous motion may run: the window is focused (and so not minimised).
pub fn active(ctx: &Context) -> bool {
    ctx.input(|i| i.focused)
        || ctx
            .data(|d| d.get_temp::<AlwaysAnimate>(Id::NULL))
            .is_some_and(|a| a.0)
}

/// Keeps a continuous effect (spinner, shimmer) smooth; does nothing in the background.
pub fn smooth(ctx: &Context) {
    if active(ctx) {
        ctx.request_repaint();
    }
}

/// Keeps slow ambient motion alive at a throttled rate; does nothing in the background.
pub fn ambient(ctx: &Context) {
    if active(ctx) {
        ctx.request_repaint_after(AMBIENT_FRAME);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: f64,
}

impl Tween {
    pub fn value(&self, now: f64, secs: f32, ease: fn(f32) -> f32) -> f32 {
        let t = ((now - self.start) as f32 / secs.max(f32::EPSILON)).clamp(0.0, 1.0);
        lerp(self.from, self.to, ease(t))
    }

    /// The tween that continues from the current value towards a new target.
    pub fn retarget(&self, target: f32, now: f64, secs: f32, ease: fn(f32) -> f32) -> Self {
        Self {
            from: self.value(now, secs, ease),
            to: target,
            start: now,
        }
    }
}

/// Eases the value stored under `id` towards `target`. The first call returns `target` at once.
pub fn tween(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    tween_with(ctx, id, target, secs, ease_out_cubic)
}

pub fn tween_with(ctx: &Context, id: Id, target: f32, secs: f32, ease: fn(f32) -> f32) -> f32 {
    let now = now(ctx);
    let mut state = ctx.data(|d| d.get_temp::<Tween>(id)).unwrap_or(Tween {
        from: target,
        to: target,
        start: now - f64::from(secs),
    });
    if state.to != target {
        state = state.retarget(target, now, secs, ease);
    }
    ctx.data_mut(|d| d.insert_temp(id, state));
    if now - state.start < f64::from(secs) {
        ctx.request_repaint();
    }
    state.value(now, secs, ease)
}

pub fn tween_bool(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    tween(ctx, id, if on { 1.0 } else { 0.0 }, secs)
}

/// A span that slides to a new place with its leading edge ahead of the trailing one, so an
/// indicator stretches while it moves. Returns the current (min, max).
pub fn glide(ctx: &Context, id: Id, min: f32, max: f32) -> (f32, f32) {
    let edge = |name: &str, target: f32| {
        (
            tween(ctx, id.with((name, "fast")), target, 0.20),
            tween_with(ctx, id.with((name, "slow")), target, 0.40, ease_in_out_cubic),
        )
    };
    let ((min_fast, min_slow), (max_fast, max_slow)) = (edge("min", min), edge("max", max));
    (min_fast.min(min_slow), max_fast.max(max_slow))
}

#[derive(Clone, Copy)]
struct Appear {
    start: f64,
    last_pass: u64,
}

/// Seconds since the thing drawn under `id` appeared. The timer restarts when `id` was not drawn for
/// a few frames, so a row that comes back animates again.
pub fn since_appeared(ctx: &Context, id: Id) -> f32 {
    let (now, pass) = (now(ctx), ctx.cumulative_pass_nr());
    let previous = ctx.data(|d| d.get_temp::<Appear>(id));
    let start = match previous {
        Some(a) if pass.saturating_sub(a.last_pass) <= 3 => a.start,
        _ => now,
    };
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            Appear {
                start,
                last_pass: pass,
            },
        )
    });
    (now - start) as f32
}

/// Eased 0..1 entrance of `id`, starting `delay` seconds after it appeared.
pub fn appear(ctx: &Context, id: Id, delay: f32, secs: f32) -> f32 {
    let t = phase(since_appeared(ctx, id), delay, secs);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out_cubic(t)
}

#[derive(Clone, Copy)]
struct Scene {
    key: u64,
    start: f64,
    next: usize,
    offset: Vec2,
    /// Blocks being drawn inside another block: only the outermost one moves.
    depth: usize,
}

impl Scene {
    fn new(key: u64, start: f64, offset: Vec2) -> Self {
        Self {
            key,
            start,
            next: 0,
            offset,
            depth: 0,
        }
    }
}

fn scene_id() -> Id {
    Id::new("anim-scene")
}

/// Call once per frame before drawing. When `key` changes a new screen is shown: its cards rise in
/// with a stagger, sliding from `offset` (e.g. from the right when moving to the next step).
pub fn begin_frame(ctx: &Context, key: impl Hash, offset: Vec2) {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let key = hasher.finish();
    let now = now(ctx);
    ctx.data_mut(|d| {
        let scene = d.get_temp_mut_or(scene_id(), Scene::new(key, now, offset));
        if scene.key != key {
            *scene = Scene::new(key, now, offset);
        }
        scene.next = 0;
        scene.depth = 0;
    });
}

/// Entrance progress 0..1 of the `index`-th block of a scene that is `age` seconds old.
pub fn stagger_progress(age: f32, index: usize) -> f32 {
    let delay = index.min(MAX_STAGGER_STEPS) as f32 * STAGGER;
    ease_out_cubic(phase(age, delay, RISE))
}

/// Draws `add` as the next block of the scene: it fades in and slides into place, after the blocks
/// drawn before it. Input is never blocked and the layout does not move.
pub fn rise<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let now = now(ui.ctx());
    let (progress, offset) = ui.ctx().data_mut(|d| {
        let scene = d.get_temp_mut_or(scene_id(), Scene::new(0, now, Vec2::new(0.0, 14.0)));
        scene.depth += 1;
        if scene.depth > 1 {
            return (1.0, Vec2::ZERO);
        }
        let index = scene.next;
        scene.next += 1;
        (
            stagger_progress((now - scene.start) as f32, index),
            scene.offset,
        )
    });
    let out = moved(ui, progress, offset * (1.0 - progress), add);
    ui.ctx().data_mut(|d| {
        let scene = d.get_temp_mut_or(scene_id(), Scene::new(0, now, Vec2::ZERO));
        scene.depth = scene.depth.saturating_sub(1);
    });
    out
}

/// Draws `add` faded to `progress` and shifted by `shift`. Always the same child scope, so widget
/// ids do not change when the motion ends.
fn moved<R>(ui: &mut Ui, progress: f32, shift: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    if progress >= 1.0 {
        return ui.scope(add).inner;
    }
    ui.ctx().request_repaint();
    ui.with_visual_transform(egui::emath::TSTransform::from_translation(shift), |ui| {
        ui.multiply_opacity(progress);
        add(ui)
    })
    .inner
}

/// Draws `add` so it fades and rises in when it first appears (list rows that arrive later than
/// their screen); `delay` staggers neighbours.
pub fn enter<R>(ui: &mut Ui, id: Id, delay: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let progress = appear(ui.ctx(), id, delay.min(0.3), BASE);
    moved(ui, progress, Vec2::new(0.0, 8.0 * (1.0 - progress)), add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easings_start_at_zero_and_end_at_one() {
        for ease in [ease_out_cubic, ease_in_out_cubic, ease_out_back] {
            assert!(ease(0.0).abs() < 1e-5);
            assert!((ease(1.0) - 1.0).abs() < 1e-5);
            assert!((ease(7.0) - 1.0).abs() < 1e-5, "clamped above 1");
        }
        assert!(ease_out_cubic(0.5) > 0.5, "ease-out is ahead of linear");
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-5);
        assert!(ease_out_back(0.7) > 1.0, "back easing overshoots");
    }

    #[test]
    fn tween_moves_from_start_to_target_and_retargets_without_a_jump() {
        let tween = Tween {
            from: 0.0,
            to: 10.0,
            start: 1.0,
        };
        assert_eq!(tween.value(1.0, 0.2, ease_out_cubic), 0.0);
        assert_eq!(tween.value(5.0, 0.2, ease_out_cubic), 10.0);
        let mid = tween.value(1.1, 0.2, ease_out_cubic);
        assert!(mid > 5.0 && mid < 10.0);
        let back = tween.retarget(0.0, 1.1, 0.2, ease_out_cubic);
        assert_eq!(back.value(1.1, 0.2, ease_out_cubic), mid);
        assert_eq!(back.value(2.0, 0.2, ease_out_cubic), 0.0);
    }

    #[test]
    fn later_blocks_start_later_but_never_wait_long() {
        assert_eq!(stagger_progress(0.0, 0), 0.0);
        assert!(stagger_progress(0.1, 0) > stagger_progress(0.1, 2));
        assert_eq!(stagger_progress(0.1, 3), 0.0);
        // Text is never hidden for more than ~300 ms, however many blocks a screen has.
        assert!(stagger_progress(0.32, 40) > 0.0);
        assert_eq!(stagger_progress(1.0, 40), 1.0);
    }

    #[test]
    fn breathing_is_periodic_and_bounded() {
        assert!(breathe(0.0, 2.0).abs() < 1e-5);
        assert!((breathe(1.0, 2.0) - 1.0).abs() < 1e-5);
        assert!((breathe(0.5, 2.0) - breathe(2.5, 2.0)).abs() < 1e-4);
    }
}
