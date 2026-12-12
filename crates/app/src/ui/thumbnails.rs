//! Downscaled photo thumbnails decoded off the UI thread and cached as textures by file path.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{ColorImage, TextureHandle, TextureOptions};
use wedding_core::photos::prep::{apply_orientation, exif_orientation};

use crate::runtime::{Runtime, Task};
use crate::{anim, effects, theme};

const MAX_SIDE: u32 = 360;

enum Entry {
    Loading(Task<ColorImage>),
    Ready(TextureHandle),
    Failed,
}

#[derive(Default)]
pub struct Thumbnails {
    entries: HashMap<PathBuf, Entry>,
}

pub fn is_heic(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"))
}

fn decode(path: &Path) -> anyhow::Result<ColorImage> {
    let bytes = std::fs::read(path)?;
    let image = image::load_from_memory(&bytes)?;
    let image = apply_orientation(image, exif_orientation(&bytes))
        .thumbnail(MAX_SIDE, MAX_SIDE)
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

impl Thumbnails {
    /// The thumbnail texture, or `None` while it loads or when the file cannot be decoded (HEIC
    /// files are not decoded here: they show as a file-name tile like in the web app).
    pub fn get(&mut self, ctx: &egui::Context, rt: &Runtime, path: &Path) -> Option<TextureHandle> {
        if is_heic(path) {
            return None;
        }
        let entry = self.entries.entry(path.to_path_buf()).or_insert_with(|| {
            let owned = path.to_path_buf();
            Entry::Loading(rt.spawn_blocking(move || decode(&owned)))
        });
        if let Entry::Loading(task) = entry {
            match task.poll() {
                None => return None,
                Some(Ok(image)) => {
                    *entry = Entry::Ready(ctx.load_texture(
                        path.display().to_string(),
                        image,
                        TextureOptions::LINEAR,
                    ))
                }
                Some(Err(error)) => {
                    eprintln!("[thumb] {}: {error:#}", path.display());
                    *entry = Entry::Failed;
                }
            }
        }
        match entry {
            Entry::Ready(texture) => Some(texture.clone()),
            _ => None,
        }
    }

    pub fn is_loading(&self, path: &Path) -> bool {
        matches!(self.entries.get(path), Some(Entry::Loading(_)))
    }
}

/// Paints `texture` so it covers `rect` (centre crop), like CSS `object-fit: cover`.
pub fn paint_cover(ui: &egui::Ui, rect: egui::Rect, texture: &TextureHandle, radius: u8, opacity: f32) {
    egui::Image::from_texture(egui::load::SizedTexture::from_handle(texture))
        .uv(cover_uv(rect, texture))
        .corner_radius(egui::CornerRadius::same(radius))
        .tint(egui::Color32::WHITE.gamma_multiply(opacity))
        .paint_at(ui, rect);
}

/// UV rect that centre-crops `texture` to the aspect ratio of `rect`.
pub fn cover_uv(rect: egui::Rect, texture: &TextureHandle) -> egui::Rect {
    let [w, h] = texture.size().map(|v| v as f32);
    let (img_aspect, rect_aspect) = (w / h.max(1.0), rect.width() / rect.height().max(1.0));
    if img_aspect > rect_aspect {
        let visible = rect_aspect / img_aspect;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - visible) / 2.0, 0.0),
            egui::pos2((1.0 + visible) / 2.0, 1.0),
        )
    } else {
        let visible = img_aspect / rect_aspect;
        egui::Rect::from_min_max(
            egui::pos2(0.0, (1.0 - visible) / 2.0),
            egui::pos2(1.0, (1.0 + visible) / 2.0),
        )
    }
}

/// Paints a thumbnail of `path` into `rect`: a shimmer skeleton while it loads, then the photo
/// fading in over it, or the file name when the file cannot be shown.
pub fn paint_photo(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    path: &Path,
    thumbs: &mut Thumbnails,
    rt: &Runtime,
    radius: u8,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let corner = egui::CornerRadius::same(radius);
    let ctx = ui.ctx().clone();
    if let Some(texture) = thumbs.get(&ctx, rt, path) {
        let shown = anim::appear(&ctx, egui::Id::new(("thumb", path)), 0.0, anim::BASE);
        if shown < 1.0 {
            ui.painter().rect_filled(rect, corner, theme::SKELETON);
        }
        paint_cover(ui, rect, &texture, radius, shown);
    } else if thumbs.is_loading(path) {
        effects::shimmer(ui.painter(), rect, f32::from(radius), anim::now(&ctx));
        anim::smooth(&ctx);
    } else {
        ui.painter().rect_filled(rect, corner, theme::SKELETON);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let galley = ui.painter().layout(
            name,
            theme::font_regular(11.0),
            theme::MUTED,
            rect.width() - 8.0,
        );
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, theme::MUTED);
    }
}
