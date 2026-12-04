import { readFile, rm } from 'node:fs/promises';
import path from 'node:path';
import { classifyPhotos } from '../ai/classify-photos.ts';
import { extractContent, SIDE_LABELS, sidesFor, type CopySide } from '../ai/extract-content.ts';
import { createDesignAutofill, getDesignDataset, uploadAsset } from '../canva/canva-api.ts';
import { parseDesignId } from '../canva/design-link.ts';
import { buildAutofillData, deriveLunarFields, findMissingFields, splitDataset } from '../fields/field-data.ts';
import { config } from '../config.ts';
import { downloadDriveOriginal, downloadDrivePhotos, parseDriveLink, type DriveFileRef } from '../forms/drive-photos.ts';
import { expandSheetLink, findPhotoLinks } from '../forms/google-sheet-form.ts';
import { findLunarMismatches } from '../lunar/lunar-date-check.ts';
import { preparePhoto, toUploadJpeg } from '../photos/photo-prep.ts';
import { assignPhotos, parseImageSlots, type ClassifiedPhoto, type ImageSlot } from '../photos/slot-assignment.ts';
import { describeTone, isToneMismatch, measureTone, toneDistance, type Tone } from '../photos/photo-tone.ts';
import { assignPhotosByTone } from '../photos/tone-assignment.ts';
import { mapTemplateText } from '../ai/map-template-text.ts';
import { meaningfulTexts, type TemplateText } from '../canva/design-structure.ts';
import { fieldsUsedByMap, fillFromMap } from '../templates/fill-from-map.ts';
import { loadTemplateMap } from '../templates/template-map.ts';
import { resolveMapStatus, type MapStatus } from '../templates/template-service.ts';
import { findDateFacts } from '../lunar/date-facts.ts';
import { createEditedCopy, detectPhotoSlots, measureSlotTones, readTemplate, type TemplateRead } from './edit-mode.ts';
import { createOrderDir, loadOrder, orderDir, photoPath, saveOrder, type Order, type OrderPhoto, type PhotoSource } from './order-store.ts';

export type UploadedFile = { path: string; originalname: string; driveRef?: DriveFileRef };

async function mapWithConcurrency<T, R>(items: T[], limit: number, fn: (item: T, index: number) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array(items.length);
  let next = 0;
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (next < items.length) {
      const i = next++;
      results[i] = await fn(items[i], i);
    }
  });
  await Promise.all(workers);
  return results;
}

function requireDesignId(designLink: string): string {
  const designId = parseDesignId(designLink ?? '');
  if (!designId) throw new Error('Link Canva không hợp lệ. Dán link dạng https://www.canva.com/design/.../edit');
  return designId;
}

type TemplateInspection =
  | { mode: 'autofill'; designId: string; textFields: string[]; imageSlots: ImageSlot[]; warnings: string[] }
  | { mode: 'edit'; designId: string; read: TemplateRead; warnings: string[] };

/**
 * Labelled templates (Data fields) use Canva Autofill; templates without labels use the no-label
 * mode, where the AI recognises text boxes and sample photos through the Canva MCP server.
 */
async function inspectTemplate(designLink: string): Promise<TemplateInspection> {
  const designId = requireDesignId(designLink);
  const split = splitDataset(await getDesignDataset(designId));
  if (!split.textFields.length && !split.imageFields.length) {
    const read = await readTemplate(designId);
    return { mode: 'edit', designId, read, warnings: read.warnings };
  }
  const { slots, warnings } = parseImageSlots(split.imageFields);
  if (split.unsupported.length) warnings.push(`Các trường không hỗ trợ (sẽ bỏ qua): ${split.unsupported.join(', ')}`);
  return { mode: 'autofill', designId, textFields: split.textFields, imageSlots: slots, warnings };
}

/** Reads the template and reports how it will be filled, without creating anything. */
export async function checkTemplate(designLink: string) {
  const t = await inspectTemplate(designLink);
  if (t.mode === 'autofill') return t;
  const { structure, title } = t.read;
  return {
    mode: t.mode,
    designId: t.designId,
    title,
    textCount: meaningfulTexts(structure.texts).length,
    imageCount: new Set(structure.images.filter((i) => i.replaceable).map((i) => i.mediaId)).size,
    pageCount: structure.pages.length,
    warnings: t.warnings,
  };
}

