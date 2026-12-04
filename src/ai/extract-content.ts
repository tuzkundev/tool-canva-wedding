import { isLunarField } from '../fields/field-data.ts';
import { generateJson } from './gemini-client.ts';

export type CopySide = 'chung' | 'nha_gai' | 'nha_trai';
export const SIDE_LABELS: Record<CopySide, string> = { chung: 'Bản chung', nha_gai: 'Nhà gái', nha_trai: 'Nhà trai' };

export type ExtractedCopy = { side: CopySide; values: Record<string, string>; solarDates: Record<string, string> };
export type Extraction = { copies: ExtractedCopy[]; unmatched: string[] };

type RawExtraction = {
  copies?: Array<{ side?: string; fields?: Array<{ name?: string; value?: string }>; solar_dates?: Array<{ field?: string; iso?: string }> }>;
  unmatched?: unknown[];
};

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

export function sidesFor(copyMode: 'single' | 'both'): CopySide[] {
  return copyMode === 'both' ? ['nha_gai', 'nha_trai'] : ['chung'];
}

/** Rules shared by every prompt that fills a wedding invitation from customer content. */
export const WEDDING_RULES = [
  '- Chỉ dùng thông tin có trong nội dung khách. Không bịa. Không có thông tin thì để chuỗi rỗng.',
  '- Giữ nguyên văn chữ của khách, kể cả khi dài. Không rút gọn, không sửa chính tả tên riêng.',
  '- Bản "nha_gai" là thiệp nhà gái: gia đình chủ hôn, địa điểm, giờ, ngày là của nhà gái (lễ vu quy, tiệc/cỗ nhà gái). Bản "nha_trai" là thiệp nhà trai: của nhà trai (lễ thành hôn, tiệc nhà trai). Bản "chung" dùng thông tin chính của đơn.',
  '- Nếu nội dung là form dạng bảng có cột "Nhà trai" và "Nhà gái": thông tin ở cột Nhà trai thuộc bản nha_trai, cột Nhà gái thuộc bản nha_gai. Thông tin chỉ điền ở một cột nhưng là của chung (tên cô dâu, tên chú rể, câu chuyện tình yêu) thì dùng cho mọi bản. Dòng tên bố/mẹ: cột Nhà trai là bố/mẹ chú rể, cột Nhà gái là bố/mẹ cô dâu, và tên bố mẹ của cả hai bên dùng cho mọi bản.',
];

function buildPrompt(content: string, fields: string[], sides: CopySide[]): string {
  return [
    'Bạn là trợ lý điền thiệp cưới tiếng Việt. Đọc nội dung khách gửi (tin nhắn tự do hoặc dữ liệu form) và điền vào các trường của template.',
    `Các trường cần điền (tên trường tiếng Anh, đoán ý nghĩa theo tên): ${fields.join(', ')}.`,
    `Tạo đúng ${sides.length} bản: ${sides.map((s) => `"${s}" (${SIDE_LABELS[s]})`).join(', ')}.`,
    'Quy tắc:',
    ...WEDDING_RULES,
    '- Trường có chữ "ceremony" là lễ chính (lễ thành hôn hoặc lễ vu quy); trường có chữ "party" là tiệc cưới/ăn cỗ. Trường có chữ "map" là link Google Maps tương ứng. Giờ giấc ghi đúng như khách viết, ví dụ "Đón khách lúc 10h00, vào tiệc 10h30".',
    '- Ngày dương lịch hiển thị dạng DD.MM.YYYY. Với mỗi trường ngày dương lịch (tên chứa "solar"), ghi thêm vào solar_dates ngày đó dạng YYYY-MM-DD. Không tự tính ngày âm.',
    '- Thông tin khách gửi mà không có trường nào phù hợp thì ghi vào unmatched (mỗi ý một dòng ngắn, tiếng Việt). Link ảnh (Google Drive, Google Photos) và câu hỏi trống của form không phải nội dung thiệp, không ghi vào unmatched.',
    '',
    'Nội dung khách gửi:',
    '"""',
    content,
    '"""',
  ].join('\n');
}

function buildSchema(fields: string[], sides: CopySide[]) {
  return {
    type: 'object',
    properties: {
      copies: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            side: { type: 'string', enum: sides },
            fields: {
              type: 'array',
              items: {
                type: 'object',
                properties: { name: { type: 'string', enum: fields }, value: { type: 'string' } },
                required: ['name', 'value'],
              },
            },
            solar_dates: {
              type: 'array',
              items: {
                type: 'object',
                properties: { field: { type: 'string' }, iso: { type: 'string', description: 'YYYY-MM-DD' } },
                required: ['field', 'iso'],
              },
            },
          },
          required: ['side', 'fields', 'solar_dates'],
        },
      },
      unmatched: { type: 'array', items: { type: 'string' } },
    },
    required: ['copies', 'unmatched'],
  };
}

// Couple names, parents and the love story are the same on every copy; venues, times and dates are per side.
const COMMON_FIELD = /^(bride|groom)_(name|father|mother|parents?)$|^love_story$/i;

/** Fills a common field that is empty in one copy from another copy that has it. */
function shareCommonFields(copies: ExtractedCopy[]): void {
  if (copies.length < 2) return;
  for (const field of Object.keys(copies[0].values).filter((f) => COMMON_FIELD.test(f))) {
    const known = copies.map((c) => c.values[field]).find((v) => v);
    if (known) for (const copy of copies) copy.values[field] ||= known;
  }
}

/** Normalises Gemini output: drops unknown fields/sides, guarantees one copy per requested side. */
export function normalizeExtraction(raw: RawExtraction, textFields: string[], sides: CopySide[]): Extraction {
  const allowed = new Set(textFields);
  const copies = sides.map((side): ExtractedCopy => {
    const rawCopy = raw.copies?.find((c) => c.side === side) ?? (sides.length === 1 ? raw.copies?.[0] : undefined);
    const values: Record<string, string> = Object.fromEntries(textFields.map((f) => [f, '']));
    for (const { name, value } of rawCopy?.fields ?? []) {
      if (name && allowed.has(name) && typeof value === 'string') values[name] = value.trim();
    }
    const solarDates: Record<string, string> = {};
    for (const { field, iso } of rawCopy?.solar_dates ?? []) {
      if (field && allowed.has(field) && typeof iso === 'string' && ISO_DATE.test(iso.trim())) solarDates[field] = iso.trim();
    }
    return { side, values, solarDates };
  });
  shareCommonFields(copies);
  const unmatched = (raw.unmatched ?? []).filter((x): x is string => typeof x === 'string' && x.trim() !== '').map((x) => x.trim());
  return { copies, unmatched };
}

export async function extractContent(content: string, textFields: string[], sides: CopySide[]): Promise<Extraction> {
  const askable = textFields.filter((f) => !isLunarField(f));
  if (askable.length === 0 || !content.trim()) return normalizeExtraction({}, textFields, sides);
  const raw = await generateJson<RawExtraction>([{ type: 'text', text: buildPrompt(content, askable, sides) }], buildSchema(askable, sides));
  return normalizeExtraction(raw, textFields, sides);
}
