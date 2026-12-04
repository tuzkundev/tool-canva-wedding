import { test } from 'node:test';
import assert from 'node:assert/strict';
import { assignPhotosByTone, hungarian, type TonedPhoto, type TonedSlot } from '../src/photos/tone-assignment.ts';
import type { Tone } from '../src/photos/photo-tone.ts';

const tone = (mono: boolean, brightness: number, warmth = 0, colorfulness = mono ? 0.02 : 0.4): Tone => ({ mono, saturation: mono ? 0.02 : 0.3, brightness, warmth, colorfulness });
const BW_DARK = tone(true, 0.25);
const COLOUR_LIGHT = tone(false, 0.8, 0.02);
const COLOUR_WARM = tone(false, 0.5, 0.15);

let n = 0;
const photo = (t: Tone, theme = 'a', quality = 8): TonedPhoto => {
  n++;
  return { id: `p${n}`, theme, quality, orientation: 'portrait', order: n, tone: t };
};
const slot = (name: string, slide: number, t: Tone | null): TonedSlot => ({ name, slide, index: 1, conforming: true, tone: t });

test('hungarian finds the global optimum where greedy would not', () => {
  // Greedy row-by-row would take column 0 for row 0 (cost 1) and then pay 10 for row 1.
  assert.deepEqual(hungarian([[1, 2], [1, 10]]), [1, 0]);
  assert.deepEqual(hungarian([[5, 1, 9], [2, 8, 7]]), [1, 0]);
});

test('black-and-white slots get the black-and-white photos, colour slots get colour', () => {
  const photos = [photo(COLOUR_LIGHT), photo(BW_DARK), photo(COLOUR_WARM), photo(BW_DARK)];
  const slots = [slot('s01_photo_1', 1, BW_DARK), slot('s01_photo_2', 1, BW_DARK), slot('s02_photo_1', 2, COLOUR_WARM)];
  const result = assignPhotosByTone(slots, photos);
  assert.deepEqual(new Set([result.assignments.s01_photo_1, result.assignments.s01_photo_2]), new Set([photos[1].id, photos[3].id]));
  assert.equal(result.assignments.s02_photo_1, photos[2].id);
  assert.deepEqual(result.toneMismatch, {});
  assert.deepEqual(result.unused, [photos[0].id]);
});

test('without a matching photo the nearest one is used and flagged with a reason', () => {
  const photos = [photo(COLOUR_LIGHT), photo(COLOUR_WARM)];
  const result = assignPhotosByTone([slot('s01_photo_1', 1, BW_DARK)], photos);
  assert.ok(result.assignments.s01_photo_1);
  assert.match(result.toneMismatch.s01_photo_1, /^Mẫu: đen trắng, tối · ảnh này: màu/);
});

test('among equally fitting photos the section keeps one theme', () => {
  const photos = [photo(BW_DARK, 'áo dài'), photo(BW_DARK, 'váy'), photo(BW_DARK, 'váy'), photo(BW_DARK, 'áo dài')];
  const slots = [slot('s01_photo_1', 1, BW_DARK), slot('s01_photo_2', 1, BW_DARK)];
  const result = assignPhotosByTone(slots, photos);
  const themes = Object.values(result.assignments).map((id) => photos.find((p) => p.id === id)!.theme);
  assert.equal(new Set(themes).size, 1);
});

test('fewer photos than slots: best-fitting slots are filled, the rest stay empty', () => {
  const photos = [photo(BW_DARK)];
  const result = assignPhotosByTone([slot('a', 1, COLOUR_LIGHT), slot('b', 1, BW_DARK)], photos);
  assert.deepEqual(result.assignments, { b: photos[0].id });
  assert.deepEqual(result.emptySlots, ['a']);
});