/** Step 1: read template labels, prepare photos, ask Gemini, compute lunar dates and propose photo slots. */
export async function analyzeOrder(input: { designLink: string; content: string; copyMode: 'single' | 'both'; files: UploadedFile[] }) {
  const template = await inspectTemplate(input.designLink);
  // A pasted Google Sheet form link is replaced by the sheet's content before anything else runs.
  const { content } = await expandSheetLink(input.content ?? '');

  // Photos the user uploaded always win; otherwise fetch them from the customer's Google Drive link.
  const drivePhotos = input.files.length ? [] : await fetchDrivePhotos(content);
  const files = input.files.length ? input.files : drivePhotos;
  const photoSource: PhotoSource = input.files.length ? 'upload' : drivePhotos.length ? 'drive' : 'none';

  const orderId = await createOrderDir();
  try {
    return await buildOrder(orderId, template, { ...input, content, files, photoSource });
  } catch (error) {
    await rm(orderDir(orderId), { recursive: true, force: true }); // do not keep photos of a failed analysis
    throw error;
  } finally {
    await Promise.all(drivePhotos.map((f) => rm(f.path, { force: true })));
  }
}

async function fetchDrivePhotos(content: string): Promise<UploadedFile[]> {
  const driveLinks = findPhotoLinks(content).filter((url) => parseDriveLink(url));
  if (!driveLinks.length) return [];
  try {
    return await downloadDrivePhotos(driveLinks, config.uploadsDir);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(`Không tự tải được ảnh từ Google Drive: ${message} Bạn có thể tự tải ảnh về rồi kéo thả vào ô Ảnh khách gửi.`);
  }
}

async function buildOrder(
  orderId: string,
  template: TemplateInspection,
  input: { content: string; copyMode: 'single' | 'both'; files: UploadedFile[]; photoSource: PhotoSource },
) {
  const dir = orderDir(orderId);
  const prepared = await mapWithConcurrency(input.files, 4, async (file, i) => {
    try {
      return await preparePhoto(file.path, dir, `p${i + 1}`);
    } catch {
      throw new Error(`Không đọc được ảnh "${file.originalname}". Hãy dùng ảnh JPG, PNG, WEBP hoặc HEIC.`);
    }
  });

  const sides = sidesFor(input.copyMode);
  const thumbs = await Promise.all(prepared.map((p) => readFile(p.thumbPath)));
  const [plan, classes, tones] = await Promise.all([
    planTemplate(template, input.content, sides),
    classifyPhotos(thumbs),
    Promise.all(thumbs.map((t) => measureTone(t))),
  ]);

  const photos: OrderPhoto[] = prepared.map((p, i) => ({
    id: `p${i + 1}`,
    originalName: input.files[i].originalname,
    driveRef: input.files[i].driveRef,
    orientation: p.orientation,
    theme: classes[i].theme,
    quality: classes[i].quality,
    order: i + 1,
    tone: tones[i],
  }));
  const classified: ClassifiedPhoto[] = photos.map(({ id, theme, quality, orientation, order }) => ({ id, theme, quality, orientation, order }));
  // No-label mode with measured sample tones: tone decides; otherwise themes/quality as before.
  const useTone = plan.mode === 'edit' && Object.values(plan.slotTones ?? {}).some(Boolean);
  const assignment = useTone
    ? assignPhotosByTone(
        plan.imageSlots.map((s) => ({ ...s, tone: plan.slotTones?.[s.name] ?? null })),
        photos.map((p) => ({ ...classified.find((c) => c.id === p.id)!, tone: p.tone! })),
      )
    : assignPhotos(plan.imageSlots, classified);

  const order: Order = {
    id: orderId,
    createdAt: new Date().toISOString(),
    designId: template.designId,
    ...plan,
    photos,
    contentChecks: findLunarMismatches(input.content),
    photoLinks: findPhotoLinks(input.content),
    photoSource: input.photoSource,
    assignment,
  };
  await saveOrder(order);
  return toReviewModel(order);
}

