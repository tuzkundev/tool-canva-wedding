// No-label mode: reads an unlabelled template through the Canva MCP server, finds the sample photos,
// and writes the customer's text and photos into a copy of the template (the source is never edited).
import { classifyTemplateImages, type TemplateImageInfo } from '../ai/classify-template-images.ts';
import { callTool, callToolList } from '../canva/canva-mcp.ts';
import sharp from 'sharp';
import { exportPagesPng } from '../canva/canva-api.ts';
import { buildPhotoSlots, parseDesignContent, type DesignStructure, type PhotoSlots, type TemplateText } from '../canva/design-structure.ts';
import { measureTone, type Tone } from '../photos/photo-tone.ts';

const MIN_PHOTO_SIDE = 150; // smaller frames are icons or ornaments
const SUPPORTED_PAGE_TYPES = new Set(['fixed', 'concatenated_fixed']);
const OPS_PER_CALL = 40;

export type TemplateRead = { title: string; ownerId: string; structure: DesignStructure; warnings: string[] };

/**
 * Structured element data (IDs, frames, media) is only returned inside an editing transaction, so the
 * template is opened and the transaction is cancelled right away: nothing is saved to the template.
 */
export async function readTemplate(designId: string): Promise<TemplateRead> {
  const result = await callTool(
    'read-design',
    { design_id: designId, open_transaction: true, filter: { fields: ['design_metadata', 'design_content'] } },
    'Đọc chữ và ảnh của template thiệp cưới để điền thông tin khách (chỉ đọc, không sửa)',
  );
  const transactionId = result.transaction?.transaction_id;
  if (transactionId) {
    await callTool('edit-design', { transaction_id: transactionId, finalize: 'cancel' }, 'Đóng phiên đọc template, không lưu thay đổi').catch(() => undefined);
  }
  const structure = parseDesignContent(result.design_content);
  const unsupported = structure.pages.filter((p) => !SUPPORTED_PAGE_TYPES.has(p.type)).map((p) => p.index);
  const warnings = unsupported.length ? [`Trang ${unsupported.join(', ')} là dạng responsive, chế độ không gắn nhãn chưa đọc được.`] : [];
  warnings.push(...describeUneditable(structure));
  return { title: result.design_metadata?.title ?? '', ownerId: result.design_metadata?.owner?.user_id ?? '', structure, warnings };
}

/** Warnings for elements the tool cannot change, so the user fixes them by hand in Canva. */
export function describeUneditable(structure: DesignStructure): string[] {
  return structure.others.map((o) => {
    if (o.type === 'embed' && /youtube|youtu\.be/i.test(o.url ?? '')) return `Trang ${o.page}: có nhạc/video YouTube nhúng (${o.url}). Đổi tay nếu khách muốn bài khác.`;
    if (o.type === 'embed' && /countdown|tickcounter/i.test(o.url ?? '')) return `Trang ${o.page}: có bộ đếm ngược nhúng (${o.url}), vẫn đếm tới ngày của mẫu. Cần tạo bộ đếm mới theo ngày cưới của khách.`;
    if (o.type === 'embed') return `Trang ${o.page}: có nội dung nhúng (${o.url ?? 'không rõ'}) công cụ không sửa được. Kiểm tra tay.`;
    return `Trang ${o.page}: có một phần tử Canva chưa cho công cụ đọc (ví dụ lưới ảnh, GIF). Kiểm tra tay xem có ảnh/chữ của mẫu không.`;
  });
}

async function fetchThumbnail(url: string | undefined): Promise<Buffer | null> {
  if (!url) return null;
  const res = await fetch(url).catch(() => null);
  return res?.ok ? Buffer.from(await res.arrayBuffer()) : null;
}

/** Asks Gemini which template images are sample photos and turns them into photo slots. */
export async function detectPhotoSlots(template: TemplateRead): Promise<PhotoSlots> {
  const eligible = template.structure.images.filter((i) => i.replaceable && Math.min(i.width, i.height) >= MIN_PHOTO_SIDE);
  const candidates = [...new Set(eligible.map((i) => i.mediaId))];
  const inHolder = new Set(eligible.filter((i) => i.holder !== 'rect').map((i) => i.mediaId));
  if (!candidates.length) return { slotNames: [], slotElements: {} };
  const infos: TemplateImageInfo[] = [];
  for (let i = 0; i < candidates.length; i += 10) {
    const assets = await callToolList(
      'get-assets',
      { asset_ids: candidates.slice(i, i + 10) },
      'Xem ảnh mẫu trong template để phân biệt ảnh cưới và ảnh trang trí',
    );
    for (const { asset } of assets) {
      infos.push({
        mediaId: asset.id,
        thumbnail: await fetchThumbnail(asset.thumbnail?.url),
        smartTags: asset.metadata?.smart_tags ?? [],
        ownUpload: Boolean(template.ownerId) && asset.owner?.user_id === template.ownerId,
        inPhotoHolder: inHolder.has(asset.id),
      });
    }
  }
  return buildPhotoSlots(template.structure.images, await classifyTemplateImages(infos));
}

