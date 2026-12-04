// Use cases of the Quản lý mẫu page: AI proposal, review checks, saving and approving a template map,
// and deciding whether an order can rely on a template's map.
import { proposeTemplateMap } from '../ai/propose-template-map.ts';
import { parseDesignId } from '../canva/design-link.ts';
import { meaningfulTexts, type TemplateText } from '../canva/design-structure.ts';
import { readTemplate } from '../orders/edit-mode.ts';
import {
  COMPUTED_FIELDS,
  FILTERS,
  loadTemplateMap,
  MAP_FIELDS,
  renderPattern,
  reproducesSample,
  saveTemplateMap,
  textFingerprint,
  validatePattern,
  type BoxAction,
  type MapBox,
  type TemplateMap,
} from './template-map.ts';

/** A made-up couple for the live preview, with long-ish names so overflow risks are visible. */
export const DEMO_VALUES: Record<string, string> = {
  bride_name: 'Nguyễn Thị Phương Loan',
  groom_name: 'Trần Trường Giang',
  bride_father: 'Nguyễn Văn Hùng',
  bride_mother: 'Lê Thị Mai',
  groom_father: 'Trần Văn Nam',
  groom_mother: 'Phạm Thị Hoa',
  ceremony_solar_date: '2026-12-19',
  ceremony_time: '10h00',
  ceremony_venue: 'Tư gia nhà gái',
  ceremony_address: 'Thôn Đông, xã Đà Bắc, tỉnh Hòa Bình',
  party_solar_date: '2026-12-20',
  party_time: '11h30',
  party_venue: 'Trung tâm tiệc cưới Hoàng Gia 2',
  party_address: '12 Lê Lợi, TP. Thanh Hóa',
};

export type BoxCheck = { problems: string[]; reproduces: boolean | null; demo: string | null; notes?: string[] };

/** Fixed text of a pattern written without Vietnamese accents ("Dam cuoi cua"), copied from an unaccented sample. */
export function unaccentedLiteral(pattern: string): string | null {
  const literal = pattern.replace(/\{[^{}]*\}/g, ' ').replace(/\s+/g, ' ').trim();
  const words = literal.match(/\p{L}+/gu) ?? [];
  const accented = /[^\x00-\x7F]/.test(literal);
  // Three or more plain-ASCII words reads like unaccented Vietnamese (or English, which the user can ignore).
  return !accented && words.length >= 3 ? literal : null;
}

/** Per-box review data: pattern problems, whether it rebuilds the sample, and a demo rendering. */
export function checkBox(box: Pick<MapBox, 'action' | 'pattern' | 'sample'>, sampleValues: Record<string, string>): BoxCheck {
  if (box.action !== 'fill') return { problems: [], reproduces: null, demo: null };
  const pattern = box.pattern ?? '';
  const problems = validatePattern(pattern);
  if (problems.length) return { problems, reproduces: false, demo: null };
  const plain = unaccentedLiteral(pattern);
  return {
    problems,
    reproduces: reproducesSample(pattern, sampleValues, box.sample),
    demo: renderPattern(pattern, { values: DEMO_VALUES, side: 'chung' }).text,
    notes: plain ? [`Chữ cố định "${plain}" đang không dấu. Nếu là tiếng Việt, hãy thêm dấu.`] : [],
  };
}

export const mapMeta = () => ({ fields: MAP_FIELDS, computedFields: COMPUTED_FIELDS, filters: FILTERS, demoValues: DEMO_VALUES });

export function mapView(map: TemplateMap, stale?: boolean) {
  return { ...map, stale: stale ?? null, checks: map.boxes.map((b) => checkBox(b, map.sampleValues)) };
}

function requireDesignId(designLink: string): string {
  const id = parseDesignId(designLink) ?? (/^[A-Za-z0-9_-]{6,40}$/.test(designLink.trim()) ? designLink.trim() : null);
  if (!id) throw new Error('Link Canva không hợp lệ. Dán link dạng https://www.canva.com/design/.../edit');
  return id;
}

