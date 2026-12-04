// Asks the AI for a first draft of a template's text map: an action per text box and, for boxes that
// hold the sample couple's facts, a pattern with placeholders. The user corrects and approves it.
import type { TemplateText } from '../canva/design-structure.ts';
import { COMPUTED_FIELDS, FILTERS, MAP_FIELDS, reproducesSample, validatePattern, type BoxAction, type MapBox } from '../templates/template-map.ts';
import { generateJson } from './gemini-client.ts';

type RawProposal = {
  boxes?: Array<{ id?: string; action?: string; pattern?: string }>;
  sample_values?: Array<{ field?: string; value?: string }>;
};
export type Proposal = { boxes: MapBox[]; sampleValues: Record<string, string> };

const ACTIONS: BoxAction[] = ['keep', 'fill', 'ai', 'manual'];

function buildPrompt(texts: TemplateText[]): string {
  const fields = Object.entries({ ...MAP_FIELDS, ...COMPUTED_FIELDS }).map(([f, label]) => `- ${f}: ${label}`);
  const filters = Object.entries(FILTERS).map(([f, label]) => `- ${f}: ${label}`);
  return [
    'Bạn lập "bản đồ ô chữ" cho một template thiệp cưới tiếng Việt. Template đang chứa thông tin của một cặp đôi MẪU.',
    'Mỗi dòng là một ô chữ: mã ô | trang | chữ mẫu hiện tại (dạng JSON, \\n là xuống dòng).',
    'Với từng ô, chọn action:',
    '- "keep": tiêu đề, trang trí, câu chung không chứa thông tin riêng của cặp mẫu (ví dụ "Save the date", "Trân trọng kính mời", "Chạm để mở").',
    '- "fill": ô chứa tên, ngày, thứ, ngày âm, giờ, địa điểm, địa chỉ, tên bố mẹ, tên lễ. Viết pattern = chữ mẫu, thay từng thông tin riêng bằng {trường} hoặc {trường|bộ lọc|bộ lọc}. Giữ nguyên mọi chữ còn lại, xuống dòng (\\n), dấu câu và kiểu viết hoa, nhưng viết lại phần chữ cố định bằng tiếng Việt CÓ DẤU nếu chữ mẫu viết không dấu.',
    '- "ai": đoạn văn dài có lồng thông tin riêng mà không tách thành pattern được (lời mời dài, câu chuyện tình yêu, timeline).',
    '- "manual": thông tin riêng mà khách thường không gửi (email, số điện thoại, số tài khoản, hashtag riêng).',
    '',
    'Trường dùng được:',
    ...fields,
    'Bộ lọc dùng được (ngày dương mặc định DD.MM.YYYY; định dạng ngày khác viết bằng D, DD, M, MM, YY, YYYY và dấu phân cách, ví dụ {ceremony_solar_date|D/M}):',
    ...filters,
    'Quy tắc pattern:',
    '- Tên cặp đôi: nếu chữ mẫu chỉ là tên gọi thì dùng last1 hoặc last2 theo đúng số chữ của tên mẫu; họ tên đầy đủ thì không lọc. Chữ mẫu viết HOA thì thêm upper.',
    '- Thứ và ngày âm luôn lấy từ trường ngày dương bằng bộ lọc weekday / lunar..., không viết số cố định.',
    '- "Lễ Vu Quy" / "Lễ Thành Hôn" dùng {ceremony_name} (kèm upper nếu chữ mẫu viết hoa).',
    '- Giữ đúng thứ tự tên như chữ mẫu: xác định tên nào trong chữ mẫu là cô dâu (đã ghi trong sample_values) rồi đặt {bride_name...} đúng vị trí đó.',
    '- Ngày viết tắt giữ đúng dấu phân cách của chữ mẫu: "16.12" là {ceremony_solar_date|DD.MM}, "16/12" là {ceremony_solar_date|DD/MM}.',
    '- Pattern dựng lại bằng thông tin của cặp mẫu phải ra đúng chữ mẫu (bỏ qua dấu và hoa/thường).',
    'Đồng thời ghi sample_values: thông tin của cặp MẪU đọc được từ template, mỗi trường một giá trị; trường ngày dương ghi dạng YYYY-MM-DD.',
    '',
    'Các ô chữ:',
    ...texts.map((t) => `${t.elementId} | trang ${t.page} | ${JSON.stringify(t.text)}`),
  ].join('\n');
}

function buildSchema(ids: string[]) {
  return {
    type: 'object',
    properties: {
      boxes: {
        type: 'array',
        items: {
          type: 'object',
          properties: { id: { type: 'string', enum: ids }, action: { type: 'string', enum: ACTIONS }, pattern: { type: 'string' } },
          required: ['id', 'action'],
        },
      },
      sample_values: {
        type: 'array',
        items: { type: 'object', properties: { field: { type: 'string', enum: Object.keys(MAP_FIELDS) }, value: { type: 'string' } }, required: ['field', 'value'] },
      },
    },
    required: ['boxes', 'sample_values'],
  };
}

/**
 * A sample couple shown with 1-2 word names ("Anh Thư") means the box holds a given name, not a full
 * name (Vietnamese full names have 3+ words). Without a filter, the customer's full name would land
 * there, so the matching last1/last2 filter is added; the sample still renders identically.
 */
