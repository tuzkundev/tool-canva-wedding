// Colour tone of a photo, measured from its pixels (no AI): black-and-white vs colour, brightness,
// warmth and colourfulness. Used to give each template slot the customer photo that looks most like
// the sample photo there. Photos are only measured, never edited.
import sharp from 'sharp';

export type Tone = {
  /** Effectively black-and-white (or a very faint tint). */
  mono: boolean;
  /** Mean HSV saturation, 0..1. */
  saturation: number;
  /** Mean relative luminance, 0..1. */
  brightness: number;
  /** Mean (R - B) / 255: positive = warm, negative = cool. */
  warmth: number;
  /** Hasler–Süsstrunk colourfulness scaled to ~0..1. */
  colorfulness: number;
};

const SAMPLE_SIZE = 64;

export function toneFromPixels(rgb: Uint8Array | Buffer): Tone {
  const n = rgb.length / 3;
  let satSum = 0, lumSum = 0, warmSum = 0;
  let rgSum = 0, ybSum = 0, rgSq = 0, ybSq = 0;
  for (let i = 0; i < rgb.length; i += 3) {
    const r = rgb[i], g = rgb[i + 1], b = rgb[i + 2];
    const max = Math.max(r, g, b), min = Math.min(r, g, b);
    satSum += max === 0 ? 0 : (max - min) / max;
    lumSum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    warmSum += (r - b) / 255;
    const rg = r - g, yb = 0.5 * (r + g) - b;
    rgSum += rg; ybSum += yb; rgSq += rg * rg; ybSq += yb * yb;
  }
  const rgMean = rgSum / n, ybMean = ybSum / n;
  const rgStd = Math.sqrt(Math.max(0, rgSq / n - rgMean * rgMean));
  const ybStd = Math.sqrt(Math.max(0, ybSq / n - ybMean * ybMean));
  const colorfulnessRaw = Math.hypot(rgStd, ybStd) + 0.3 * Math.hypot(rgMean, ybMean);
  const saturation = satSum / n;
  return {
    mono: saturation < 0.08 && colorfulnessRaw < 12,
    saturation,
    brightness: lumSum / n,
    warmth: warmSum / n,
    colorfulness: Math.min(1, colorfulnessRaw / 120),
  };
}

/** Measures an image (any format sharp reads). Transparent areas are flattened onto white. */
export async function measureTone(image: Buffer): Promise<Tone> {
  const { data } = await sharp(image)
    .flatten({ background: '#ffffff' })
    .resize(SAMPLE_SIZE, SAMPLE_SIZE, { fit: 'inside' })
    .removeAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  return toneFromPixels(data);
}

/**
 * Perceptual distance between two tones (0 = identical). A black-and-white vs colour difference
 * dominates because it is what the eye notices first.
 */
export function toneDistance(a: Tone, b: Tone): number {
  return (
    (a.mono !== b.mono ? 1 : 0) +
    Math.abs(a.brightness - b.brightness) +
    1.5 * Math.abs(a.warmth - b.warmth) +
    0.8 * Math.abs(a.colorfulness - b.colorfulness)
  );
}

/** Above this distance (or on a B&W/colour difference) a slot is flagged "lệch tone". */
export const TONE_MISMATCH_THRESHOLD = 0.35;

export const isToneMismatch = (slot: Tone, photo: Tone) => slot.mono !== photo.mono || toneDistance(slot, photo) > TONE_MISMATCH_THRESHOLD;

/** Short Vietnamese description, e.g. "đen trắng, tối" or "màu rực, sáng, ấm". */
export function describeTone(t: Tone): string {
  const parts = [t.mono ? 'đen trắng' : t.colorfulness < 0.25 ? 'màu nhạt' : 'màu rực'];
  parts.push(t.brightness < 0.35 ? 'tối' : t.brightness > 0.65 ? 'sáng' : 'sáng vừa');
  if (!t.mono && t.warmth > 0.06) parts.push('ấm');
  else if (!t.mono && t.warmth < -0.03) parts.push('lạnh');
  return parts.join(', ');
}
