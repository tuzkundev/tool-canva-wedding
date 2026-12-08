use std::collections::{BTreeMap, HashSet};
use wedding_core::photos::Orientation;
use wedding_core::photos::slot_assignment::{ClassifiedPhoto, ImageSlot};
use wedding_core::photos::tone::Tone;
use wedding_core::photos::tone_assignment::{TonedPhoto, TonedSlot, assign_photos_by_tone, hungarian};

fn tone(mono: bool, brightness: f64, warmth: f64) -> Tone {
    Tone { mono, saturation: if mono { 0.02 } else { 0.3 }, brightness, warmth, colorfulness: if mono { 0.02 } else { 0.4 } }
}

fn bw_dark() -> Tone {
    tone(true, 0.25, 0.0)
}
fn colour_light() -> Tone {
    tone(false, 0.8, 0.02)
}
fn colour_warm() -> Tone {
    tone(false, 0.5, 0.15)
}

#[derive(Default)]
struct Photos {
    list: Vec<TonedPhoto>,
}

impl Photos {
    fn add(&mut self, t: Tone, theme: &str) -> String {
        let n = self.list.len() as u32 + 1;
        let id = format!("p{n}");
        self.list.push(TonedPhoto {
            photo: ClassifiedPhoto { id: id.clone(), theme: theme.into(), quality: 8, orientation: Orientation::Portrait, order: n },
            tone: t,
        });
        id
    }
}

fn slot(name: &str, slide: u32, t: Option<Tone>) -> TonedSlot {
    TonedSlot { slot: ImageSlot { name: name.into(), slide, index: 1, orientation: None, conforming: true }, tone: t }
}

#[test]
fn hungarian_finds_the_global_optimum_where_greedy_would_not() {
    // Greedy row-by-row would take column 0 for row 0 (cost 1) and then pay 10 for row 1.
    assert_eq!(hungarian(&[vec![1.0, 2.0], vec![1.0, 10.0]]), vec![Some(1), Some(0)]);
    assert_eq!(hungarian(&[vec![5.0, 1.0, 9.0], vec![2.0, 8.0, 7.0]]), vec![Some(1), Some(0)]);
}

#[test]
fn black_and_white_slots_get_the_black_and_white_photos_colour_slots_get_colour() {
    let mut photos = Photos::default();
    let ids = [photos.add(colour_light(), "a"), photos.add(bw_dark(), "a"), photos.add(colour_warm(), "a"), photos.add(bw_dark(), "a")];
    let slots = [slot("s01_photo_1", 1, Some(bw_dark())), slot("s01_photo_2", 1, Some(bw_dark())), slot("s02_photo_1", 2, Some(colour_warm()))];
    let result = assign_photos_by_tone(&slots, &photos.list);
    assert_eq!(
        HashSet::from([&result.assignments["s01_photo_1"], &result.assignments["s01_photo_2"]]),
        HashSet::from([&ids[1], &ids[3]])
    );
    assert_eq!(result.assignments["s02_photo_1"], ids[2]);
    assert!(result.tone_mismatch.is_empty());
    assert_eq!(result.unused, vec![ids[0].clone()]);
}

#[test]
fn without_a_matching_photo_the_nearest_one_is_used_and_flagged_with_a_reason() {
    let mut photos = Photos::default();
    photos.add(colour_light(), "a");
    photos.add(colour_warm(), "a");
    let result = assign_photos_by_tone(&[slot("s01_photo_1", 1, Some(bw_dark()))], &photos.list);
    assert!(result.assignments.contains_key("s01_photo_1"));
    assert!(result.tone_mismatch["s01_photo_1"].starts_with("Mẫu: đen trắng, tối · ảnh này: màu"));
}

#[test]
fn among_equally_fitting_photos_the_section_keeps_one_theme() {
    let mut photos = Photos::default();
    for theme in ["áo dài", "váy", "váy", "áo dài"] {
        photos.add(bw_dark(), theme);
    }
    let slots = [slot("s01_photo_1", 1, Some(bw_dark())), slot("s01_photo_2", 1, Some(bw_dark()))];
    let result = assign_photos_by_tone(&slots, &photos.list);
    let themes: HashSet<&str> = result
        .assignments
        .values()
        .map(|id| photos.list.iter().find(|p| &p.photo.id == id).expect("known photo").photo.theme.as_str())
        .collect();
    assert_eq!(themes.len(), 1);
}

#[test]
fn fewer_photos_than_slots_best_fitting_slots_are_filled_the_rest_stay_empty() {
    let mut photos = Photos::default();
    let id = photos.add(bw_dark(), "a");
    let result = assign_photos_by_tone(&[slot("a", 1, Some(colour_light())), slot("b", 1, Some(bw_dark()))], &photos.list);
    assert_eq!(result.assignments, BTreeMap::from([("b".to_string(), id)]));
    assert_eq!(result.empty_slots, vec!["a"]);
}
