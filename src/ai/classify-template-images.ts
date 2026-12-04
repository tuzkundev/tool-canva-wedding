// No-label mode: decides which images of a template are sample wedding photos (to replace with the
// customer's photos) and which are decoration (frames, flowers, backgrounds, icons) to keep.
import { generateJson, type GeminiInput } from './gemini-client.ts';

export type TemplateImageInfo = {
  mediaId: string;
  thumbnail: Buffer | null;
  /** Canva's automatic tags for the image, e.g. "wedding", "frame". */
  smartTags: string[];
  /** Uploaded by the template owner (otherwise it comes from the Canva library, photo or graphic). */
  ownUpload: boolean;
  /** Sits in a Canva Frame or photo grid, i.e. a placeholder made for a photo. */
  inPhotoHolder: boolean;
};

type RawClassification = { images?: Array<{ index?: number; kind?: string }> };

const PROMPT = [
  'Đây là các ảnh đang nằm trong một template thiệp cưới online. Với MỖI ảnh (đánh số "Ảnh #n"), cho biết kind:',
  '- "photo": ảnh chụp người thật làm ảnh mẫu của cặp đôi (cô dâu, chú rể, cặp đôi, ảnh cưới, ảnh kỷ niệm) cần thay bằng ảnh của khách.',
  '- "decor": mọi thứ còn lại: khung viền, hoa lá, họa tiết, nền, icon, hình vẽ, lịch, chữ dạng ảnh, ảnh minh họa không có người thật.',
  'Quyết định theo NỘI DUNG ảnh: có người thật được chụp (kể cả ảnh đen trắng, ảnh stock của Canva, ảnh chụp tay đôi trong khung tranh) thì là "photo". Ảnh mẫu có thể do chủ template tự tải lên hoặc lấy từ thư viện Canva, cả hai đều có thể là ảnh mẫu.',
  'Gợi ý kèm mỗi ảnh: "nằm trong khung/lưới ảnh" nghĩa là ảnh được đặt trong khung ảnh (Frame) hoặc lưới ảnh của Canva, rất thường là ảnh mẫu cần thay. Thẻ là nhãn Canva tự gắn. Khung rỗng, giấy, hoa, icon, nền họa tiết là "decor".',
].join('\n');

const SCHEMA = {
  type: 'object',
  properties: {
    images: {
      type: 'array',
      items: { type: 'object', properties: { index: { type: 'integer' }, kind: { type: 'string', enum: ['photo', 'decor'] } }, required: ['index', 'kind'] },
    },
  },
  required: ['images'],
};

/** Media IDs judged to be sample photos. Anything the AI did not label "photo" is kept as decoration. */
export function normalizeImageKinds(raw: RawClassification, images: TemplateImageInfo[]): Set<string> {
  const photos = new Set<string>();
  for (const item of raw.images ?? []) {
    const image = images[Number(item.index) - 1];
    if (image && item.kind === 'photo') photos.add(image.mediaId);
  }
  return photos;
}

export async function classifyTemplateImages(images: TemplateImageInfo[]): Promise<Set<string>> {
  const withThumbs = images.filter((i) => i.thumbnail);
  if (!withThumbs.length) return new Set();
  const input: GeminiInput = [{ type: 'text', text: PROMPT }];
  withThumbs.forEach((image, i) => {
    const hints = [
      image.inPhotoHolder ? 'nằm trong khung/lưới ảnh' : 'ảnh rời',
      image.ownUpload ? 'tự tải lên' : 'thư viện Canva',
      image.smartTags.length ? `thẻ: ${image.smartTags.slice(0, 8).join(', ')}` : '',
    ].filter(Boolean).join('; ');
    input.push({ type: 'text', text: `Ảnh #${i + 1} (${hints})` });
    input.push({ type: 'image', data: image.thumbnail!.toString('base64'), mime_type: 'image/png' });
  });
  return normalizeImageKinds(await generateJson<RawClassification>(input, SCHEMA), withThumbs);
}
