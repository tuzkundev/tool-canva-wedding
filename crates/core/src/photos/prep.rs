//! Photo preparation: EXIF-rotated, resized JPEGs for Gemini/UI (thumbnail) and Canva (upload size).
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::Context;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};

use super::Orientation;

/// Enough for Gemini to judge theme and quality, small for the free tier.
pub const THUMB_SIZE: u32 = 768;
/// Plenty for invitations and 1080p/4k slides, faster upload than originals.
pub const UPLOAD_SIZE: u32 = 3000;
/// Long side used when reading an invitation card with Gemini.
pub const CARD_OCR_SIZE: u32 = 2400;

const UPLOAD_QUALITY: u8 = 90;
const THUMB_QUALITY: u8 = 80;

#[derive(Debug, Clone, PartialEq)]
pub struct PreparedPhoto {
    pub thumb_path: PathBuf,
    pub full_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub orientation: Orientation,
}

pub fn orientation_of(width: u32, height: u32) -> Orientation {
    let ratio = f64::from(width) / f64::from(height);
    if ratio > 1.1 {
        Orientation::Landscape
    } else if ratio < 0.9 {
        Orientation::Portrait
    } else {
        Orientation::Square
    }
}

fn is_heic(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"))
}

/// Reads an image; HEIC/HEIF (iPhone) is converted to JPEG with macOS `sips` because the image crate lacks a HEIC decoder.
pub async fn read_as_decodable(source_path: &Path) -> anyhow::Result<Vec<u8>> {
    if !is_heic(source_path) {
        return tokio::fs::read(source_path).await.with_context(|| format!("Không đọc được ảnh {}", source_path.display()));
    }
    // Convert into the system temp dir, never beside the user's own photo (its folder may be read-only).
    let converted: PathBuf = std::env::temp_dir().join(format!("canva-wedding-heic-{}.jpg", uuid::Uuid::new_v4()));
    let output = tokio::process::Command::new("sips")
        .args(["-s", "format", "jpeg"])
        .arg(source_path)
        .arg("--out")
        .arg(&converted)
        .output()
        .await
        .context("Không chạy được lệnh sips để đọc ảnh HEIC")?;
    let result = if output.status.success() {
        tokio::fs::read(&converted).await.with_context(|| format!("Không đọc được ảnh đã chuyển từ {}", source_path.display()))
    } else {
        Err(anyhow::anyhow!(
            "Không chuyển được ảnh HEIC {} sang JPEG: {}",
            source_path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    };
    let _ = tokio::fs::remove_file(&converted).await;
    result
}

/// EXIF orientation tag (1..=8) of an encoded image, 1 when absent.
pub fn exif_orientation(bytes: &[u8]) -> u32 {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
        .and_then(|exif| exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
        .filter(|o| (1..=8).contains(o))
        .unwrap_or(1)
}

/// Turns the image upright according to its EXIF orientation tag.
pub fn apply_orientation(image: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn decode_upright(bytes: &[u8]) -> anyhow::Result<DynamicImage> {
    let image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("Không nhận dạng được định dạng ảnh")?
        .decode()
        .context("Không giải mã được ảnh")?;
    Ok(apply_orientation(image, exif_orientation(bytes)))
}

fn encode_jpeg(image: &DynamicImage, quality: u8) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    image.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality)).context("Không nén được ảnh JPEG")?;
    Ok(out)
}

/// Fits the image inside `size`×`size`; smaller images are kept as they are when `enlarge` is false.
fn fit_inside(image: DynamicImage, size: u32, enlarge: bool) -> DynamicImage {
    if !enlarge && image.width() <= size && image.height() <= size {
        return image;
    }
    image.resize(size, size, FilterType::Lanczos3)
}

/// Upright image as a JPEG (quality 90) at most `size` px on its long side, never enlarged.
/// Returns the JPEG bytes and their width and height.
pub fn upload_jpeg_from_bytes(bytes: &[u8], size: u32) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let image = fit_inside(decode_upright(bytes)?, size, false);
    Ok((encode_jpeg(&image, UPLOAD_QUALITY)?, image.width(), image.height()))
}

/// EXIF-rotated JPEG at most `size` px on its long side ([`UPLOAD_SIZE`] is ready to upload to Canva).
pub async fn to_upload_jpeg(source_path: &Path, size: u32) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let bytes = read_as_decodable(source_path).await?;
    let name = source_path.display().to_string();
    tokio::task::spawn_blocking(move || upload_jpeg_from_bytes(&bytes, size))
        .await
        .context("Xử lý ảnh bị gián đoạn")?
        .with_context(|| format!("Ảnh {name}"))
}

/// Creates an EXIF-rotated upload-size JPEG (`{id}-full.jpg`, for Canva) and a thumbnail
/// (`{id}-thumb.jpg`, for Gemini/UI) in `out_dir`.
pub async fn prepare_photo(source_path: &Path, out_dir: &Path, id: &str) -> anyhow::Result<PreparedPhoto> {
    let thumb_path = out_dir.join(format!("{id}-thumb.jpg"));
    let full_path = out_dir.join(format!("{id}-full.jpg"));
    let (full, width, height) = to_upload_jpeg(source_path, UPLOAD_SIZE).await?;
    tokio::fs::write(&full_path, &full).await.with_context(|| format!("Không lưu được {}", full_path.display()))?;
    let thumb = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let image = image::load_from_memory_with_format(&full, image::ImageFormat::Jpeg).context("Không giải mã được ảnh")?;
        encode_jpeg(&fit_inside(image, THUMB_SIZE, true), THUMB_QUALITY)
    })
    .await
    .context("Xử lý ảnh bị gián đoạn")??;
    tokio::fs::write(&thumb_path, thumb).await.with_context(|| format!("Không lưu được {}", thumb_path.display()))?;
    Ok(PreparedPhoto { thumb_path, full_path, width, height, orientation: orientation_of(width, height) })
}
