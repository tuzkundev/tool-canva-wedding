import { generateJson, type GeminiInput } from './gemini-client.ts';

export type PhotoClass = { theme: string; quality: number };
type RawClassification = { photos?: Array<{ index?: number; theme?: string; quality?: number }> };

const FALLBACK: PhotoClass = { theme: 'khác', quality: 5 };

const PROMPT = [
  'Đây là ảnh cưới khách gửi để làm thiệp/slide. Với MỖI ảnh (đánh số theo nhãn "Ảnh #n"), trả về:',
  '- theme: nhãn ngắn tiếng Việt cho bộ ảnh, dựa trên trang phục và bối cảnh chụp (ví dụ "áo dài đỏ", "váy cưới trắng - studio", "biển"). Các ảnh cùng bộ phải dùng CÙNG MỘT nhãn y hệt.',
  '- quality: điểm 1-10 cho mức độ đẹp để in thiệp (nét, ánh sáng, biểu cảm, bố cục). Ảnh mờ, nhắm mắt, lệch khung điểm thấp.',
].join('\n');

const SCHEMA = {
  type: 'object',
  properties: {
    photos: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          index: { type: 'integer' },
          theme: { type: 'string' },
          quality: { type: 'integer', minimum: 1, maximum: 10 },
        },
        required: ['index', 'theme', 'quality'],
      },
    },
  },
  required: ['photos'],
};

/** Normalises Gemini output into one entry per photo (index 1..count), filling gaps with a fallback. */
export function normalizeClassification(raw: RawClassification, count: number): PhotoClass[] {
  const result: PhotoClass[] = Array.from({ length: count }, () => ({ ...FALLBACK }));
  for (const item of raw.photos ?? []) {
    const i = Number(item.index) - 1;
    if (!Number.isInteger(i) || i < 0 || i >= count) continue;
    const theme = typeof item.theme === 'string' && item.theme.trim() ? item.theme.trim().toLowerCase() : FALLBACK.theme;
    const quality = Math.min(10, Math.max(1, Math.round(Number(item.quality) || FALLBACK.quality)));
    result[i] = { theme, quality };
  }
  return result;
}

/** Classifies all thumbnails (JPEG buffers) in a single Gemini request. */
export async function classifyPhotos(thumbnails: Buffer[]): Promise<PhotoClass[]> {
  if (thumbnails.length === 0) return [];
  const input: GeminiInput = [{ type: 'text', text: PROMPT }];
  thumbnails.forEach((thumb, i) => {
    input.push({ type: 'text', text: `Ảnh #${i + 1}` });
    input.push({ type: 'image', data: thumb.toString('base64'), mime_type: 'image/jpeg' });
  });
  const raw = await generateJson<RawClassification>(input, SCHEMA);
  return normalizeClassification(raw, thumbnails.length);
}
