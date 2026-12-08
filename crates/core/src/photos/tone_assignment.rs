//! Assigns customer photos to template slots by colour tone first (globally optimal, Hungarian
//! algorithm). Theme grouping, quality and orientation only break ties between equally fitting photos.
use super::Orientation;
use super::slot_assignment::{ClassifiedPhoto, ImageSlot, group_by_slide};
use super::tone::{Tone, describe_tone, is_tone_mismatch, tone_distance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TonedSlot {
    #[serde(flatten)]
    pub slot: ImageSlot,
    pub tone: Option<Tone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TonedPhoto {
    #[serde(flatten)]
    pub photo: ClassifiedPhoto,
    pub tone: Tone,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToneAssignmentResult {
    pub assignments: BTreeMap<String, String>,
    pub unused: Vec<String>,
    pub empty_slots: Vec<String>,
    /// slot -> reason, for slots whose photo still differs in tone from the sample.
    pub tone_mismatch: BTreeMap<String, String>,
}

/// Distances within this margin count as "equally fitting", so theme/quality decide.
const TIE_MARGIN: f64 = 0.04;

/// Cost of putting a photo in a slot: tone first, tiny tie-breakers after.
pub fn placement_cost(slot: &TonedSlot, photo: &TonedPhoto) -> f64 {
    let tone = slot.tone.as_ref().map_or(0.0, |t| tone_distance(t, &photo.tone));
    let orientation = match slot.slot.orientation {
        Some(o) if photo.photo.orientation != Orientation::Square && o != photo.photo.orientation => 0.03,
        _ => 0.0,
    };
    let quality = f64::from(10 - photo.photo.quality) * 0.002;
    tone + orientation + quality
}

/// Minimum-cost assignment of rows (slots) to columns (photos), rows <= columns.
/// Classic O(n^2 m) Hungarian algorithm with potentials; returns the column for each row.
/// With more rows than columns (outside the contract) no row is assigned.
pub fn hungarian(cost: &[Vec<f64>]) -> Vec<Option<usize>> {
    let n = cost.len();
    let m = cost.first().map_or(0, Vec::len);
    if n == 0 || m == 0 {
        return Vec::new();
    }
    if n > m {
        return vec![None; n];
    }
    let at = |i: usize, j: usize| cost[i].get(j).copied().unwrap_or(f64::INFINITY);
    let mut u = vec![0.0f64; n + 1];
    let mut v = vec![0.0f64; m + 1];
    let mut p = vec![0usize; m + 1]; // p[j] = row matched to column j (1-based), 0 = none
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![f64::INFINITY; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0usize;
            for j in 1..=m {
                if used[j] {
                    continue;
                }
                let cur = at(i0 - 1, j - 1) - u[i0] - v[j];
                if cur < minv[j] {
                    minv[j] = cur;
                    way[j] = j0;
                }
                if minv[j] < delta {
                    delta = minv[j];
                    j1 = j;
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            // No reachable free column (only with infinite or NaN costs): stop instead of looping forever.
            if p[j0] == 0 || j0 == 0 {
                break;
            }
        }
        if j0 == 0 {
            continue;
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut row_to_col = vec![None; n];
    for j in 1..=m {
        if p[j] != 0 {
            row_to_col[p[j] - 1] = Some(j - 1);
        }
    }
    row_to_col
}

pub fn assign_photos_by_tone(slots: &[TonedSlot], photos: &[TonedPhoto]) -> ToneAssignmentResult {
    let mut assignments: BTreeMap<String, String> = BTreeMap::new();
    if !slots.is_empty() && !photos.is_empty() {
        // Hungarian needs rows <= columns: with fewer photos than slots, the best-fitting slots get them.
        let rows_are_slots = slots.len() <= photos.len();
        let cost: Vec<Vec<f64>> = if rows_are_slots {
            slots.iter().map(|s| photos.iter().map(|p| placement_cost(s, p)).collect()).collect()
        } else {
            photos.iter().map(|p| slots.iter().map(|s| placement_cost(s, p)).collect()).collect()
        };
        for (row, col) in hungarian(&cost).into_iter().enumerate() {
            let Some(col) = col else { continue };
            let (slot, photo) = if rows_are_slots { (&slots[row], &photos[col]) } else { (&slots[col], &photos[row]) };
            assignments.insert(slot.slot.name.clone(), photo.photo.id.clone());
        }
        group_themes_within_ties(slots, photos, &mut assignments);
    }

    let used: HashSet<&str> = assignments.values().map(String::as_str).collect();
    let by_id: HashMap<&str, &TonedPhoto> = photos.iter().map(|p| (p.photo.id.as_str(), p)).collect();
    let mut tone_mismatch = BTreeMap::new();
    for slot in slots {
        let photo = assignments.get(&slot.slot.name).and_then(|id| by_id.get(id.as_str()));
        if let (Some(photo), Some(slot_tone)) = (photo, slot.tone.as_ref()) {
            if is_tone_mismatch(slot_tone, &photo.tone) {
                tone_mismatch.insert(
                    slot.slot.name.clone(),
                    format!("Mẫu: {} · ảnh này: {}", describe_tone(slot_tone), describe_tone(&photo.tone)),
                );
            }
        }
    }
    let mut unused_photos: Vec<&TonedPhoto> = photos.iter().filter(|p| !used.contains(p.photo.id.as_str())).collect();
    unused_photos.sort_by_key(|p| p.photo.order);
    let unused = unused_photos.into_iter().map(|p| p.photo.id.clone()).collect();
    let empty_slots = slots
        .iter()
        .filter(|s| assignments.get(&s.slot.name).is_none_or(String::is_empty))
        .map(|s| s.slot.name.clone())
        .collect();
    ToneAssignmentResult { assignments, unused, empty_slots, tone_mismatch }
}

/// Tie-break pass: inside each section, a photo whose theme differs from the section's main theme is
/// swapped for an unused photo of that main theme when the swap keeps the slot's fit within TIE_MARGIN.
fn group_themes_within_ties(slots: &[TonedSlot], photos: &[TonedPhoto], assignments: &mut BTreeMap<String, String>) {
    let by_id: HashMap<&str, &TonedPhoto> = photos.iter().map(|p| (p.photo.id.as_str(), p)).collect();
    for section_slots in group_by_slide(slots, |s| s.slot.slide) {
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for s in &section_slots {
            let Some(photo) = assignments.get(&s.slot.name).and_then(|id| by_id.get(id.as_str())) else { continue };
            match counts.iter_mut().find(|(t, _)| *t == photo.photo.theme) {
                Some((_, n)) => *n += 1,
                None => counts.push((photo.photo.theme.as_str(), 1)),
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1));
        let Some(&(main_theme, _)) = counts.first() else { continue };
        for slot in section_slots {
            let Some(current) = assignments.get(&slot.slot.name).and_then(|id| by_id.get(id.as_str())).copied() else { continue };
            if current.photo.theme == main_theme {
                continue;
            }
            let used_ids: HashSet<&str> = assignments.values().map(String::as_str).collect();
            let current_cost = placement_cost(slot, current);
            let mut candidates: Vec<(&TonedPhoto, f64)> = photos
                .iter()
                .filter(|p| !used_ids.contains(p.photo.id.as_str()) && p.photo.theme == main_theme)
                .map(|p| (p, placement_cost(slot, p)))
                .filter(|(_, cost)| *cost <= current_cost + TIE_MARGIN)
                .collect();
            candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            if let Some((replacement, _)) = candidates.first() {
                let id = replacement.photo.id.clone();
                assignments.insert(slot.slot.name.clone(), id);
            }
        }
    }
}
