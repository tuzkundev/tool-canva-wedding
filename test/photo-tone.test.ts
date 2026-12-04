import { test } from 'node:test';
import assert from 'node:assert/strict';
import sharp from 'sharp';
import { describeTone, isToneMismatch, measureTone, toneDistance } from '../src/photos/photo-tone.ts';

const solid = (r: number, g: number, b: number) => sharp({ create: { width: 40, height: 40, channels: 3, background: { r, g, b } } }).png().toBuffer();
/** Half-and-half image so colourfulness has variance like a real photo. */
const split = async (a: [number, number, number], b: [number, number, number]) => {
  const left = await sharp({ create: { width: 20, height: 40, channels: 3, background: { r: a[0], g: a[1], b: a[2] } } }).png().toBuffer();
  return sharp({ create: { width: 40, height: 40, channels: 3, background: { r: b[0], g: b[1], b: b[2] } } }).composite([{ input: left, left: 0, top: 0 }]).png().toBuffer();
};

test('grey images are black-and-white, coloured ones are not', async () => {
  const grey = await measureTone(await split([30, 30, 30], [200, 200, 200]));
  const colour = await measureTone(await split([200, 40, 60], [40, 120, 200]));
  assert.equal(grey.mono, true);
  assert.equal(colour.mono, false);
  assert.ok(colour.colorfulness > grey.colorfulness);
});

test('brightness and warmth follow the pixels', async () => {
  const dark = await measureTone(await solid(25, 25, 25));
  const light = await measureTone(await solid(235, 235, 235));
  const warm = await measureTone(await solid(220, 170, 110));
  const cool = await measureTone(await solid(110, 160, 220));
  assert.ok(dark.brightness < 0.2 && light.brightness > 0.85);
  assert.ok(warm.warmth > 0.3 && cool.warmth < -0.3);
  assert.equal(describeTone(dark), 'đen trắng, tối');
  assert.match(describeTone(warm), /ấm/);
});

test('black-and-white vs colour dominates the distance and is always a mismatch', async () => {
  const bw = await measureTone(await split([20, 20, 20], [120, 120, 120]));
  const bw2 = await measureTone(await split([40, 40, 40], [150, 150, 150]));
  const colour = await measureTone(await split([30, 25, 20], [140, 110, 90]));
  assert.ok(toneDistance(bw, bw2) < toneDistance(bw, colour));
  assert.equal(isToneMismatch(bw, bw2), false);
  assert.equal(isToneMismatch(bw, colour), true);
});
