//! Colour tone of a photo, measured from its pixels (no AI): black-and-white vs colour, brightness,
//! warmth and colourfulness. Used to give each template slot the customer photo that looks most like
//! the sample photo there. Photos are only measured, never edited.
use anyhow::Context;
use image::imageops::FilterType;
use image::{RgbImage, imageops};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tone {
    /// Effectively black-and-white (or a very faint tint).
    pub mono: bool,
    /// Mean HSV saturation, 0..1.
    pub saturation: f64,
    /// Mean relative luminance, 0..1.
    pub brightness: f64,
    /// Mean (R - B) / 255: positive = warm, negative = cool.
    pub warmth: f64,
    /// Hasler–Süsstrunk colourfulness scaled to ~0..1.
    pub colorfulness: f64,
}

const SAMPLE_SIZE: u32 = 64;

/// Tone of raw interleaved RGB pixels.
pub fn tone_from_pixels(rgb: &[u8]) -> Tone {
    let n = rgb.len() as f64 / 3.0;
    let (mut sat_sum, mut lum_sum, mut warm_sum) = (0.0, 0.0, 0.0);
    let (mut rg_sum, mut yb_sum, mut rg_sq, mut yb_sq) = (0.0, 0.0, 0.0, 0.0);
    for px in rgb.chunks_exact(3) {
        let (r, g, b) = (f64::from(px[0]), f64::from(px[1]), f64::from(px[2]));
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        sat_sum += if max == 0.0 { 0.0 } else { (max - min) / max };
        lum_sum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
        warm_sum += (r - b) / 255.0;
        let rg = r - g;
        let yb = 0.5 * (r + g) - b;
        rg_sum += rg;
        yb_sum += yb;
        rg_sq += rg * rg;
        yb_sq += yb * yb;
    }
    let rg_mean = rg_sum / n;
    let yb_mean = yb_sum / n;
    let rg_std = (rg_sq / n - rg_mean * rg_mean).max(0.0).sqrt();
    let yb_std = (yb_sq / n - yb_mean * yb_mean).max(0.0).sqrt();
    let colorfulness_raw = rg_std.hypot(yb_std) + 0.3 * rg_mean.hypot(yb_mean);
    let saturation = sat_sum / n;
    Tone {
        mono: saturation < 0.08 && colorfulness_raw < 12.0,
        saturation,
        brightness: lum_sum / n,
        warmth: warm_sum / n,
        colorfulness: (colorfulness_raw / 120.0).min(1.0),
    }
}

/// Size that fits inside SAMPLE_SIZE x SAMPLE_SIZE keeping the aspect ratio (small images are enlarged).
fn sample_dimensions(width: u32, height: u32) -> (u32, u32) {
    let (w, h, s) = (f64::from(width), f64::from(height), f64::from(SAMPLE_SIZE));
    let x_factor = w / s;
    let y_factor = h / s;
    if x_factor > y_factor {
        (SAMPLE_SIZE, ((h / x_factor).round() as u32).max(1))
    } else {
        (((w / y_factor).round() as u32).max(1), SAMPLE_SIZE)
    }
}

/// Measures an image (JPEG, PNG, WebP or GIF). Transparent areas are flattened onto white, then the
/// image is resized to fit inside 64x64 with a Lanczos3 filter, as the former sharp pipeline did.
/// sharp/libvips resamples with its own shrink-on-load and rounding, so values can differ from the
/// former implementation by a few thousandths; every threshold sits far from such differences.
pub fn measure_tone(image: &[u8]) -> anyhow::Result<Tone> {
    let decoded = image::load_from_memory(image).context("Không đọc được ảnh để đo tone màu.")?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        anyhow::bail!("Ảnh rỗng, không đo được tone màu.");
    }
    let mut flat = RgbImage::new(width, height);
    for (src, dst) in rgba.pixels().zip(flat.pixels_mut()) {
        let alpha = f64::from(src[3]) / 255.0;
        for c in 0..3 {
            dst[c] = (f64::from(src[c]) * alpha + 255.0 * (1.0 - alpha)).round().clamp(0.0, 255.0) as u8;
        }
    }
    let (w, h) = sample_dimensions(width, height);
    let sample = imageops::resize(&flat, w, h, FilterType::Lanczos3);
    Ok(tone_from_pixels(sample.as_raw()))
}

/// Perceptual distance between two tones (0 = identical). A black-and-white vs colour difference
/// dominates because it is what the eye notices first.
pub fn tone_distance(a: &Tone, b: &Tone) -> f64 {
    (if a.mono != b.mono { 1.0 } else { 0.0 })
        + (a.brightness - b.brightness).abs()
        + 1.5 * (a.warmth - b.warmth).abs()
        + 0.8 * (a.colorfulness - b.colorfulness).abs()
}

/// Above this distance (or on a B&W/colour difference) a slot is flagged "lệch tone".
pub const TONE_MISMATCH_THRESHOLD: f64 = 0.35;

pub fn is_tone_mismatch(slot: &Tone, photo: &Tone) -> bool {
    slot.mono != photo.mono || tone_distance(slot, photo) > TONE_MISMATCH_THRESHOLD
}

/// Short Vietnamese description, e.g. "đen trắng, tối" or "màu rực, sáng, ấm".
pub fn describe_tone(t: &Tone) -> String {
    let mut parts = vec![if t.mono {
        "đen trắng"
    } else if t.colorfulness < 0.25 {
        "màu nhạt"
    } else {
        "màu rực"
    }];
    parts.push(if t.brightness < 0.35 {
        "tối"
    } else if t.brightness > 0.65 {
        "sáng"
    } else {
        "sáng vừa"
    });
    if !t.mono && t.warmth > 0.06 {
        parts.push("ấm");
    } else if !t.mono && t.warmth < -0.03 {
        parts.push("lạnh");
    }
    parts.join(", ")
}
