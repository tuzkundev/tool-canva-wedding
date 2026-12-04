// Approve-once text maps for no-label templates. Each text box gets an action and, for "fill", a
// pattern such as "Đám cưới của \n{bride_name|last2} & {groom_name|last2}" that code renders from the
// customer's facts, so the same order always produces the same text.
import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import type { CopySide } from '../ai/extract-content.ts';
import { config } from '../config.ts';
import { solarToLunar } from '../lunar/vietnamese-lunar-calendar.ts';

/** Facts the customer gives, with the label shown on the Quản lý mẫu page. "*_solar_date" hold ISO dates. */
export const MAP_FIELDS: Record<string, string> = {
  bride_name: 'Họ tên cô dâu',
  groom_name: 'Họ tên chú rể',
  bride_father: 'Bố cô dâu',
  bride_mother: 'Mẹ cô dâu',
  groom_father: 'Bố chú rể',
  groom_mother: 'Mẹ chú rể',
  ceremony_solar_date: 'Ngày lễ chính (dương lịch)',
  ceremony_time: 'Giờ lễ chính',
  ceremony_venue: 'Nơi tổ chức lễ',
  ceremony_address: 'Địa chỉ nơi tổ chức lễ',
  party_solar_date: 'Ngày tiệc (dương lịch)',
  party_time: 'Giờ tiệc',
  party_venue: 'Nơi tổ chức tiệc',
  party_address: 'Địa chỉ nơi tổ chức tiệc',
};
/** Computed by code from the copy: "Lễ Vu Quy" on the bride's side, otherwise "Lễ Thành Hôn". */
export const COMPUTED_FIELDS: Record<string, string> = { ceremony_name: 'Tên lễ theo bên (Vu Quy / Thành Hôn)' };

export const FILTERS: Record<string, string> = {
  last1: 'Tên gọi 1 chữ (Loan)',
  last2: 'Tên gọi 2 chữ (Phương Loan)',
  upper: 'VIẾT HOA',
  lower: 'viết thường',
  title: 'Viết Hoa Đầu Chữ',
  weekday: 'Thứ trong tuần (Thứ Bảy)',
  lunar: 'Ngày âm đầy đủ (ngày 01 tháng 11 năm Bính Ngọ)',
  lunar_dm: 'Ngày/tháng âm (01/11)',
  lunar_day: 'Ngày âm (01)',
  lunar_month: 'Tháng âm (11)',
  lunar_year: 'Năm âm (Bính Ngọ)',
};
/** Any mix of DD, D, MM, M, YYYY, YY and separators, e.g. "DD.MM.YYYY" or "D/M". */
const DATE_FORMAT = /^(?:DD|D|MM|M|YYYY|YY|[\s./,-])+$/;

export type BoxAction = 'keep' | 'fill' | 'ai' | 'manual';
export type MapBox = { elementId: string; page: number; sample: string; action: BoxAction; pattern?: string };
export type TemplateMap = {
  designId: string;
  title: string;
  status: 'draft' | 'approved';
  /** Hash of the template's text boxes when the map was saved; a different hash means the template changed. */
  fingerprint: string;
  boxes: MapBox[];
  /** The sample couple's facts the AI read from the template, used to check that patterns rebuild the sample. */
  sampleValues: Record<string, string>;
  updatedAt: string;
};

export type RenderContext = { values: Record<string, string>; side: CopySide };

const WEEKDAYS = ['Chủ nhật', 'Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy'];
const PLACEHOLDER = /\{([a-z_]+)((?:\|[^|{}]+)*)\}/g;

const isDateField = (field: string) => field.endsWith('_solar_date');
const pad = (n: number) => String(n).padStart(2, '0');

function parseIso(iso: string): { y: number; m: number; d: number } | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim());
  if (!match) return null;
  const [y, m, d] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const check = new Date(Date.UTC(y, m - 1, d));
  return check.getUTCMonth() === m - 1 && check.getUTCDate() === d ? { y, m, d } : null;
}

function formatDate(iso: string, filter: string): string | null {
  const date = parseIso(iso);
  if (!date) return null;
  const { y, m, d } = date;
  if (filter === 'weekday') return WEEKDAYS[new Date(Date.UTC(y, m - 1, d)).getUTCDay()];
  if (filter.startsWith('lunar')) {
    const l = solarToLunar(d, m, y);
    const month = `${pad(l.month)}${l.leap ? ' nhuận' : ''}`;
    if (filter === 'lunar') return `ngày ${pad(l.day)} tháng ${month} năm ${l.yearName}`;
    if (filter === 'lunar_dm') return `${pad(l.day)}/${month}`;
    if (filter === 'lunar_day') return pad(l.day);
    if (filter === 'lunar_month') return month;
    if (filter === 'lunar_year') return l.yearName;
  }
  const tokens: Record<string, string> = { YYYY: String(y), YY: String(y).slice(2), MM: pad(m), M: String(m), DD: pad(d), D: String(d) };
  return filter.replace(/YYYY|YY|MM|M|DD|D/g, (t) => tokens[t]);
}

