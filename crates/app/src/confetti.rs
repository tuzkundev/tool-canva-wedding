//! The celebration when an order has been filled: a burst of confetti in the brand colours that
//! plays once (about two seconds) on a layer above the window, never blocking input.
use std::f32::consts::PI;

use egui::{Color32, Context, Pos2, Rect, Shape, Stroke, Vec2, vec2};

use crate::{anim, theme};

/// Seconds the confetti lives.
pub const DURATION: f32 = 2.3;
const FADE: f32 = 0.6;
const GRAVITY: f32 = 1150.0;
const DRAG: f32 = 1.7;
const STEP: f32 = 1.0 / 120.0;
const COUNT: usize = 120;
const COLORS: [Color32; 6] = [
    theme::CYAN,
    theme::BLUE,
    theme::ACCENT,
    theme::ACCENT_LINE,
    Color32::from_rgb(0x7D, 0xE3, 0xE8),
    Color32::from_rgb(0xFF, 0x8F, 0xD2),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Position relative to the burst origin, in points (y grows downwards).
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub spin: f32,
    pub size: f32,
    pub color: usize,
    pub round: bool,
}

/// Advances a particle by `dt` seconds: gravity pulls it down, air drag slows it, it keeps spinning.
pub fn step(p: &mut Particle, dt: f32) {
    p.vel.y += GRAVITY * dt;
    p.vel *= (-DRAG * dt).exp();
    p.pos += p.vel * dt;
    p.angle += p.spin * dt;
}

/// Small deterministic generator (xorshift): the burst needs variety, not randomness.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.unit()
    }
}

/// Particles thrown upwards in a fan from the origin.
pub fn burst(seed: u64, count: usize) -> Vec<Particle> {
    let mut rng = Rng(seed.max(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    (0..count)
        .map(|i| {
            let direction = rng.range(-PI * 0.92, -PI * 0.08);
            let speed = rng.range(420.0, 1250.0);
            Particle {
                pos: Vec2::ZERO,
                vel: vec2(direction.cos(), direction.sin()) * speed,
                angle: rng.range(0.0, PI * 2.0),
                spin: rng.range(-9.0, 9.0),
                size: rng.range(8.0, 14.0),
                color: i % COLORS.len(),
                round: i % 5 == 0,
            }
        })
        .collect()
}

pub struct Celebration {
    particles: Vec<Particle>,
    started: Option<f64>,
    simulated: f32,
}

impl Celebration {
    pub fn new(seed: u64) -> Self {
        Self {
            particles: burst(seed, COUNT),
            started: None,
            simulated: 0.0,
        }
    }

    /// Seconds since the celebration was first shown (it starts when first drawn, so a tab that
    /// finished in the background still celebrates when the user opens it).
    pub fn elapsed(&mut self, ctx: &Context) -> f32 {
        let now = anim::now(ctx);
        (now - *self.started.get_or_insert(now)) as f32
    }

    pub fn finished(&mut self, ctx: &Context) -> bool {
        self.elapsed(ctx) >= DURATION
    }

    /// Paints the confetti flying out of `origin`, clipped to `clip`.
    pub fn paint(&mut self, ctx: &Context, origin: Pos2, clip: Rect) {
        let elapsed = self.elapsed(ctx).min(DURATION);
        while self.simulated + STEP <= elapsed {
            self.particles.iter_mut().for_each(|p| step(p, STEP));
            self.simulated += STEP;
        }
        let alpha = anim::phase(DURATION - elapsed, 0.0, FADE);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("confetti"));
        let painter = ctx.layer_painter(layer).with_clip_rect(clip);
        for p in &self.particles {
            let center = origin + p.pos;
            if !clip.expand(16.0).contains(center) {
                continue;
            }
            let color = COLORS[p.color].gamma_multiply(alpha);
            if p.round {
                painter.circle_filled(center, p.size * 0.38, color);
                continue;
            }
            // A paper strip seen while it tumbles: its width breathes with the spin.
            let (sin, cos) = p.angle.sin_cos();
            let across = vec2(cos, sin) * p.size * 0.5 * (p.angle * 1.7).cos().abs().max(0.15);
            let along = vec2(-sin, cos) * p.size * 0.32;
            painter.add(Shape::convex_polygon(
                vec![
                    center - across - along,
                    center + across - along,
                    center + across + along,
                    center - across + along,
                ],
                color,
                Stroke::NONE,
            ));
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn particle(vel: Vec2) -> Particle {
        Particle {
            pos: Vec2::ZERO,
            vel,
            angle: 0.0,
            spin: 2.0,
            size: 8.0,
            color: 0,
            round: false,
        }
    }

    #[test]
    fn a_particle_thrown_up_rises_then_falls() {
        let mut p = particle(vec2(0.0, -600.0));
        let mut highest = 0.0_f32;
        for _ in 0..360 {
            step(&mut p, STEP);
            highest = highest.min(p.pos.y);
        }
        assert!(highest < -80.0, "it went up: {highest}");
        assert!(p.pos.y > highest, "and came back down");
        assert!(p.vel.y > 0.0);
        assert!((p.angle - 2.0 * 3.0).abs() < 1e-3, "spin is time based");
    }

    #[test]
    fn drag_slows_sideways_motion() {
        let mut p = particle(vec2(800.0, 0.0));
        step(&mut p, 0.5);
        assert!(p.vel.x > 0.0 && p.vel.x < 800.0);
    }

    #[test]
    fn burst_is_deterministic_and_aims_upwards() {
        let (a, b) = (burst(7, 60), burst(7, 60));
        assert_eq!(a, b);
        assert_ne!(a, burst(8, 60));
        assert_eq!(a.len(), 60);
        assert!(a.iter().all(|p| p.vel.y < 0.0 && p.size >= 8.0));
        assert!(a.iter().any(|p| p.vel.x < 0.0) && a.iter().any(|p| p.vel.x > 0.0));
    }
}
