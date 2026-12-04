import { randomUUID } from 'node:crypto';
import { mkdir, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { config } from '../config.ts';
import type { CopySide } from '../ai/extract-content.ts';
import type { DriveFileRef } from '../forms/drive-photos.ts';
import type { Tone } from '../photos/photo-tone.ts';
import type { ImageSlot, Orientation, SlotAssignmentResult } from '../photos/slot-assignment.ts';

export type OrderPhoto = {
  id: string;
  originalName: string;
  orientation: Orientation;
  /** Colour tone measured from the thumbnail (no-label mode uses it to match sample photos). */
  tone?: Tone;
  theme: string;
  quality: number;
  order: number;
  canvaAssetId?: string;
  /** Set for photos downloaded from Google Drive; the full-size original is fetched from it when filling. */
  driveRef?: DriveFileRef;
};

export type PhotoSource = 'upload' | 'drive' | 'none';

export type Order = {
  id: string;
  createdAt: string;
  designId: string;
  /** "autofill": template has Data field labels; "edit": no labels, filled through the Canva MCP server. */
  mode: 'autofill' | 'edit';
  /** No-label mode: element ID -> "Trang n: sample text", shown as the field name in the review. */
  fieldLabels?: Record<string, string>;
  /** No-label mode: photo slot -> element IDs that show the same sample photo. */
  slotElements?: Record<string, string[]>;
  /** No-label mode: tone of each slot's sample photo as rendered on the page (null = not measured). */
  slotTones?: Record<string, Tone | null>;
  templateTitle?: string;
  /** No-label mode: whether the text came from an approved template map, or why not. */
  templateMap?: 'approved' | 'unapproved' | 'stale';
  textFields: string[];
  imageSlots: ImageSlot[];
  warnings: string[];
  photos: OrderPhoto[];
  copies: Array<{ side: CopySide; values: Record<string, string> }>;
  unmatched: string[];
  /** Problems found in the customer's content, e.g. a lunar date that does not match the solar date. */
  contentChecks: string[];
  /** Photo links the customer shared (Google Drive / Photos) for the user to download. */
  photoLinks: string[];
  /** Where the photos came from: uploaded by the user, downloaded from Google Drive, or none at all. */
  photoSource: PhotoSource;
  assignment: SlotAssignmentResult & { toneMismatch?: Record<string, string> };
};

const ORDER_RETENTION_DAYS = 7;
const SAFE_ID = /^[a-f0-9-]{36}$/;

export const orderDir = (id: string) => path.join(config.ordersDir, id);

export async function createOrderDir(): Promise<string> {
  const id = randomUUID();
  await mkdir(orderDir(id), { recursive: true });
  return id;
}

export async function saveOrder(order: Order): Promise<void> {
  await writeFile(path.join(orderDir(order.id), 'order.json'), JSON.stringify(order, null, 2));
}

export async function loadOrder(id: string): Promise<Order> {
  if (!SAFE_ID.test(id)) throw new Error('Mã đơn không hợp lệ.');
  try {
    return JSON.parse(await readFile(path.join(orderDir(id), 'order.json'), 'utf8')) as Order;
  } catch {
    throw new Error('Không tìm thấy đơn này (có thể đã bị dọn sau 7 ngày). Hãy tạo lại.');
  }
}

export function photoPath(orderId: string, photoId: string, kind: 'thumb' | 'full'): string {
  if (!SAFE_ID.test(orderId) || !/^p\d+$/.test(photoId)) throw new Error('Đường dẫn ảnh không hợp lệ.');
  return path.join(orderDir(orderId), `${photoId}-${kind}.jpg`);
}

/** Deletes order folders (with their photos) older than the retention window to save disk space. */
export async function cleanupOldOrders(): Promise<number> {
  await mkdir(config.ordersDir, { recursive: true });
  const cutoff = Date.now() - ORDER_RETENTION_DAYS * 24 * 3600 * 1000;
  let removed = 0;
  for (const entry of await readdir(config.ordersDir)) {
    const dir = path.join(config.ordersDir, entry);
    const info = await stat(dir).catch(() => null);
    if (info?.isDirectory() && info.mtimeMs < cutoff) {
      await rm(dir, { recursive: true, force: true });
      removed++;
    }
  }
  return removed;
}