const SAMPLE_DETAIL = /\b\d{1,2}[./-]\d{1,2}[./-]\d{2,4}\b|[\w.+-]+@[\w-]+\.[\w.]+|(?:\+?84|0)\d{9,10}\b/;
/** Text that is personal to the sample couple: a concrete date, email, phone number or a long story. */
export const looksLikeSampleDetails = (text: string) => SAMPLE_DETAIL.test(text) || text.trim().length > 200;

type TemplatePlan = Pick<Order, 'mode' | 'textFields' | 'imageSlots' | 'copies' | 'unmatched' | 'warnings' | 'fieldLabels' | 'slotElements' | 'templateTitle' | 'slotTones' | 'templateMap'>;
type TextPlan = Pick<Order, 'textFields' | 'fieldLabels' | 'copies' | 'unmatched'> & { templateMap: MapStatus };

/**
 * Text of a no-label template. With an approved, unchanged map the AI only extracts the customer's facts
 * (and rewrites "ai" boxes); code renders the rest. Otherwise the AI maps every box itself.
 */
async function planTexts(designId: string, texts: TemplateText[], content: string, sides: CopySide[]): Promise<TextPlan> {
  const resolved = resolveMapStatus(await loadTemplateMap(designId), texts);
  if (resolved.map) {
    const map = resolved.map;
    const aiIds = new Set(map.boxes.filter((b) => b.action === 'ai').map((b) => b.elementId));
    const aiTexts = texts.filter((t) => aiIds.has(t.elementId));
    const [extraction, aiMapping] = await Promise.all([
      extractContent(content, fieldsUsedByMap(map), sides),
      aiTexts.length ? mapTemplateText(content, aiTexts, findDateFacts(content), sides) : Promise.resolve(null),
    ]);
    const fill = fillFromMap(map, extraction.copies, aiMapping);
    return { ...fill, unmatched: extraction.unmatched, templateMap: 'approved' };
  }
  const mapping = await mapTemplateText(content, texts, findDateFacts(content), sides);
  // Boxes left unchanged that still hold dates, emails, phone numbers or a long story almost surely
  // carry the sample couple's details: flag them so the user does not ship them by mistake.
  for (const copy of mapping.copies) {
    for (const t of texts) if (!(t.elementId in copy.changes) && looksLikeSampleDetails(t.text) && !copy.unfilled.includes(t.elementId)) copy.unfilled.push(t.elementId);
  }
  // Show only boxes the AI changed or flagged as missing, in template order; empty = keep sample text.
  const touched = new Set(mapping.copies.flatMap((c) => [...Object.keys(c.changes), ...c.unfilled]));
  const shown = texts.filter((t) => touched.has(t.elementId));
  const textFields = shown.map((t) => t.elementId);
  return {
    textFields,
    fieldLabels: Object.fromEntries(shown.map((t) => [t.elementId, `Trang ${t.page}: ${t.text}`])),
    copies: mapping.copies.map((c) => ({ side: c.side, values: Object.fromEntries(textFields.map((id) => [id, c.changes[id] ?? ''])) })),
    unmatched: mapping.unmatched,
    templateMap: resolved.status,
  };
}

/** Decides which text fields and photo slots the order fills, and proposes their values. */
async function planTemplate(template: TemplateInspection, content: string, sides: CopySide[]): Promise<TemplatePlan> {
  if (template.mode === 'autofill') {
    const extraction = await extractContent(content, template.textFields, sides);
    return {
      mode: 'autofill',
      textFields: template.textFields,
      imageSlots: template.imageSlots,
      warnings: template.warnings,
      copies: extraction.copies.map((c) => ({ side: c.side, values: deriveLunarFields(template.textFields, c.values, c.solarDates) })),
      unmatched: extraction.unmatched,
    };
  }
  const texts = meaningfulTexts(template.read.structure.texts);
  const [{ slots, tones: slotTones, toneWarnings }, textPlan] = await Promise.all([
    detectPhotoSlots(template.read).then(async (slots) => {
      const measured = await measureSlotTones(template.designId, template.read, slots);
      return { slots, tones: measured.tones, toneWarnings: measured.warnings };
    }),
    planTexts(template.designId, texts, content, sides),
  ]);
  const { slots: imageSlots, warnings: slotWarnings } = parseImageSlots(slots.slotNames);
  return {
    mode: 'edit',
    ...textPlan,
    imageSlots,
    slotElements: slots.slotElements,
    slotTones,
    templateTitle: template.read.title,
    warnings: [
      ...template.warnings,
      ...slotWarnings,
      ...toneWarnings,
      ...(imageSlots.length ? [] : ['Không tìm thấy ảnh cưới mẫu nào trong template (AI coi mọi ảnh là ảnh trang trí), nên sẽ không thay ảnh. Nếu template có ảnh cưới mẫu, hãy báo lại để kiểm tra.']),
    ],
  };
}

