import { test } from 'node:test';
import assert from 'node:assert/strict';
import { assignPhotos, parseImageSlots, type ClassifiedPhoto } from '../src/photos/slot-assignment.ts';

let counter = 0;
const photo = (theme: string, quality = 5, orientation: ClassifiedPhoto['orientation'] = 'portrait'): ClassifiedPhoto => {
  counter++;
  return { id: `p${counter}`, theme, quality, orientation, order: counter };
};
const slotNames = (perSlide: number[]) =>
  perSlide.flatMap((count, s) => Array.from({ length: count }, (_, i) => `s${String(s + 1).padStart(2, '0')}_photo_${i + 1}`));
const themeOf = (photos: ClassifiedPhoto[], id: string) => photos.find((p) => p.id === id)!.theme;

test('parses slot names, sorts by slide and index, flags non-conforming names', () => {
  const { slots, warnings } = parseImageSlots(['s02_photo_1', 'anh_bia', 's01_photo_2_ngang', 's01_photo_1_doc']);
  assert.deepEqual(slots.map((s) => s.name), ['s01_photo_1_doc', 's01_photo_2_ngang', 's02_photo_1', 'anh_bia']);
  assert.equal(slots[0].orientation, 'portrait');
  assert.equal(slots[1].orientation, 'landscape');
  assert.equal(warnings.length, 1);
});

test('a theme that exactly fits a slide stays on that slide', () => {
  const photos = [photo('biển'), photo('áo dài'), photo('biển'), photo('áo dài'), photo('biển'), photo('áo dài')];
  const { slots } = parseImageSlots(slotNames([3, 3]));
  const { assignments, unused, emptySlots } = assignPhotos(slots, photos);
  const slide1 = ['s01_photo_1', 's01_photo_2', 's01_photo_3'].map((s) => themeOf(photos, assignments[s]));
  const slide2 = ['s02_photo_1', 's02_photo_2', 's02_photo_3'].map((s) => themeOf(photos, assignments[s]));
  assert.equal(new Set(slide1).size, 1);
  assert.equal(new Set(slide2).size, 1);
  assert.notEqual(slide1[0], slide2[0]);
  assert.deepEqual(unused, []);
  assert.deepEqual(emptySlots, []);
});

test('a theme larger than a slide finishes on the next slide before another theme starts', () => {
  const photos = [...Array.from({ length: 5 }, () => photo('váy cưới')), ...Array.from({ length: 3 }, () => photo('studio'))];
  const { slots } = parseImageSlots(slotNames([4, 4]));
  const { assignments } = assignPhotos(slots, photos);
  const sequence = slots.map((s) => themeOf(photos, assignments[s.name]));
  assert.deepEqual(sequence, ['váy cưới', 'váy cưới', 'váy cưới', 'váy cưới', 'váy cưới', 'studio', 'studio', 'studio']);
});

test('with more photos than slots, every theme gets slots in proportion to its size', () => {
  // Real-world case: 30 photos in 4 themes (13/11/4/2), 12 slots, quality 8 vs 9 must not wipe out a theme.
  const photos = [
    ...Array.from({ length: 4 }, () => photo('cúp ngực', 8)),
    ...Array.from({ length: 13 }, () => photo('com lê trắng', 8)),
    ...Array.from({ length: 11 }, () => photo('váy bồng', 9)),
    ...Array.from({ length: 2 }, () => photo('com lê đen', 8)),
  ];
  const { slots } = parseImageSlots(slotNames([4, 4, 4]));
  const { assignments, unused } = assignPhotos(slots, photos);
  const counts: Record<string, number> = {};
  for (const id of Object.values(assignments)) counts[themeOf(photos, id)] = (counts[themeOf(photos, id)] ?? 0) + 1;
  // 12 * 13/30 = 5.2, 12 * 11/30 = 4.4, 12 * 4/30 = 1.6, 12 * 2/30 = 0.8 -> 5, 4, 2, 1
  assert.deepEqual(counts, { 'com lê trắng': 5, 'váy bồng': 4, 'cúp ngực': 2, 'com lê đen': 1 });
  assert.equal(unused.length, 18);
});

test('extra photos are dropped by lowest quality and reported as unused', () => {
  const photos = [photo('a', 9), photo('a', 2), photo('a', 8), photo('a', 1), photo('a', 7)];
  const { slots } = parseImageSlots(slotNames([3]));
  const { assignments, unused } = assignPhotos(slots, photos);
  assert.deepEqual(Object.values(assignments).sort(), [photos[0].id, photos[2].id, photos[4].id].sort());
  assert.deepEqual(unused, [photos[1].id, photos[3].id]);
  assert.equal(assignments.s01_photo_1, photos[0].id, 'best photo goes to the first slot');
});

test('fewer photos than slots leaves trailing slots empty', () => {
  const photos = [photo('a'), photo('a')];
  const { slots } = parseImageSlots(slotNames([2, 2]));
  const { emptySlots } = assignPhotos(slots, photos);
  assert.deepEqual(emptySlots, ['s02_photo_1', 's02_photo_2']);
});

test('orientation hints receive matching photos within the slide', () => {
  const photos = [photo('a', 9, 'portrait'), photo('a', 8, 'landscape')];
  const { slots } = parseImageSlots(['s01_photo_1_ngang', 's01_photo_2_doc']);
  const { assignments } = assignPhotos(slots, photos);
  assert.equal(assignments.s01_photo_1_ngang, photos[1].id);
  assert.equal(assignments.s01_photo_2_doc, photos[0].id);
});
