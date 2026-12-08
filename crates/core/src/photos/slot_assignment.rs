//! Assigns classified photos to Canva image slots named "sNN_photo_M[_doc|_v|_ngang|_h]".
//! Rules (from the user): keep photos of one theme together, finish a theme before starting another,
//! spill leftovers of a theme onto the next slide. When there are more photos than slots, slots are
//! shared between themes in proportion to their photo counts and each theme keeps its best photos.
use super::Orientation;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSlot {
    pub name: String,
    pub slide: u32,
    pub index: u32,
    /// Only `Portrait` or `Landscape` (from the "_doc"/"_v" or "_ngang"/"_h" suffix).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
    pub conforming: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedPhoto {
    pub id: String,
    pub theme: String,
    pub quality: i32,
    pub orientation: Orientation,
    /// Upload order, used to keep results stable on ties.
    pub order: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotAssignmentResult {
    pub assignments: BTreeMap<String, String>,
    pub unused: Vec<String>,
    pub empty_slots: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedSlots {
    pub slots: Vec<ImageSlot>,
    pub warnings: Vec<String>,
}

static SLOT_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^s([0-9]+)_photo_([0-9]+)(?:_(doc|v|ngang|h))?$").expect("valid regex"));
const NON_CONFORMING_SLIDE_BASE: u32 = 100_000;

pub fn parse_image_slots(field_names: &[String]) -> ParsedSlots {
    let mut warnings = Vec::new();
    let mut slots: Vec<ImageSlot> = field_names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let Some(caps) = SLOT_PATTERN.captures(name) else {
                warnings.push(format!("Ô ảnh \"{name}\" không theo quy ước sNN_photo_M, sẽ được xếp sau cùng."));
                return ImageSlot {
                    name: name.clone(),
                    slide: NON_CONFORMING_SLIDE_BASE.saturating_add(i as u32),
                    index: 1,
                    orientation: None,
                    conforming: false,
                };
            };
            let orientation = match caps.get(3).map(|m| m.as_str().to_lowercase()).as_deref() {
                Some("doc" | "v") => Some(Orientation::Portrait),
                Some("ngang" | "h") => Some(Orientation::Landscape),
                _ => None,
            };
            ImageSlot {
                name: name.clone(),
                slide: caps[1].parse().unwrap_or(u32::MAX),
                index: caps[2].parse().unwrap_or(u32::MAX),
                orientation,
                conforming: true,
            }
        })
        .collect();
    slots.sort_by(|a, b| a.slide.cmp(&b.slide).then(a.index.cmp(&b.index)));
    ParsedSlots { slots, warnings }
}

fn by_quality(a: &ClassifiedPhoto, b: &ClassifiedPhoto) -> std::cmp::Ordering {
    b.quality.cmp(&a.quality).then(a.order.cmp(&b.order))
}

/// Groups photos by theme in order of first appearance (photos taken in upload order).
fn group_by_theme(photos: &[ClassifiedPhoto]) -> Vec<(String, Vec<ClassifiedPhoto>)> {
    let mut sorted = photos.to_vec();
    sorted.sort_by_key(|p| p.order);
    let mut groups: Vec<(String, Vec<ClassifiedPhoto>)> = Vec::new();
    for photo in sorted {
        match groups.iter_mut().find(|(theme, _)| *theme == photo.theme) {
            Some((_, list)) => list.push(photo),
            None => groups.push((photo.theme.clone(), vec![photo])),
        }
    }
    groups
}

/// Picks `capacity` photos: each theme gets slots proportional to its size (largest-remainder method,
/// ties to the larger then earlier theme) and keeps its highest-quality photos.
pub fn select_photos(photos: &[ClassifiedPhoto], capacity: usize) -> Vec<ClassifiedPhoto> {
    if photos.len() <= capacity {
        return photos.to_vec();
    }
    struct Theme {
        list: Vec<ClassifiedPhoto>,
        quota: usize,
        remainder: f64,
        first_seen: usize,
    }
    let mut themes: Vec<Theme> = group_by_theme(photos)
        .into_iter()
        .enumerate()
        .map(|(first_seen, (_, mut list))| {
            let exact = (capacity as f64 * list.len() as f64) / photos.len() as f64;
            list.sort_by(by_quality);
            Theme { list, quota: exact.floor() as usize, remainder: exact - exact.floor(), first_seen }
        })
        .collect();
    let mut left = capacity.saturating_sub(themes.iter().map(|t| t.quota).sum());
    let mut by_remainder: Vec<usize> = (0..themes.len()).collect();
    by_remainder.sort_by(|&a, &b| {
        let (a, b) = (&themes[a], &themes[b]);
        b.remainder
            .partial_cmp(&a.remainder)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.list.len().cmp(&a.list.len()))
            .then(a.first_seen.cmp(&b.first_seen))
    });
    for i in by_remainder {
        if left == 0 {
            break;
        }
        let theme = &mut themes[i];
        if theme.quota < theme.list.len() {
            theme.quota += 1;
            left -= 1;
        }
    }
    themes.into_iter().flat_map(|t| t.list.into_iter().take(t.quota)).collect()
}

