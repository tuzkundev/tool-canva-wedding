import { generateJson, type GeminiInput } from './gemini-client.ts';

/** One piece of information printed on a paper invitation, e.g. { label: 'Cô dâu', value: 'Nguyễn Thị Lan' }. */
export type CardItem = { label: string; value: string };
type RawCardReading = { items?: Array<{ label?: unknown; value?: unknown }> };

const PROMPT = [
  'Đây là ảnh chụp thiệp cưới giấy khách gửi (có thể gồm mặt trước, mặt sau, phong bì). Đọc toàn bộ chữ trên thiệp và liệt kê từng thông tin riêng của đám cưới này.',
  'Mỗi thông tin là một mục gồm:',
  '- label: tên ngắn tiếng Việt của thông tin, nói rõ của nhà gái hay nhà trai nếu thiệp ghi rõ. Ví dụ "Cô dâu", "Chú rể", "Bố cô dâu", "Mẹ chú rể", "Ngày cưới (dương lịch)", "Ngày cưới (âm lịch)", "Giờ đón khách nhà gái", "Lễ vu quy", "Lễ thành hôn", "Địa điểm tiệc nhà trai", "Địa chỉ nhà gái".',
  '- value: chữ in trên thiệp, chép nguyên văn, đủ dấu tiếng Việt, giữ đúng chính tả tên riêng. Không suy đoán, không tự tính ngày âm. Chữ mờ không đọc chắc được thì bỏ qua mục đó.',
  'Quy tắc:',
  '- Mỗi ý một mục. Một sự kiện có ngày, giờ, địa điểm thì tách thành các mục riêng.',
  '- Bỏ qua câu trang trí và lời mời chung chung (ví dụ "Trân trọng kính mời", "Hạnh phúc trăm năm", chữ Hỷ), số thứ tự, tên nhà in, mã QR.',
  '- Các ảnh là cùng một thiệp: thông tin trùng nhau giữa các ảnh chỉ ghi một lần.',
  '- Ảnh không phải thiệp cưới hoặc không có chữ đọc được thì trả về danh sách rỗng.',
].join('\n');

const SCHEMA = {
  type: 'object',
  properties: {
    items: {
      type: 'array',
      items: {
        type: 'object',
        properties: { label: { type: 'string' }, value: { type: 'string' } },
        required: ['label', 'value'],
      },
    },
  },
  required: ['items'],
};

/** Keeps items with a text value, trims them and drops exact duplicates. */
export function normalizeCardItems(raw: RawCardReading): CardItem[] {
  const seen = new Set<string>();
  const items: CardItem[] = [];
  for (const item of raw.items ?? []) {
    const label = typeof item?.label === 'string' ? item.label.trim() : '';
    const value = typeof item?.value === 'string' ? item.value.trim() : '';
    const key = `${label.toLowerCase()}\n${value.toLowerCase()}`;
    if (!value || seen.has(key)) continue;
    seen.add(key);
    items.push({ label: label || 'Thông tin', value });
  }
  return items;
}

/** Reads the information printed on photos (JPEG buffers) of one paper invitation in a single Gemini request. */
export async function readInvitationCard(images: Buffer[]): Promise<CardItem[]> {
  if (images.length === 0) return [];
  const input: GeminiInput = [{ type: 'text', text: PROMPT }];
  images.forEach((image, i) => {
    input.push({ type: 'text', text: `Ảnh thiệp #${i + 1}` });
    input.push({ type: 'image', data: image.toString('base64'), mime_type: 'image/jpeg' });
  });
  return normalizeCardItems(await generateJson<RawCardReading>(input, SCHEMA));
}
