use std::path::{Path, PathBuf};

use image::{GenericImageView, Rgb, RgbImage};
use wedding_core::photos::Orientation;
use wedding_core::photos::prep::{THUMB_SIZE, exif_orientation, orientation_of, prepare_photo, to_upload_jpeg};

#[test]
fn reads_photo_orientation_from_its_size() {
    assert_eq!(orientation_of(3000, 2000), Orientation::Landscape);
    assert_eq!(orientation_of(2000, 3000), Orientation::Portrait);
    assert_eq!(orientation_of(1000, 1000), Orientation::Square);
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("photo-prep-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A JPEG whose left half is red and right half blue.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(width, height, |x, _| if x < width / 2 { Rgb([255, 0, 0]) } else { Rgb([0, 0, 255]) });
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

/// Inserts an APP1 EXIF segment holding only the Orientation tag right after the JPEG SOI marker.
fn with_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend_from_slice(&1u16.to_be_bytes()); // one IFD entry
    tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_be_bytes()); // count
    tiff.extend_from_slice(&orientation.to_be_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(&tiff);
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[tokio::test]
async fn upload_jpeg_shrinks_large_photos_and_never_enlarges_small_ones() {
    let dir = temp_dir();
    let big = write(&dir, "big.jpg", &jpeg(1200, 800));
    let (bytes, width, height) = to_upload_jpeg(&big, 600).await.unwrap();
    assert_eq!((width, height), (600, 400));
    assert_eq!(image::load_from_memory(&bytes).unwrap().dimensions(), (600, 400));

    let small = write(&dir, "small.png", &{
        let mut out = Vec::new();
        RgbImage::new(300, 200).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    });
    let (bytes, width, height) = to_upload_jpeg(&small, 600).await.unwrap();
    assert_eq!((width, height), (300, 200));
    assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Jpeg);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn exif_orientation_is_applied_before_resizing() {
    let dir = temp_dir();
    let rotated = with_exif_orientation(&jpeg(400, 200), 6);
    assert_eq!(exif_orientation(&rotated), 6);
    let path = write(&dir, "rotated.jpg", &rotated);
    let (bytes, width, height) = to_upload_jpeg(&path, 100).await.unwrap();
    assert_eq!((width, height), (50, 100), "orientation 6 turns the landscape photo upright (portrait)");
    // Rotating 90° clockwise puts the red (left) half on top.
    let img = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let top = img.get_pixel(25, 10);
    let bottom = img.get_pixel(25, 90);
    assert!(top[0] > 200 && top[2] < 60, "top is red: {top:?}");
    assert!(bottom[2] > 200 && bottom[0] < 60, "bottom is blue: {bottom:?}");
    assert_eq!(exif_orientation(&jpeg(10, 10)), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn prepare_photo_writes_full_and_thumbnail_jpegs() {
    let dir = temp_dir();
    let source = write(&dir, "source.jpg", &jpeg(1600, 1000));
    let prepared = prepare_photo(&source, &dir, "p1").await.unwrap();
    assert_eq!(prepared.full_path, dir.join("p1-full.jpg"));
    assert_eq!(prepared.thumb_path, dir.join("p1-thumb.jpg"));
    assert_eq!((prepared.width, prepared.height), (1600, 1000));
    assert_eq!(prepared.orientation, Orientation::Landscape);
    assert_eq!(image::open(&prepared.full_path).unwrap().dimensions(), (1600, 1000));
    assert_eq!(image::open(&prepared.thumb_path).unwrap().dimensions(), (THUMB_SIZE, 480));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn unreadable_images_fail_with_an_error() {
    let dir = temp_dir();
    let path = write(&dir, "broken.jpg", b"not an image");
    assert!(to_upload_jpeg(&path, 100).await.is_err());
    assert!(to_upload_jpeg(&dir.join("missing.jpg"), 100).await.is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
