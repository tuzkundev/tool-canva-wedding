import { execFile } from 'node:child_process';
import { readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { promisify } from 'node:util';
import sharp from 'sharp';
import type { Orientation } from './slot-assignment.ts';

const execFileAsync = promisify(execFile);

export type PreparedPhoto = { thumbPath: string; fullPath: string; width: number; height: number; orientation: Orientation };

const THUMB_SIZE = 768; // enough for Gemini to judge theme and quality, small for the free tier
const UPLOAD_SIZE = 3000; // plenty for invitations and 1080p/4k slides, faster upload than originals

export function orientationOf(width: number, height: number): Orientation {
  const ratio = width / height;
  if (ratio > 1.1) return 'landscape';
  if (ratio < 0.9) return 'portrait';
  return 'square';
}

/** Reads an image; HEIC/HEIF (iPhone) is converted to JPEG with macOS `sips` because sharp lacks a HEIC decoder. */
async function readAsDecodable(sourcePath: string): Promise<Buffer> {
  if (!/\.(heic|heif)$/i.test(sourcePath)) return readFile(sourcePath);
  const converted = `${sourcePath}.jpg`;
  await execFileAsync('sips', ['-s', 'format', 'jpeg', sourcePath, '--out', converted]);
  try {
    return await readFile(converted);
  } finally {
    await rm(converted, { force: true });
  }
}

/** EXIF-rotated JPEG at most `size` px on its long side (default: ready to upload to Canva). */
export async function toUploadJpeg(sourcePath: string, size = UPLOAD_SIZE) {
  return sharp(await readAsDecodable(sourcePath))
    .rotate()
    .resize({ width: size, height: size, fit: 'inside', withoutEnlargement: true })
    .jpeg({ quality: 90 })
    .toBuffer({ resolveWithObject: true });
}

/** Creates an EXIF-rotated thumbnail (for Gemini/UI) and an upload-size JPEG (for Canva). */
export async function preparePhoto(sourcePath: string, outDir: string, id: string): Promise<PreparedPhoto> {
  const thumbPath = path.join(outDir, `${id}-thumb.jpg`);
  const fullPath = path.join(outDir, `${id}-full.jpg`);
  const full = await toUploadJpeg(sourcePath);
  await writeFile(fullPath, full.data);
  const thumb = await sharp(full.data).resize({ width: THUMB_SIZE, height: THUMB_SIZE, fit: 'inside' }).jpeg({ quality: 80 }).toBuffer();
  await writeFile(thumbPath, thumb);
  return { thumbPath, fullPath, width: full.info.width, height: full.info.height, orientation: orientationOf(full.info.width, full.info.height) };
}
