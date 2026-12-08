use std::collections::{BTreeMap, HashSet};
use wedding_core::photos::Orientation;
use wedding_core::photos::slot_assignment::{ClassifiedPhoto, assign_photos, parse_image_slots};

/// Creates photos with increasing ids and upload order, like the TS test's counter.
#[derive(Default)]
struct Photos {
    list: Vec<ClassifiedPhoto>,
}

impl Photos {
    fn add(&mut self, theme: &str, quality: i32, orientation: Orientation) -> String {
        let n = self.list.len() as u32 + 1;
        let id = format!("p{n}");
        self.list.push(ClassifiedPhoto { id: id.clone(), theme: theme.into(), quality, orientation, order: n });
        id
    }

    fn add_many(&mut self, count: usize, theme: &str, quality: i32) {
        for _ in 0..count {
            self.add(theme, quality, Orientation::Portrait);
        }
    }

    fn theme_of(&self, id: &str) -> &str {
        &self.list.iter().find(|p| p.id == id).expect("known photo").theme
    }
}

fn slot_names(per_slide: &[usize]) -> Vec<String> {
    per_slide
        .iter()
        .enumerate()
        .flat_map(|(s, &count)| (0..count).map(move |i| format!("s{:02}_photo_{}", s + 1, i + 1)))
        .collect()
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn parses_slot_names_sorts_by_slide_and_index_flags_non_conforming_names() {
    let parsed = parse_image_slots(&names(&["s02_photo_1", "anh_bia", "s01_photo_2_ngang", "s01_photo_1_doc"]));
    let sorted: Vec<&str> = parsed.slots.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(sorted, vec!["s01_photo_1_doc", "s01_photo_2_ngang", "s02_photo_1", "anh_bia"]);
    assert_eq!(parsed.slots[0].orientation, Some(Orientation::Portrait));
    assert_eq!(parsed.slots[1].orientation, Some(Orientation::Landscape));
    assert_eq!(parsed.warnings.len(), 1);
}

#[test]
fn a_theme_that_exactly_fits_a_slide_stays_on_that_slide() {
    let mut photos = Photos::default();
    for theme in ["biển", "áo dài", "biển", "áo dài", "biển", "áo dài"] {
        photos.add(theme, 5, Orientation::Portrait);
    }
    let slots = parse_image_slots(&slot_names(&[3, 3])).slots;
    let result = assign_photos(&slots, &photos.list);
    let themes = |slide: &[&str]| -> Vec<String> { slide.iter().map(|s| photos.theme_of(&result.assignments[*s]).to_string()).collect() };
    let slide1 = themes(&["s01_photo_1", "s01_photo_2", "s01_photo_3"]);
    let slide2 = themes(&["s02_photo_1", "s02_photo_2", "s02_photo_3"]);
    assert_eq!(slide1.iter().collect::<HashSet<_>>().len(), 1);
    assert_eq!(slide2.iter().collect::<HashSet<_>>().len(), 1);
    assert_ne!(slide1[0], slide2[0]);
    assert!(result.unused.is_empty());
    assert!(result.empty_slots.is_empty());
}

#[test]
fn a_theme_larger_than_a_slide_finishes_on_the_next_slide_before_another_theme_starts() {
    let mut photos = Photos::default();
    photos.add_many(5, "váy cưới", 5);
    photos.add_many(3, "studio", 5);
    let slots = parse_image_slots(&slot_names(&[4, 4])).slots;
    let result = assign_photos(&slots, &photos.list);
    let sequence: Vec<&str> = slots.iter().map(|s| photos.theme_of(&result.assignments[&s.name])).collect();
    assert_eq!(sequence, vec!["váy cưới", "váy cưới", "váy cưới", "váy cưới", "váy cưới", "studio", "studio", "studio"]);
}

#[test]
fn with_more_photos_than_slots_every_theme_gets_slots_in_proportion_to_its_size() {
    // Real-world case: 30 photos in 4 themes (13/11/4/2), 12 slots, quality 8 vs 9 must not wipe out a theme.
    let mut photos = Photos::default();
    photos.add_many(4, "cúp ngực", 8);
    photos.add_many(13, "com lê trắng", 8);
    photos.add_many(11, "váy bồng", 9);
    photos.add_many(2, "com lê đen", 8);
    let slots = parse_image_slots(&slot_names(&[4, 4, 4])).slots;
    let result = assign_photos(&slots, &photos.list);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in result.assignments.values() {
        *counts.entry(photos.theme_of(id)).or_default() += 1;
    }
    // 12 * 13/30 = 5.2, 12 * 11/30 = 4.4, 12 * 4/30 = 1.6, 12 * 2/30 = 0.8 -> 5, 4, 2, 1
    assert_eq!(counts, BTreeMap::from([("com lê trắng", 5), ("váy bồng", 4), ("cúp ngực", 2), ("com lê đen", 1)]));
    assert_eq!(result.unused.len(), 18);
}

#[test]
fn extra_photos_are_dropped_by_lowest_quality_and_reported_as_unused() {
    let mut photos = Photos::default();
    let ids: Vec<String> = [9, 2, 8, 1, 7].into_iter().map(|q| photos.add("a", q, Orientation::Portrait)).collect();
    let slots = parse_image_slots(&slot_names(&[3])).slots;
    let result = assign_photos(&slots, &photos.list);
    let mut assigned: Vec<&String> = result.assignments.values().collect();
    assigned.sort();
    let mut expected = vec![&ids[0], &ids[2], &ids[4]];
    expected.sort();
    assert_eq!(assigned, expected);
    assert_eq!(result.unused, vec![ids[1].clone(), ids[3].clone()]);
    assert_eq!(result.assignments["s01_photo_1"], ids[0], "best photo goes to the first slot");
}

#[test]
fn fewer_photos_than_slots_leaves_trailing_slots_empty() {
    let mut photos = Photos::default();
    photos.add_many(2, "a", 5);
    let slots = parse_image_slots(&slot_names(&[2, 2])).slots;
    assert_eq!(assign_photos(&slots, &photos.list).empty_slots, names(&["s02_photo_1", "s02_photo_2"]));
}

#[test]
fn orientation_hints_receive_matching_photos_within_the_slide() {
    let mut photos = Photos::default();
    let portrait = photos.add("a", 9, Orientation::Portrait);
    let landscape = photos.add("a", 8, Orientation::Landscape);
    let slots = parse_image_slots(&names(&["s01_photo_1_ngang", "s01_photo_2_doc"])).slots;
    let result = assign_photos(&slots, &photos.list);
    assert_eq!(result.assignments["s01_photo_1_ngang"], landscape);
    assert_eq!(result.assignments["s01_photo_2_doc"], portrait);
}