function applyTextFilter(text: string, filter: string): string {
  const words = text.trim().split(/\s+/);
  if (filter === 'last1') return words.slice(-1).join(' ');
  if (filter === 'last2') return words.slice(-2).join(' ');
  if (filter === 'upper') return text.toLocaleUpperCase('vi');
  if (filter === 'lower') return text.toLocaleLowerCase('vi');
  if (filter === 'title') return text.toLocaleLowerCase('vi').replace(/(^|\s)(\p{L})/gu, (_, s, c) => s + c.toLocaleUpperCase('vi'));
  return text;
}

const isDateFilter = (f: string) => f === 'weekday' || f.startsWith('lunar') || DATE_FORMAT.test(f);
const knownField = (f: string) => f in MAP_FIELDS || f in COMPUTED_FIELDS;

/** Problems in a pattern (unknown field or filter, empty pattern); empty list = valid. */
export function validatePattern(pattern: string): string[] {
  const problems: string[] = [];
  if (!pattern.trim()) problems.push('Khuôn chữ đang trống.');
  for (const [, field, chain] of pattern.matchAll(PLACEHOLDER)) {
    if (!knownField(field)) problems.push(`Không có trường "${field}".`);
    for (const filter of chain.split('|').filter(Boolean)) {
      const ok = filter in FILTERS ? !(isDateFilter(filter) && !isDateField(field)) : isDateField(field) && DATE_FORMAT.test(filter);
      if (!ok) problems.push(`Bộ lọc "${filter}" không dùng được với "${field}".`);
    }
  }
  const stray = pattern.replace(PLACEHOLDER, '');
  if (/[{}]/.test(stray)) problems.push('Có dấu { } không khớp.');
  return problems;
}

/** Fields a pattern reads (computed fields excluded). */
export const patternFields = (pattern: string) => [...pattern.matchAll(PLACEHOLDER)].map((m) => m[1]).filter((f) => f in MAP_FIELDS);

/**
 * Renders a pattern. Returns null text plus the missing fields when any value is unknown, so a box
 * is never written half-filled.
 */
export function renderPattern(pattern: string, ctx: RenderContext): { text: string | null; missing: string[] } {
  const missing: string[] = [];
  const text = pattern.replace(PLACEHOLDER, (_, field: string, chain: string) => {
    const filters = chain.split('|').filter(Boolean);
    let value = field === 'ceremony_name' ? (ctx.side === 'nha_gai' ? 'Lễ Vu Quy' : 'Lễ Thành Hôn') : (ctx.values[field] ?? '').trim();
    if (!value) {
      missing.push(field);
      return '';
    }
    if (isDateField(field)) {
      const dateFilter = filters.find(isDateFilter) ?? 'DD.MM.YYYY';
      const formatted = formatDate(value, dateFilter);
      if (formatted === null) {
        missing.push(field);
        return '';
      }
      value = formatted;
    }
    for (const f of filters.filter((f) => !isDateFilter(f))) value = applyTextFilter(value, f);
    return value;
  });
  return missing.length ? { text: null, missing: [...new Set(missing)] } : { text, missing: [] };
}

/** Compares ignoring diacritics, case and spacing: samples are often typed without accents. */
export const looseText = (s: string) =>
  s.normalize('NFD').replace(/\p{M}/gu, '').replace(/[đĐ]/g, 'd').toLowerCase().replace(/\s+/g, ' ').trim();

/** Whether the pattern, filled with the sample couple's facts, rebuilds the box's sample text. */
export function reproducesSample(pattern: string, sampleValues: Record<string, string>, sample: string, side: CopySide = 'chung'): boolean {
  const { text } = renderPattern(pattern, { values: sampleValues, side });
  return text !== null && looseText(text) === looseText(sample);
}

/** Identifies the template's text layout: changes when boxes are added, removed or their sample text edited. */
export function textFingerprint(texts: Array<{ elementId: string; text: string }>): string {
  const lines = texts.map((t) => `${t.elementId}\u0000${t.text}`).sort();
  return createHash('sha1').update(lines.join('\n')).digest('hex').slice(0, 16);
}

// ---- store: one JSON file per template in .data/templates ----

const templatesDir = path.join(config.dataDir, 'templates');
const SAFE_DESIGN_ID = /^[A-Za-z0-9_-]{6,40}$/;

function mapPath(designId: string): string {
  if (!SAFE_DESIGN_ID.test(designId)) throw new Error('Mã template không hợp lệ.');
  return path.join(templatesDir, `${designId}.json`);
}

export async function loadTemplateMap(designId: string): Promise<TemplateMap | null> {
  try {
    return JSON.parse(await readFile(mapPath(designId), 'utf8')) as TemplateMap;
  } catch {
    return null;
  }
}

export async function saveTemplateMap(map: TemplateMap): Promise<void> {
  await mkdir(templatesDir, { recursive: true });
  await writeFile(mapPath(map.designId), JSON.stringify({ ...map, updatedAt: new Date().toISOString() }, null, 2));
}

export async function listTemplateMaps(): Promise<TemplateMap[]> {
  await mkdir(templatesDir, { recursive: true });
  const files = (await readdir(templatesDir)).filter((f) => f.endsWith('.json'));
  const maps = await Promise.all(files.map((f) => loadTemplateMap(f.replace(/\.json$/, ''))));
  return maps.filter((m): m is TemplateMap => m !== null).sort((a, b) => a.title.localeCompare(b.title, 'vi'));
}