/**
 * Tone data for the review screen: a label per slot and photo, and per slot every photo's distance
 * and mismatch flag, so badges and "best fit" sorting update instantly when the user swaps photos.
 */
function toneReview(order: Order) {
  const slotTones = order.slotTones ?? {};
  const measured = order.imageSlots.filter((s) => slotTones[s.name]);
  if (!measured.length || !order.photos.length || order.photos.some((p) => !p.tone)) return null;
  const fit: Record<string, Record<string, [number, boolean]>> = {};
  for (const slot of measured) {
    const t = slotTones[slot.name]!;
    fit[slot.name] = Object.fromEntries(order.photos.map((p) => [p.id, [Math.round(toneDistance(t, p.tone!) * 100) / 100, isToneMismatch(t, p.tone!)]]));
  }
  return {
    slots: Object.fromEntries(measured.map((s) => [s.name, describeTone(slotTones[s.name]!)])),
    photos: Object.fromEntries(order.photos.map((p) => [p.id, describeTone(p.tone!)])),
    fit,
  };
}

/** Slots whose final photo still differs in tone from the sample, as readable lines. */
function toneMismatchReport(order: Order, assignments: Record<string, string>): string[] {
  const photos = new Map(order.photos.map((p) => [p.id, p]));
  return order.imageSlots.flatMap((slot, i) => {
    const t = order.slotTones?.[slot.name];
    const photo = photos.get(assignments[slot.name] ?? '');
    if (!t || !photo?.tone || !isToneMismatch(t, photo.tone)) return [];
    return [`${photo.originalName} (Phần ${slot.slide}): mẫu ${describeTone(t)}, ảnh này ${describeTone(photo.tone)}`];
  });
}

function toReviewModel(order: Order) {
  return {
    orderId: order.id,
    designId: order.designId,
    mode: order.mode ?? 'autofill',
    fieldLabels: order.fieldLabels ?? {},
    textFields: order.textFields,
    imageSlots: order.imageSlots,
    copies: order.copies.map((c) => ({ ...c, label: SIDE_LABELS[c.side], missing: findMissingFields(order.textFields, c.values) })),
    photos: order.photos.map((p) => ({ ...p, thumbUrl: `/api/orders/${order.id}/photos/${p.id}` })),
    assignment: order.assignment,
    tone: toneReview(order),
    unmatched: order.unmatched,
    contentChecks: order.contentChecks,
    templateMap: order.templateMap ?? null,
    photoLinks: order.photoLinks,
    photoSource: order.photoSource,
    warnings: order.warnings,
  };
}

function designTitle(values: Record<string, string>, side: CopySide, fallbackName = 'Thiệp cưới'): string {
  const names = [values.bride_name, values.groom_name].filter((n) => n?.trim());
  const label = SIDE_LABELS[side];
  return names.length === 2 ? `${names[0]} & ${names[1]} - ${label}` : `${fallbackName} - ${label} - ${new Date().toLocaleDateString('vi-VN')}`;
}

/**
 * Bytes to upload for a photo. Drive photos were analysed from a compressed preview, so the full-size
 * original is fetched now (only for photos actually used); the preview is the fallback if that fails.
 */