const RENDER_WIDTH = 600;

/**
 * Tone each slot shows on the rendered page (what the customer sees). Measured from a page export
 * because templates may apply Canva filters (e.g. black-and-white) that the source image lacks, and
 * those filters are not kept when a photo is replaced. Slots that cannot be measured get null.
 */
export async function measureSlotTones(designId: string, template: TemplateRead, slots: PhotoSlots): Promise<{ tones: Record<string, Tone | null>; warnings: string[] }> {
  const tones: Record<string, Tone | null> = Object.fromEntries(slots.slotNames.map((s) => [s, null]));
  const byElement = new Map(template.structure.images.map((i) => [i.elementId, i]));
  const pageWidth = new Map(template.structure.pages.map((p) => [p.index, p.width]));
  const firstImage = (slot: string) => byElement.get(slots.slotElements[slot]?.[0] ?? '');
  const pages = [...new Set(slots.slotNames.map((s) => firstImage(s)?.page).filter((p): p is number => Boolean(p)))].sort((a, b) => a - b);
  if (!pages.length) return { tones, warnings: [] };
  let renders: Map<number, Buffer>;
  try {
    renders = await exportPagesPng(designId, pages, RENDER_WIDTH);
  } catch (error) {
    return { tones, warnings: [`Không đo được tone ảnh mẫu (xuất trang lỗi: ${error instanceof Error ? error.message : error}). Ảnh được chọn theo bộ ảnh và điểm đẹp.`] };
  }
  for (const slot of slots.slotNames) {
    const image = firstImage(slot);
    const render = image && renders.get(image.page);
    const designWidth = image ? pageWidth.get(image.page) : 0;
    if (!image || !render || !designWidth) continue;
    const meta = await sharp(render).metadata();
    const scale = (meta.width ?? 0) / designWidth;
    // Measure the inner part of the frame only: borders, polaroid edges and locket rims would skew it.
    const inset = 0.15;
    const left = Math.max(0, Math.round((image.left + image.width * inset) * scale));
    const top = Math.max(0, Math.round((image.top + image.height * inset) * scale));
    const width = Math.min(Math.round(image.width * (1 - 2 * inset) * scale), (meta.width ?? 0) - left);
    const height = Math.min(Math.round(image.height * (1 - 2 * inset) * scale), (meta.height ?? 0) - top);
    if (width < 6 || height < 6) continue;
    const crop = await sharp(render).extract({ left, top, width, height }).png().toBuffer();
    // A nearly flat crop means the frame position was not where we expected: no tone beats a wrong one.
    const { channels } = await sharp(crop).stats();
    const spread = channels.slice(0, 3).reduce((sum, c) => sum + c.stdev, 0) / 3;
    if (spread < 6) continue;
    tones[slot] = await measureTone(crop);
  }
  return { tones, warnings: [] };
}

type EditOperation = Record<string, unknown>;

/** Growth above this ratio (plus a small margin for rounding) means the text needs more lines than the sample. */
const OVERFLOW_RATIO = 1.15;
const sameText = (a: string, b: string) => a.replace(/\s+/g, ' ').trim() === b.replace(/\s+/g, ' ').trim();
const quote = (s: string) => `"${s.replace(/\s+/g, ' ').trim().slice(0, 50)}${s.length > 50 ? '…' : ''}"`;

/**
 * Compares the boxes the tool wrote with the design Canva returned after editing: text that did not
 * land, and boxes that grew taller than the sample (the new text wraps onto more lines and may overlap
 * nearby elements). Returns one readable line per problem.
 */
