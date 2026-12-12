//! Fonts: Helvetica Neue (Regular, Medium, Bold) from the system collection for all text, or Avenir
//! Next when that collection is unusable, with Arial Unicode and Apple Symbols behind it for symbols
//! such as ✓ ⟳ ⚠. A face is used only when the file has it by name and it covers Vietnamese;
//! otherwise everything falls back to Arial Unicode, and egui's bundled fonts stay last so the app
//! renders on a machine without any of these files. (San Francisco ships only as a variable font,
//! which egui's rasteriser renders in a single weight, so it cannot give the three weights.)
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

pub const MEDIUM: &str = "medium";
pub const BOLD: &str = "bold";

const REGULAR: &str = "regular";
/// Font collections to try in order, each with the faces for regular, medium and bold text.
const SANS_COLLECTIONS: [(&str, [(&str, &str); 3]); 2] = [
    (
        "/System/Library/Fonts/HelveticaNeue.ttc",
        [
            (REGULAR, "HelveticaNeue"),
            (MEDIUM, "HelveticaNeue-Medium"),
            (BOLD, "HelveticaNeue-Bold"),
        ],
    ),
    (
        "/System/Library/Fonts/Avenir Next.ttc",
        [
            (REGULAR, "AvenirNext-Regular"),
            (MEDIUM, "AvenirNext-Medium"),
            (BOLD, "AvenirNext-DemiBold"),
        ],
    ),
];
const UNICODE_FONTS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/Library/Fonts/Arial Unicode.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];
/// Symbols such as ⟳ and ⏳ that Arial Unicode lacks.
const SYMBOL_FONTS: &[&str] = &["/System/Library/Fonts/Apple Symbols.ttf"];

/// Every letter with a diacritic the app must render (Vietnamese vowels with tone marks and đ).
const VIETNAMESE_PROBE: &str = "Thuý Nga, Trần Dương, Lễ Vu Quy, ngày 18 tháng 11 năm Bính Ngọ, Đọc nội dung & chọn ảnh \
     àáảãạăằắẳẵặâầấẩẫậèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵđ \
     ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴĐ";

fn postscript_name(face: &ttf_parser::Face<'_>) -> Option<String> {
    face.names()
        .into_iter()
        .filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
        .find_map(|n| {
            // Older collections store the name only as a Macintosh (single-byte) record, which
            // ttf-parser does not decode; PostScript names are ASCII.
            n.to_string().or_else(|| {
                (n.platform_id == ttf_parser::PlatformId::Macintosh && n.name.is_ascii())
                    .then(|| String::from_utf8_lossy(n.name).into_owned())
            })
        })
}

fn covers(face: &ttf_parser::Face<'_>, text: &str) -> bool {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| face.glyph_index(c).is_some())
}

/// Index of the face called `postscript` in a font file, if it has every Vietnamese letter.
pub fn find_face(data: &[u8], postscript: &str) -> Option<u32> {
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    (0..count).find(|index| {
        ttf_parser::Face::parse(data, *index).is_ok_and(|face| {
            postscript_name(&face).as_deref() == Some(postscript) && covers(&face, VIETNAMESE_PROBE)
        })
    })
}

fn load_first(paths: &[&str]) -> Option<(String, Vec<u8>)> {
    paths
        .iter()
        .find_map(|p| std::fs::read(p).ok().map(|bytes| (p.to_string(), bytes)))
}

/// The three weights of one collection, or `None` when any is missing or lacks Vietnamese.
fn faces_of(path: &str, faces: &[(&'static str, &str)]) -> Option<Vec<(&'static str, FontData)>> {
    let bytes = std::fs::read(path)
        .map_err(|e| eprintln!("[font] Không đọc được {path}: {e}"))
        .ok()?;
    let Some(indexes) = faces
        .iter()
        .map(|(_, postscript)| find_face(&bytes, postscript))
        .collect::<Option<Vec<u32>>>()
    else {
        eprintln!("[font] {path} thiếu kiểu chữ hoặc thiếu chữ tiếng Việt, bỏ qua.");
        return None;
    };
    // One copy of the collection shared by the three faces, kept for the lifetime of the app.
    let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    Some(
        faces
            .iter()
            .zip(indexes)
            .map(|((family, postscript), index)| {
                eprintln!("[font] {family}: {postscript} ({path} #{index})");
                let mut data = FontData::from_static(bytes);
                data.index = index;
                (*family, data)
            })
            .collect(),
    )
}

/// The first usable collection; empty when none is (everything then uses Arial Unicode).
fn sans_faces() -> Vec<(&'static str, FontData)> {
    SANS_COLLECTIONS
        .iter()
        .find_map(|(path, faces)| faces_of(path, faces))
        .unwrap_or_else(|| {
            eprintln!("[font] Không có font sans nào dùng được, dùng Arial Unicode.");
            Vec::new()
        })
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Fallbacks behind the text face of every family: Unicode, symbols, then egui's own fonts.
    let mut fallbacks = Vec::new();
    for (name, paths) in [("unicode", UNICODE_FONTS), ("symbols", SYMBOL_FONTS)] {
        match load_first(paths) {
            Some((path, bytes)) => {
                eprintln!("[font] {name}: {path}");
                fonts
                    .font_data
                    .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
                fallbacks.push(name.to_string());
            }
            None => eprintln!("[font] Không tìm thấy font {name} ({})", paths.join(", ")),
        }
    }
    fallbacks.extend(defaults);
    let sans = sans_faces();
    let family = |face: &str| -> Vec<String> {
        sans.iter()
            .find(|(name, _)| *name == face)
            .map(|(name, _)| name.to_string())
            .into_iter()
            .chain(fallbacks.iter().cloned())
            .collect()
    };
    let (regular, medium, bold) = (family(REGULAR), family(MEDIUM), family(BOLD));
    for (name, data) in &sans {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(data.clone()));
    }
    fonts
        .families
        .insert(FontFamily::Proportional, regular.clone());
    fonts.families.insert(FontFamily::Monospace, regular);
    fonts
        .families
        .insert(FontFamily::Name(MEDIUM.into()), medium);
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_collections_have_three_vietnamese_weights_or_are_skipped() {
        for (path, faces) in SANS_COLLECTIONS {
            // On a Mac without the collection the app falls back to the next one; nothing to check.
            let Ok(data) = std::fs::read(path) else {
                continue;
            };
            let indexes: Vec<Option<u32>> = faces.iter().map(|(_, name)| find_face(&data, name)).collect();
            assert!(indexes.iter().all(Option::is_some), "{path}: {indexes:?}");
            assert_eq!(find_face(&data, "NoSuchFace-Regular"), None);
        }
    }

    #[test]
    fn garbage_is_not_a_font() {
        assert_eq!(find_face(b"not a font", "HelveticaNeue"), None);
    }
}