async function uploadBytes(orderId: string, photo: OrderPhoto): Promise<Buffer> {
  const preview = photoPath(orderId, photo.id, 'full');
  if (!photo.driveRef) return readFile(preview);
  let originalPath: string | undefined;
  try {
    originalPath = await downloadDriveOriginal(photo.driveRef, orderDir(orderId));
    return (await toUploadJpeg(originalPath)).data;
  } catch (error) {
    console.warn(`[drive] Không tải được ảnh gốc "${photo.originalName}", dùng bản xem trước:`, error instanceof Error ? error.message : error);
    return readFile(preview);
  } finally {
    if (originalPath) await rm(originalPath, { force: true });
  }
}

/** Step 2: upload the chosen photos once, then create one new Canva design per copy. */
export async function fillOrder(orderId: string, edits: { copies: Array<{ side: CopySide; values: Record<string, string> }>; assignments: Record<string, string> }) {
  const order = await loadOrder(orderId);
  const slotNames = new Set(order.imageSlots.map((s) => s.name));
  const photosById = new Map(order.photos.map((p) => [p.id, p]));

  const assignments: Record<string, string> = {};
  for (const [slot, photoId] of Object.entries(edits.assignments ?? {})) {
    if (slotNames.has(slot) && photosById.has(photoId)) assignments[slot] = photoId;
  }
  const copies = order.copies.map((original) => {
    const edited = edits.copies?.find((c) => c.side === original.side);
    const values = Object.fromEntries(order.textFields.map((f) => [f, String(edited?.values?.[f] ?? original.values[f] ?? '')]));
    return { side: original.side, values };
  });

  const usedPhotoIds = [...new Set(Object.values(assignments))];
  try {
    await mapWithConcurrency(usedPhotoIds, 2, async (photoId) => {
      const photo = photosById.get(photoId)!;
      if (photo.canvaAssetId) return;
      photo.canvaAssetId = await uploadAsset(path.basename(photo.originalName).replace(/\.[^.]+$/, '') + '.jpg', await uploadBytes(orderId, photo));
    });
  } finally {
    await saveOrder(order); // cache uploaded asset IDs so a retry does not re-upload them
  }

  const slotAssets = Object.fromEntries(Object.entries(assignments).map(([slot, photoId]) => [slot, photosById.get(photoId)!.canvaAssetId!]));
  const results = [];
  const fillWarnings: string[] = [];
  const textIssues: string[] = [];
  for (const copy of copies) {
    const common = { side: copy.side, label: SIDE_LABELS[copy.side], missing: findMissingFields(order.textFields, copy.values) };
    if (order.mode === 'edit') {
      // Same sample photo can sit in several frames: fill every element of the slot.
      const photoFills: Record<string, string> = {};
      for (const [slot, assetId] of Object.entries(slotAssets)) for (const elementId of order.slotElements?.[slot] ?? []) photoFills[elementId] = assetId;
      const textChanges = Object.fromEntries(Object.entries(copy.values).filter(([, v]) => v.trim()));
      const edited = await createEditedCopy({ templateId: order.designId, title: designTitle(copy.values, copy.side, order.templateTitle || undefined), textChanges, photoFills });
      fillWarnings.push(...edited.warnings.map((w) => `${common.label}: ${w}`));
      textIssues.push(...edited.textIssues.map((w) => (copies.length > 1 ? `${common.label}: ${w}` : w)));
      results.push({ ...common, editUrl: edited.editUrl, url: edited.editUrl });
    } else {
      const design = await createDesignAutofill(order.designId, designTitle(copy.values, copy.side), buildAutofillData(copy.values, slotAssets));
      results.push({ ...common, editUrl: design.urls?.edit_url ?? design.url, url: design.url });
    }
  }

  order.copies = copies;
  order.assignment = { ...order.assignment, assignments };
  await saveOrder(order);

  const used = new Set(usedPhotoIds);
  return {
    designs: results,
    contentChecks: order.contentChecks ?? [],
    unmatched: order.unmatched,
    emptySlots: order.imageSlots.map((s) => s.name).filter((s) => !assignments[s]),
    toneMismatch: toneMismatchReport(order, assignments),
    textIssues,
    unusedPhotos: order.photos.filter((p) => !used.has(p.id)).map((p) => ({ id: p.id, name: p.originalName, thumbUrl: `/api/orders/${order.id}/photos/${p.id}` })),
    warnings: [...order.warnings, ...fillWarnings],
  };
}