export function checkWrittenTexts(before: TemplateText[], after: TemplateText[], intended: Record<string, string>): string[] {
  const afterById = new Map(after.map((t) => [t.elementId, t]));
  const issues: string[] = [];
  for (const box of before) {
    const wanted = intended[box.elementId];
    const now = afterById.get(box.elementId);
    if (wanted === undefined || !now) continue;
    if (!sameText(now.text, wanted)) {
      issues.push(`Trang ${box.page}: ô ${quote(box.text)} không điền được, vẫn đang là ${quote(now.text)}.`);
      continue;
    }
    const [h0, h1] = [box.height ?? 0, now.height ?? 0];
    if (h0 > 0 && h1 > h0 * OVERFLOW_RATIO + 2) {
      issues.push(`Trang ${box.page}: ${quote(wanted)} dài hơn chữ mẫu, khung chữ cao gấp ${(h1 / h0).toFixed(1)} lần. Xem có tràn hoặc đè lên chữ/ảnh khác không.`);
    }
  }
  return issues;
}

/**
 * Copies the template, applies text replacements and photo fills (keyed by element ID, which
 * copy-design preserves), saves the copy and returns it. Failed operations are reported, not hidden.
 */
export async function createEditedCopy(input: {
  templateId: string;
  title: string;
  textChanges: Record<string, string>;
  photoFills: Record<string, string>;
}): Promise<{ designId: string; editUrl: string; warnings: string[]; textIssues: string[] }> {
  const copy = await callTool('copy-design', { design_id: input.templateId }, 'Tạo bản sao template cho đơn thiệp cưới mới, giữ nguyên bản gốc');
  const designId: string = copy.design?.id ?? copy.design_id;
  const read = await callTool(
    'read-design',
    { design_id: designId, open_transaction: true, filter: { fields: ['design_content'] } },
    'Mở bản sao để điền chữ và ảnh của khách',
  );
  const transactionId: string = read.transaction?.transaction_id;
  const structure = parseDesignContent(read.design_content);
  const editable = new Map(structure.pages.map((p) => [p.index, p.editable]));
  const warnings: string[] = [];

  const opsByPage = new Map<number, EditOperation[]>();
  const add = (page: number, op: EditOperation) => opsByPage.set(page, [...(opsByPage.get(page) ?? []), op]);
  add(1, { type: 'update_title', title: input.title });
  for (const text of structure.texts) {
    const replacement = input.textChanges[text.elementId];
    if (replacement !== undefined) add(text.page, { type: 'replace_text', locator_id: text.locatorId, text: replacement });
  }
  for (const image of structure.images) {
    const assetId = input.photoFills[image.elementId];
    if (assetId) add(image.page, { type: 'update_fill', locator_id: image.locatorId, asset_type: 'image', asset_id: assetId, alt_text: 'Ảnh cưới' });
  }

  // Canva returns the edited page with every edit result; the last one per page holds all its edits.
  const editedTexts = new Map<number, TemplateText[]>();
  try {
    for (const [page, ops] of [...opsByPage.entries()].sort((a, b) => a[0] - b[0])) {
      for (let i = 0; i < ops.length; i += OPS_PER_CALL) {
        const result = await callTool(
          'edit-design',
          { transaction_id: transactionId, page_index: page, operations: ops.slice(i, i + OPS_PER_CALL), finalize: 'keep_open', is_editable: editable.get(page) ?? true },
          'Điền tên, ngày, địa điểm và ảnh của khách vào thiệp',
        );
        if (result.document?.page) editedTexts.set(page, parseDesignContent({ pages: [result.document.page] }).texts);
        for (const r of result.edit_operation_results ?? []) {
          if (!String(r.status ?? '').startsWith('applied') && r.status !== 'success') {
            warnings.push(`Trang ${page}: không áp dụng được thao tác ${r.operation_info?.type ?? ''} (${r.status ?? 'lỗi'}).`);
          }
        }
      }
    }
    await callTool('edit-design', { transaction_id: transactionId, finalize: 'commit' }, 'Lưu thiệp sau khi người dùng đã xem lại và bấm Điền vào Canva');
  } catch (error) {
    await callTool('edit-design', { transaction_id: transactionId, finalize: 'cancel' }, 'Huỷ thay đổi vì có lỗi').catch(() => undefined);
    throw error;
  }
  const written = structure.texts.filter((t) => editedTexts.has(t.page));
  const textIssues = checkWrittenTexts(written, [...editedTexts.values()].flat(), input.textChanges);
  return { designId, editUrl: `https://www.canva.com/design/${designId}/edit`, warnings, textIssues };
}