function shortNameFilters(pattern: string, sampleValues: Record<string, string>): string {
  return pattern.replace(/\{(bride_name|groom_name)((?:\|[^|{}]+)*)\}/g, (whole, field: string, chain: string) => {
    if (/\|last[12]\b/.test(chain)) return whole;
    const words = (sampleValues[field] ?? '').trim().split(/\s+/).filter(Boolean).length;
    return words === 1 || words === 2 ? `{${field}|last${words}${chain}}` : whole;
  });
}

const PERSON_FIELDS = ['bride_name', 'groom_name', 'bride_father', 'bride_mother', 'groom_father', 'groom_mother'];
const PERSON_PLACEHOLDER = /\{(bride_name|groom_name|bride_father|bride_mother|groom_father|groom_mother)((?:\|[^|{}]+)*)\}/g;

const DATE_PLACEHOLDER = /\{([a-z]+_solar_date)((?:\|[^|{}]+)*)\}/g;
/** Short numeric date formats seen on invitations: day/month order with optional year, any separator. */
const DATE_FORMATS = ['.', '/', '-', ' '].flatMap((s) =>
  [['DD', 'MM', 'YYYY'], ['DD', 'MM', 'YY'], ['DD', 'MM'], ['D', 'M', 'YYYY'], ['D', 'M', 'YY'], ['D', 'M']].map((parts) => parts.join(s)),
);
const isFormatFilter = (f: string) => /^(?:DD|D|MM|M|YYYY|YY|[\s./,-])+$/.test(f);

/** Variants of a date placeholder that uses a numeric format: the same date in every common format. */
function dateVariants(field: string, chain: string): string[] {
  const filters = chain.split('|').filter(Boolean);
  if (!filters.some(isFormatFilter)) return [`{${field}${chain}}`];
  const others = filters.filter((f) => !isFormatFilter(f)).map((f) => `|${f}`).join('');
  return [...new Set([`{${field}${chain}}`, ...DATE_FORMATS.map((f) => `{${field}|${f}${others}}`)])];
}

/** Variants of one person placeholder: any person field, with its own chain or a last1/last2 given name. */
function placeholderVariants(field: string, chain: string): string[] {
  const rest = chain.replace(/\|last[12]\b/g, '');
  const chains = [chain, `|last1${rest}`, `|last2${rest}`];
  const ordered = [field, ...PERSON_FIELDS.filter((f) => f !== field)];
  return [...new Set(ordered.flatMap((f) => chains.map((c) => `{${f}${c}}`)))];
}

/**
 * The AI often picks the wrong person (bride/groom swapped, a parent instead of the bride) or the wrong
 * given-name length. When its pattern does not rebuild the sample, the person placeholders are varied;
 * a variant that rebuilds the sample is provably right. Fewest changes win; unknown cases stay as they are.
 */
const REPAIRABLE = new RegExp(`${PERSON_PLACEHOLDER.source}|${DATE_PLACEHOLDER.source}`, 'g');

function repairPattern(pattern: string, sample: string, sampleValues: Record<string, string>): string {
  pattern = shortNameFilters(pattern, sampleValues);
  if (reproducesSample(pattern, sampleValues, sample)) return pattern;
  const slots = [...pattern.matchAll(REPAIRABLE)];
  if (!slots.length || slots.length > 3) return pattern;
  // Alternation: groups 1-2 are a person placeholder, groups 3-4 a date placeholder.
  const options = slots.map((m) => (m[1] ? placeholderVariants(m[1], m[2] ?? '') : dateVariants(m[3], m[4] ?? '')));
  let best: { pattern: string; changes: number } | null = null;
  const walk = (i: number, picked: string[]) => {
    if (i === slots.length) {
      let k = 0;
      const candidate = pattern.replace(REPAIRABLE, () => picked[k++]);
      const changes = picked.filter((p, j) => p !== slots[j][0]).length;
      if ((!best || changes < best.changes) && reproducesSample(candidate, sampleValues, sample)) best = { pattern: candidate, changes };
      return;
    }
    for (const option of options[i]) walk(i + 1, [...picked, option]);
  };
  walk(0, []);
  return best ? shortNameFilters((best as { pattern: string }).pattern, sampleValues) : pattern;
}

/** One box per template text in template order; invalid or missing patterns fall back to "ai". */
export function normalizeProposal(raw: RawProposal, texts: TemplateText[]): Proposal {
  const sampleValues: Record<string, string> = {};
  for (const { field, value } of raw.sample_values ?? []) {
    if (field && field in MAP_FIELDS && typeof value === 'string' && value.trim()) sampleValues[field] = value.trim();
  }
  const byId = new Map((raw.boxes ?? []).filter((b) => b.id).map((b) => [b.id!, b]));
  const boxes = texts.map((t): MapBox => {
    const b = byId.get(t.elementId);
    let action: BoxAction = ACTIONS.includes(b?.action as BoxAction) ? (b!.action as BoxAction) : 'ai';
    let pattern = typeof b?.pattern === 'string' ? b.pattern : undefined;
    if (action === 'fill' && (!pattern || validatePattern(pattern).length)) action = 'ai';
    if (action === 'fill' && pattern) pattern = repairPattern(pattern, t.text, sampleValues);
    return { elementId: t.elementId, page: t.page, sample: t.text, action, ...(action === 'fill' ? { pattern } : {}) };
  });
  return { boxes, sampleValues };
}

export async function proposeTemplateMap(texts: TemplateText[]): Promise<Proposal> {
  if (!texts.length) return { boxes: [], sampleValues: {} };
  const raw = await generateJson<RawProposal>([{ type: 'text', text: buildPrompt(texts) }], buildSchema(texts.map((t) => t.elementId)));
  return normalizeProposal(raw, texts);
}
