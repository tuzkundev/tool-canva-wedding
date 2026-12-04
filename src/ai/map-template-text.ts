// No-label mode: the AI reads every text box of the template (its sample text tells what it is) and
// decides the new text for each copy from the customer's content.
import type { TemplateText } from '../canva/design-structure.ts';
import type { DateFact } from '../lunar/date-facts.ts';
import { SIDE_LABELS, WEDDING_RULES, type CopySide } from './extract-content.ts';
import { generateJson } from './gemini-client.ts';

export type MappedCopy = { side: CopySide; changes: Record<string, string>; unfilled: string[] };
export type TextMapping = { copies: MappedCopy[]; unmatched: string[] };

type RawMapping = {
  copies?: Array<{ side?: string; changes?: Array<{ id?: string; text?: string }>; unfilled?: unknown[] }>;
  unmatched?: unknown[];
};

function buildPrompt(content: string, texts: TemplateText[], facts: DateFact[], sides: CopySide[]): string {
  const boxes = texts.map((t) => `${t.elementId} | trang ${t.page} | ${JSON.stringify(t.text)}`).join('\n');
  const dateTable = facts.length
    ? facts.map((f) => `- ${f.solar}: ${f.weekday}, âm lịch ${f.lunar}`).join('\n')
    : '- (khách không ghi ngày dương lịch nào)';
  return [
    'Bạn là trợ lý điền thiệp cưới tiếng Việt. Template dưới đây đang chứa thông tin của một cặp đôi MẪU.',
    'Mỗi dòng là một ô chữ: mã ô | trang | chữ mẫu hiện tại. Chữ mẫu cho biết ô đó là gì (tên, ngày, giờ, địa điểm...).',
    `Hãy quyết định chữ mới cho từng ô, cho đúng ${sides.length} bản: ${sides.map((s) => `"${s}" (${SIDE_LABELS[s]})`).join(', ')}.`,
    'Quy tắc:',
    ...WEDDING_RULES,
    '- Chỉ thay những ô chứa thông tin riêng của cặp mẫu: tên cô dâu chú rể, tên bố mẹ, ngày, thứ, ngày âm, giờ, địa điểm, địa chỉ, lời mời có tên, câu chuyện tình yêu, các mốc timeline, email, số điện thoại.',
    '- Giữ nguyên các ô tiêu đề và trang trí chung (ví dụ "save the date", "Join us", "Chạm để mở", "Location", "Timeline", "Quay lại"): KHÔNG đưa vào changes.',
    '- Viết theo đúng kiểu của chữ mẫu: cùng định dạng ngày (ví dụ "21.12.2026" hay "21 Tháng 12 năm 2026"), cùng cách viết hoa, cùng dấu nối ("&" hay "-"), cùng tiền tố như "(Tức ngày ...)".',
    '- Tên cặp đôi: viết cùng độ dài với chữ mẫu. Nếu chữ mẫu chỉ là tên gọi (ví dụ "Queendy & Linda", "Ngoc Anh - Duc Luong") thì dùng TÊN GỌI của cô dâu, chú rể (bỏ họ và tên đệm, giữ số chữ tương tự chữ mẫu, ví dụ "Loan & Giang" hoặc "Phương Loan - Trường Giang"). Chỉ dùng họ tên đầy đủ khi chữ mẫu là họ tên đầy đủ. Giữ thứ tự cô dâu/chú rể như chữ mẫu.',
    '- LUÔN viết tiếng Việt có dấu đầy đủ (ví dụ "Phương Loan", "Nhà văn hóa xã Đà Bắc"), kể cả khi chữ mẫu viết không dấu. Tuyệt đối không bỏ dấu.',
    '- Thứ trong tuần và ngày âm lịch: CHỈ lấy từ bảng ngày do hệ thống tính bên dưới, không tự tính.',
    '- Không suy đoán thông tin khách không nói rõ (ví dụ nơi hai bạn gặp nhau, năm quen nhau): địa chỉ tổ chức cưới KHÔNG phải nơi gặp nhau. Không xóa bớt một phần chữ mẫu để né thông tin thiếu (ví dụ bỏ địa chỉ email rồi để câu cụt).',
    '- Ô chứa thông tin riêng nhưng khách không cung cấp (ví dụ email, một mốc timeline không có, đoạn câu chuyện tình yêu hoặc lời nhắn của cặp mẫu có mốc ngày, địa danh, kỷ niệm riêng): không bịa, ghi mã ô vào unfilled để người dùng tự sửa.',
    '- Thông tin khách gửi mà không có ô nào phù hợp thì ghi vào unmatched (mỗi ý một dòng ngắn). Link ảnh và câu hỏi trống của form không ghi vào unmatched.',
    '',
    'Bảng ngày do hệ thống tính:',
    dateTable,
    '',
    'Các ô chữ của template:',
    boxes,
    '',
    'Nội dung khách gửi:',
    '"""',
    content,
    '"""',
  ].join('\n');
}

function buildSchema(ids: string[], sides: CopySide[]) {
  return {
    type: 'object',
    properties: {
      copies: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            side: { type: 'string', enum: sides },
            changes: {
              type: 'array',
              items: { type: 'object', properties: { id: { type: 'string', enum: ids }, text: { type: 'string' } }, required: ['id', 'text'] },
            },
            unfilled: { type: 'array', items: { type: 'string', enum: ids } },
          },
          required: ['side', 'changes', 'unfilled'],
        },
      },
      unmatched: { type: 'array', items: { type: 'string' } },
    },
    required: ['copies', 'unmatched'],
  };
}

/** Keeps only known boxes, drops "changes" that equal the sample text, one copy per requested side. */
export function normalizeTextMapping(raw: RawMapping, texts: TemplateText[], sides: CopySide[]): TextMapping {
  const original = new Map(texts.map((t) => [t.elementId, t.text]));
  const copies = sides.map((side): MappedCopy => {
    const rawCopy = raw.copies?.find((c) => c.side === side) ?? (sides.length === 1 ? raw.copies?.[0] : undefined);
    const changes: Record<string, string> = {};
    for (const { id, text } of rawCopy?.changes ?? []) {
      if (id && original.has(id) && typeof text === 'string' && text.trim() && text !== original.get(id)) changes[id] = text;
    }
    const unfilled = [...new Set((rawCopy?.unfilled ?? []).filter((id): id is string => typeof id === 'string' && original.has(id) && !(id in changes)))];
    return { side, changes, unfilled };
  });
  const unmatched = (raw.unmatched ?? []).filter((x): x is string => typeof x === 'string' && x.trim() !== '').map((x) => x.trim());
  return { copies, unmatched };
}

export async function mapTemplateText(content: string, texts: TemplateText[], facts: DateFact[], sides: CopySide[]): Promise<TextMapping> {
  if (!texts.length || !content.trim()) return normalizeTextMapping({}, texts, sides);
  const raw = await generateJson<RawMapping>(
    [{ type: 'text', text: buildPrompt(content, texts, facts, sides) }],
    buildSchema(texts.map((t) => t.elementId), sides),
  );
  return normalizeTextMapping(raw, texts, sides);
}
