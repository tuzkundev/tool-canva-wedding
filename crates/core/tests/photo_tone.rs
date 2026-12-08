use image::{ImageFormat, Rgb, RgbImage};
use std::io::Cursor;
use wedding_core::photos::tone::{Tone, describe_tone, is_tone_mismatch, measure_tone, tone_distance};

fn png(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).expect("encode PNG");
    bytes.into_inner()
}

fn solid(r: u8, g: u8, b: u8) -> Vec<u8> {
    png(&RgbImage::from_pixel(40, 40, Rgb([r, g, b])))
}

/// Half-and-half image so colourfulness has variance like a real photo.
fn split(a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
    png(&RgbImage::from_fn(40, 40, |x, _| Rgb(if x < 20 { a } else { b })))
}

fn tone(bytes: &[u8]) -> Tone {
    measure_tone(bytes).expect("measure tone")
}

#[test]
fn grey_images_are_black_and_white_coloured_ones_are_not() {
    let grey = tone(&split([30, 30, 30], [200, 200, 200]));
    let colour = tone(&split([200, 40, 60], [40, 120, 200]));
    assert!(grey.mono);
    assert!(!colour.mono);
    assert!(colour.colorfulness > grey.colorfulness);
}

#[test]
fn brightness_and_warmth_follow_the_pixels() {
    let dark = tone(&solid(25, 25, 25));
    let light = tone(&solid(235, 235, 235));
    let warm = tone(&solid(220, 170, 110));
    let cool = tone(&solid(110, 160, 220));
    assert!(dark.brightness < 0.2 && light.brightness > 0.85);
    assert!(warm.warmth > 0.3 && cool.warmth < -0.3);
    assert_eq!(describe_tone(&dark), "đen trắng, tối");
    assert!(describe_tone(&warm).contains("ấm"));
}

#[test]
fn black_and_white_vs_colour_dominates_the_distance_and_is_always_a_mismatch() {
    let bw = tone(&split([20, 20, 20], [120, 120, 120]));
    let bw2 = tone(&split([40, 40, 40], [150, 150, 150]));
    let colour = tone(&split([30, 25, 20], [140, 110, 90]));
    assert!(tone_distance(&bw, &bw2) < tone_distance(&bw, &colour));
    assert!(!is_tone_mismatch(&bw, &bw2));
    assert!(is_tone_mismatch(&bw, &colour));
}