/// Theme with the photos still to place, in order of first appearance.
type ThemeQueues = Vec<(String, VecDeque<ClassifiedPhoto>)>;

fn pick_theme(themes: &ThemeQueues, free: usize) -> Option<usize> {
    let candidates: Vec<usize> = (0..themes.len()).filter(|&i| !themes[i].1.is_empty()).collect();
    if candidates.is_empty() {
        return None;
    }
    if let Some(&exact) = candidates.iter().find(|&&i| themes[i].1.len() == free) {
        return Some(exact);
    }
    let mut larger: Vec<usize> = candidates.iter().copied().filter(|&i| themes[i].1.len() > free).collect();
    larger.sort_by_key(|&i| themes[i].1.len());
    if let Some(&first) = larger.first() {
        return Some(first);
    }
    let mut all = candidates;
    all.sort_by(|&a, &b| themes[b].1.len().cmp(&themes[a].1.len()));
    all.first().copied()
}

/// Groups slots by slide, in slot order.
pub(crate) fn group_by_slide<T, F: Fn(&T) -> u32>(slots: &[T], slide_of: F) -> Vec<Vec<&T>> {
    let mut slides: Vec<(u32, Vec<&T>)> = Vec::new();
    for slot in slots {
        let slide = slide_of(slot);
        match slides.iter_mut().find(|(s, _)| *s == slide) {
            Some((_, list)) => list.push(slot),
            None => slides.push((slide, vec![slot])),
        }
    }
    slides.into_iter().map(|(_, list)| list).collect()
}

pub fn assign_photos(slots: &[ImageSlot], photos: &[ClassifiedPhoto]) -> SlotAssignmentResult {
    let selected = select_photos(photos, slots.len());
    let selected_ids: HashSet<&str> = selected.iter().map(|p| p.id.as_str()).collect();
    let mut unused_photos: Vec<&ClassifiedPhoto> = photos.iter().filter(|p| !selected_ids.contains(p.id.as_str())).collect();
    unused_photos.sort_by_key(|p| p.order);
    let unused = unused_photos.into_iter().map(|p| p.id.clone()).collect();

    // Theme groups, best photo first; theme order = order of first appearance (for stable ties).
    let mut themes: ThemeQueues = group_by_theme(&selected)
        .into_iter()
        .map(|(theme, mut list)| {
            list.sort_by(by_quality);
            (theme, VecDeque::from(list))
        })
        .collect();

    let mut result = SlotAssignmentResult::default();
    let mut current: Option<usize> = None;
    for slide_slots in group_by_slide(slots, |s| s.slide) {
        let mut picks: Vec<ClassifiedPhoto> = Vec::new();
        while picks.len() < slide_slots.len() {
            if current.is_none_or(|i| themes[i].1.is_empty()) {
                current = pick_theme(&themes, slide_slots.len() - picks.len());
            }
            let Some(photo) = current.and_then(|i| themes[i].1.pop_front()) else { break };
            picks.push(photo);
        }
        place_on_slide(&slide_slots, picks, &mut result);
    }
    result.unused = unused;
    result
}

/// Puts the slide's photos into its slots, honouring orientation hints first.
fn place_on_slide(slide_slots: &[&ImageSlot], picks: Vec<ClassifiedPhoto>, result: &mut SlotAssignmentResult) {
    let mut remaining = picks;
    let mut open: Vec<&ImageSlot> = Vec::new();
    for &slot in slide_slots {
        let Some(orientation) = slot.orientation else {
            open.push(slot);
            continue;
        };
        match remaining.iter().position(|p| p.orientation == orientation) {
            Some(i) => {
                let photo = remaining.remove(i);
                result.assignments.insert(slot.name.clone(), photo.id);
            }
            None => open.push(slot),
        }
    }
    open.sort_by_key(|s| s.index);
    let mut remaining = VecDeque::from(remaining);
    for slot in open {
        match remaining.pop_front() {
            Some(photo) => {
                result.assignments.insert(slot.name.clone(), photo.id);
            }
            None => result.empty_slots.push(slot.name.clone()),
        }
    }
}
