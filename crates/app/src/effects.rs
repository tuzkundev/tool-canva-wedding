//! Paint helpers egui does not have: colour mixing, gradient-filled rounded rects and rings (meshes
//! with a feathered edge), soft layered shadows, the drifting aurora background, shimmer skeletons
//! and stroke icons that can draw themselves.
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::epaint::{Mesh, Shadow};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use crate::theme;

/// Linear mix of two colours (premultiplied components), `t` clamped to 0..1.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        ch(a.r(), b.r()),
        ch(a.g(), b.g()),
        ch(a.b(), b.b()),
        ch(a.a(), b.a()),
    )
}

/// Colour at `t` (0..1) of evenly spaced gradient stops.
pub fn gradient(stops: &[Color32], t: f32) -> Color32 {
    match stops {
        [] => Color32::TRANSPARENT,
        [only] => *only,
        _ => {
            let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
            let i = (x.floor() as usize).min(stops.len() - 2);
            mix(stops[i], stops[i + 1], x - i as f32)
        }
    }
}

/// Maps any `t` to 0..1..0 so a gradient can scroll forever without a seam.
pub fn ping_pong(t: f32) -> f32 {
    let x = t.rem_euclid(2.0);
    if x > 1.0 { 2.0 - x } else { x }
}

/// The brand gradient cyan → blue → purple, repeating seamlessly.
pub fn brand(t: f32) -> Color32 {
    gradient(&theme::BRAND, ping_pong(t))
}

/// The gradient of filled buttons (blue → purple only: white text stays readable on every part).
pub fn button_gradient(t: f32) -> Color32 {
    gradient(&theme::BUTTON, ping_pong(t))
}

/// The first `t` (0..1) of a polyline by length: lets a stroke draw itself.
pub fn trim_polyline(points: &[Pos2], t: f32) -> Vec<Pos2> {
    let total: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * t.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(points.len());
    let Some(first) = points.first() else {
        return out;
    };
    out.push(*first);
    for w in points.windows(2) {
        let len = w[0].distance(w[1]);
        if len <= left {
            out.push(w[1]);
            left -= len;
        } else {
            if left > 0.0 {
                out.push(w[0] + (w[1] - w[0]) * (left / len));
            }
            break;
        }
    }
    out
}

/// Points of half a rounded rect outline (the top chain, left to right) with outward normals.
fn top_chain(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let arc_steps = if r < 1.0 { 1 } else { ((r / 1.5).ceil() as usize).clamp(4, 12) };
    let arc = |center: Pos2, from: f32| {
        (0..=arc_steps).map(move |i| {
            let a = from + FRAC_PI_2 * i as f32 / arc_steps as f32;
            let n = vec2(a.cos(), a.sin());
            (center + n * r, n)
        })
    };
    let straight = rect.width() - 2.0 * r;
    let steps = (straight / 14.0).ceil() as usize;
    let middle = (1..steps).map(|i| {
        let x = rect.left() + r + straight * i as f32 / steps as f32;
        (pos2(x, rect.top()), vec2(0.0, -1.0))
    });
    arc(pos2(rect.left() + r, rect.top() + r), PI)
        .chain(middle)
        .chain(arc(pos2(rect.right() - r, rect.top() + r), PI + FRAC_PI_2))
        .collect()
}

/// Closed outline of a rounded rect (clockwise from the left side) with outward normals.
pub fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let top = top_chain(rect, radius);
    let mirror = rect.top() + rect.bottom();
    let bottom = top
        .iter()
        .rev()
        .map(|(p, n)| (pos2(p.x, mirror - p.y), vec2(n.x, -n.y)));
    top.iter().copied().chain(bottom).collect()
}

fn quad(mesh: &mut Mesh, a: u32, b: u32, c: u32, d: u32) {
    mesh.add_triangle(a, b, c);
    mesh.add_triangle(a, c, d);
}

/// Fills a rounded rect with a colour that depends on the position (a gradient), anti-aliased.
pub fn gradient_rect(painter: &Painter, rect: Rect, radius: f32, color_at: impl Fn(Pos2) -> Color32) {
    let shape = gradient_rect_shape(painter.ctx().pixels_per_point(), rect, radius, color_at);
    painter.add(shape);
}