async function readTexts(designId: string): Promise<{ title: string; texts: TemplateText[] }> {
  const read = await readTemplate(designId);
  return { title: read.title, texts: meaningfulTexts(read.structure.texts) };
}

/** Reads the template, asks the AI for a draft map and saves it as a draft (replacing any earlier map). */
export async function proposeMap(designLink: string) {
  const designId = requireDesignId(designLink);
  const { title, texts } = await readTexts(designId);
  if (!texts.length) throw new Error('Template này không có ô chữ nào để lập bản đồ.');
  const proposal = await proposeTemplateMap(texts);
  const map: TemplateMap = {
    designId,
    title: title || designId,
    status: 'draft',
    fingerprint: textFingerprint(texts),
    boxes: proposal.boxes,
    sampleValues: proposal.sampleValues,
    updatedAt: new Date().toISOString(),
  };
  await saveTemplateMap(map);
  return mapView(map, false);
}

/** Loads a map; with `checkStale` the template is read again to tell whether it changed since. */
export async function getMap(designId: string, checkStale: boolean) {
  const map = await loadTemplateMap(designId);
  if (!map) throw new Error('Chưa có bản đồ cho mẫu này. Dán link rồi bấm "AI đề xuất".');
  if (!checkStale) return mapView(map);
  const { texts } = await readTexts(designId);
  return mapView(map, textFingerprint(texts) !== map.fingerprint);
}

const ACTIONS: BoxAction[] = ['keep', 'fill', 'ai', 'manual'];

/**
 * Saves the user's edits. Approving requires valid patterns and an unchanged template (read again now),
 * so an approved map always matches the template it was approved against.
 */
export async function saveMap(
  designId: string,
  input: { boxes?: Array<{ elementId?: string; action?: string; pattern?: string }>; sampleValues?: Record<string, string>; approve?: boolean },
) {
  const map = await loadTemplateMap(designId);
  if (!map) throw new Error('Chưa có bản đồ cho mẫu này.');
  const edits = new Map((input.boxes ?? []).filter((b) => b.elementId).map((b) => [b.elementId!, b]));
  map.boxes = map.boxes.map((box) => {
    const edit = edits.get(box.elementId);
    if (!edit) return box;
    const action = ACTIONS.includes(edit.action as BoxAction) ? (edit.action as BoxAction) : box.action;
    const pattern = action === 'fill' ? String(edit.pattern ?? box.pattern ?? box.sample) : undefined;
    return { elementId: box.elementId, page: box.page, sample: box.sample, action, ...(pattern !== undefined ? { pattern } : {}) };
  });
  if (input.sampleValues) {
    map.sampleValues = Object.fromEntries(Object.entries(input.sampleValues).filter(([f, v]) => f in MAP_FIELDS && typeof v === 'string' && v.trim()).map(([f, v]) => [f, v.trim()]));
  }
  if (input.approve) {
    const invalid = map.boxes.filter((b) => b.action === 'fill' && validatePattern(b.pattern ?? '').length);
    if (invalid.length) throw new Error(`Còn ${invalid.length} ô có khuôn chữ lỗi (ví dụ trang ${invalid[0].page}: "${invalid[0].sample.slice(0, 40)}"). Sửa rồi duyệt lại.`);
    const { texts } = await readTexts(designId);
    if (textFingerprint(texts) !== map.fingerprint) {
      throw new Error('Mẫu trong Canva đã thay đổi so với lúc AI đề xuất. Bấm "AI đề xuất lại" để lập bản đồ theo mẫu mới.');
    }
    map.status = 'approved';
  } else {
    map.status = 'draft';
  }
  await saveTemplateMap(map);
  return mapView(map, false);
}

export type MapStatus = 'approved' | 'unapproved' | 'stale';

/** Whether an order can use the template's map: approved and the template's text boxes unchanged. */
export function resolveMapStatus(map: TemplateMap | null, texts: Array<{ elementId: string; text: string }>): { status: MapStatus; map?: TemplateMap } {
  if (!map || map.status !== 'approved') return { status: 'unapproved' };
  return textFingerprint(texts) === map.fingerprint ? { status: 'approved', map } : { status: 'stale' };
}