/// The shape of [`gradient_rect`], for backgrounds that are painted after their content is laid out.
pub fn gradient_rect_shape(
    pixels_per_point: f32,
    rect: Rect,
    radius: f32,
    color_at: impl Fn(Pos2) -> Color32,
) -> Shape {
    if !rect.is_positive() {
        return Shape::Noop;
    }
    let feather = 1.0 / pixels_per_point;
    let top = top_chain(rect, radius);
    let mirror = rect.top() + rect.bottom();
    let mut mesh = Mesh::default();
    // Per column: top, bottom, feathered top, feathered bottom.
    for (p, n) in &top {
        let (inner, outer) = (*p - *n * (feather / 2.0), *p + *n * (feather / 2.0));
        let flip = |q: Pos2| pos2(q.x, mirror - q.y);
        mesh.colored_vertex(inner, color_at(inner));
        mesh.colored_vertex(flip(inner), color_at(flip(inner)));
        mesh.colored_vertex(outer, Color32::TRANSPARENT);
        mesh.colored_vertex(flip(outer), Color32::TRANSPARENT);
    }
    let columns = top.len() as u32;
    for k in 0..columns - 1 {
        let (a, b) = (k * 4, (k + 1) * 4);
        quad(&mut mesh, a, b, b + 1, a + 1);
        quad(&mut mesh, a + 2, b + 2, b, a);
        quad(&mut mesh, a + 1, b + 1, b + 3, a + 3);
    }
    let last = (columns - 1) * 4;
    quad(&mut mesh, 2, 0, 1, 3);
    quad(&mut mesh, last, last + 2, last + 3, last + 1);
    Shape::mesh(mesh)
}

/// Strokes the outline of a rounded rect with a colour that depends on the position along it
/// (`s` in 0..1, clockwise) — a gradient border, or with a circle an arc spinner.
pub fn gradient_ring(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    width: f32,
    color_at: impl Fn(f32) -> Color32,
) {
    let points = outline(rect, radius);
    if points.len() < 3 || width <= 0.0 {
        return;
    }
    let feather = 1.0 / painter.ctx().pixels_per_point();
    let n = points.len();
    let lengths: Vec<f32> = (0..n)
        .map(|i| points[i].0.distance(points[(i + 1) % n].0))
        .collect();
    let total: f32 = lengths.iter().sum::<f32>().max(f32::EPSILON);
    let half = (width / 2.0 - feather / 2.0).max(0.0);
    let mut mesh = Mesh::default();
    let mut walked = 0.0;
    // One extra column closes the loop with s = 1.
    for i in 0..=n {
        let (p, normal) = points[i % n];
        let color = color_at(walked / total);
        mesh.colored_vertex(p + normal * (half + feather), Color32::TRANSPARENT);
        mesh.colored_vertex(p + normal * half, color);
        mesh.colored_vertex(p - normal * half, color);
        mesh.colored_vertex(p - normal * (half + feather), Color32::TRANSPARENT);
        walked += lengths[i % n];
    }
    for i in 0..n as u32 {
        let (a, b) = (i * 4, (i + 1) * 4);
        for k in 0..3 {
            quad(&mut mesh, a + k, b + k, b + k + 1, a + k + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// A flowing brand-gradient border, e.g. around a drop zone while files hover over it.
pub fn flowing_border(painter: &Painter, rect: Rect, radius: f32, width: f32, time: f64, alpha: f32) {
    let shift = (time * 0.35).fract() as f32;
    gradient_ring(painter, rect, radius, width, |s| {
        brand((s + shift) * 2.0).gamma_multiply(alpha)
    });
}

/// Gradient arc spinner: a ring whose colour fades out behind a rotating head.
pub fn spinner(painter: &Painter, center: Pos2, radius: f32, width: f32, time: f64) {
    let head = (time * 1.15).fract() as f32;
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    gradient_ring(painter, rect, radius, width, |s| {
        let behind = (head - s).rem_euclid(1.0);
        brand(0.35 + behind * 0.9).gamma_multiply((1.0 - behind * 1.25).max(0.0))
    });
    let angle = PI + head * TAU;
    let tip = center + vec2(angle.cos(), angle.sin()) * radius;
    painter.circle_filled(tip, width / 2.0, brand(0.35));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    /// Cards resting on the page.
    Card,
    /// Hovered or lifted things (tiles, the active tab).
    Raised,
    /// Things floating above the page (drag ghost, toast).
    Floating,
}

/// Soft layered shadow (a tight contact shadow plus a wide ambient one) under `rect`.
pub fn shadow(rect: Rect, radius: u8, elevation: Elevation, strength: f32) -> Shape {
    let ink = |alpha: f32| theme::SHADOW.gamma_multiply(alpha * strength);
    let (contact, ambient) = match elevation {
        Elevation::Card => ((1, 2, 0.05), (6, 22, 0.05)),
        Elevation::Raised => ((2, 5, 0.06), (10, 28, 0.09)),
        Elevation::Floating => ((4, 10, 0.10), (18, 44, 0.16)),
    };
    let layer = |(dy, blur, alpha): (i8, u8, f32)| {
        Shadow {
            offset: [0, dy],
            blur,
            spread: 0,
            color: ink(alpha),
        }
        .as_shape(rect, CornerRadius::same(radius))
    };
    Shape::Vec(vec![layer(ambient).into(), layer(contact).into()])
}

/// Coloured glow under a filled control.
pub fn glow(painter: &Painter, rect: Rect, radius: u8, color: Color32, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let shape = Shadow {
        offset: [0, 5],
        blur: 18,
        spread: 0,
        color: color.gamma_multiply(0.38 * strength),
    }
    .as_shape(rect.shrink2(vec2(6.0, 2.0)), CornerRadius::same(radius));
    painter.add(shape);
}

fn blob(mesh: &mut Mesh, center: Pos2, radius: f32, color: Color32) {
    // Roughly gaussian fall-off in three rings.
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.38, 0.68), (0.72, 0.2), (1.0, 0.0)];
    const SEGMENTS: u32 = 40;
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, color);
    for (fraction, alpha) in RINGS.iter().skip(1) {
        for i in 0..SEGMENTS {
            let a = TAU * i as f32 / SEGMENTS as f32;
            let p = center + vec2(a.cos(), a.sin()) * radius * *fraction;
            mesh.colored_vertex(p, color.gamma_multiply(*alpha));
        }
    }
    for i in 0..SEGMENTS {
        let next = (i + 1) % SEGMENTS;
        mesh.add_triangle(base, base + 1 + i, base + 1 + next);
        for ring in 0..2 {
            let (inner, outer) = (base + 1 + ring * SEGMENTS, base + 1 + (ring + 1) * SEGMENTS);
            quad(mesh, inner + i, outer + i, outer + next, inner + next);
        }
    }
}

/// Centre of an aurora blob at `time`: a slow Lissajous drift around `home` (unit square coords).
pub fn drift(home: Vec2, time: f64, seed: f32) -> Vec2 {
    let t = time as f32;
    home + vec2(
        (t * 0.11 + seed * 1.7).sin() * 0.09 + (t * 0.047 + seed).cos() * 0.05,
        (t * 0.083 + seed * 2.3).cos() * 0.08 + (t * 0.039 + seed * 0.6).sin() * 0.05,
    )
}

/// The page background: cool off-white with soft colour blobs that drift slowly.
pub fn aurora(painter: &Painter, rect: Rect, time: f64) {
    painter.rect_filled(rect, CornerRadius::ZERO, theme::BG);
    let size = rect.width().max(rect.height());
    let mut mesh = Mesh::default();
    for (i, (home, radius, color)) in theme::AURORA.iter().enumerate() {
        let c = drift(vec2(home[0], home[1]), time, i as f32 * 1.9 + 0.4);
        let center = rect.min + vec2(c.x * rect.width(), c.y * rect.height());
        blob(&mut mesh, center, radius * size, *color);
    }
    painter.add(Shape::mesh(mesh));
}

/// Loading skeleton: a soft block with a light band sweeping across it.
pub fn shimmer(painter: &Painter, rect: Rect, radius: f32, time: f64) {
    let phase = (time * 0.9).fract() as f32 * 2.2 - 0.6;
    gradient_rect(painter, rect, radius, |p| {
        let x = (p.x - rect.left()) / rect.width().max(1.0) + (p.y - rect.top()) / rect.width().max(1.0) * 0.3;
        let band = (1.0 - ((x - phase) / 0.32).abs()).max(0.0);
        mix(theme::SKELETON, theme::SURFACE, band * band * 0.9)
    });
}

/// A check mark that draws itself as `progress` goes 0..1.
pub fn check(painter: &Painter, center: Pos2, size: f32, progress: f32, stroke: Stroke) {
    let points = [
        center + vec2(-0.30, 0.02) * size,
        center + vec2(-0.08, 0.24) * size,
        center + vec2(0.32, -0.22) * size,
    ];
    let drawn = trim_polyline(&points, progress);
    if drawn.len() >= 2 {
        painter.add(Shape::line(drawn, stroke));
    }
}

pub fn cross(painter: &Painter, center: Pos2, size: f32, stroke: Stroke) {
    let h = size / 2.0;
    painter.line_segment([center + vec2(-h, -h), center + vec2(h, h)], stroke);
    painter.line_segment([center + vec2(h, -h), center + vec2(-h, h)], stroke);
}

pub fn plus(painter: &Painter, center: Pos2, size: f32, stroke: Stroke) {
    let h = size / 2.0;
    painter.line_segment([center + vec2(-h, 0.0), center + vec2(h, 0.0)], stroke);
    painter.line_segment([center + vec2(0.0, -h), center + vec2(0.0, h)], stroke);
}

/// Dashed rounded outline of an idle drop zone.
pub fn dashed_outline(painter: &Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let mut points: Vec<Pos2> = outline(rect.shrink(stroke.width / 2.0), radius)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    if let Some(first) = points.first().copied() {
        points.push(first);
    }
    painter.extend(Shape::dashed_line(&points, stroke, 6.0, 5.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_interpolates_and_clamps() {
        let (a, b) = (Color32::from_rgb(0, 100, 200), Color32::from_rgb(100, 200, 0));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(50, 150, 100));
        assert_eq!(mix(a, b, 9.0), b);
    }

    #[test]
    fn gradient_hits_every_stop_and_scrolls_without_a_seam() {
        let stops = [Color32::RED, Color32::GREEN, Color32::BLUE];
        assert_eq!(gradient(&stops, 0.0), Color32::RED);
        assert_eq!(gradient(&stops, 0.5), Color32::GREEN);
        assert_eq!(gradient(&stops, 1.0), Color32::BLUE);
        assert_eq!(gradient(&[], 0.3), Color32::TRANSPARENT);
        assert!((ping_pong(0.25) - ping_pong(1.75)).abs() < 1e-6);
        assert!((ping_pong(1.0) - 1.0).abs() < 1e-6);
        assert!(ping_pong(2.0).abs() < 1e-6);
        assert_eq!(brand(0.0), brand(2.0));
    }

    #[test]
    fn trimmed_polyline_stops_at_the_requested_length() {
        let line = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)];
        assert_eq!(trim_polyline(&line, 0.0), vec![pos2(0.0, 0.0)]);
        assert_eq!(trim_polyline(&line, 0.25), vec![pos2(0.0, 0.0), pos2(5.0, 0.0)]);
        assert_eq!(
            trim_polyline(&line, 0.75),
            vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 5.0)]
        );
        assert_eq!(trim_polyline(&line, 1.0), line.to_vec());
    }

    #[test]
    fn outline_is_closed_symmetric_and_inside_the_rect() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(120.0, 40.0));
        let points = outline(rect, 12.0);
        assert!(points.len() > 16);
        for (p, n) in &points {
            assert!(rect.expand(0.01).contains(*p));
            assert!((n.length() - 1.0).abs() < 1e-4);
        }
        // A pill: the radius is clamped to half the height.
        assert!(outline(rect, 99.0).iter().all(|(p, _)| rect.expand(0.01).contains(*p)));
    }

    #[test]
    fn aurora_blobs_stay_near_home() {
        let home = vec2(0.5, 0.5);
        for step in 0..200 {
            let p = drift(home, f64::from(step) * 3.7, 1.3);
            assert!((p - home).length() < 0.2);
        }
    }
}
