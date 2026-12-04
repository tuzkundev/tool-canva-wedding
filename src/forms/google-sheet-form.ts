// Reads the customer's Google Sheet form (rows = kinds of info, columns = "Nhà trai" / "Nhà gái")
// and turns it into plain text that keeps every value tied to its row label and column (side).

const SHEET_LINK = /https?:\/\/docs\.google\.com\/spreadsheets\/d\/([A-Za-z0-9_-]+)[^\s]*/;
const INDEX_HEADER = /^(stt|#|no\.?|số thứ tự)$/i;

export type SheetLink = { url: string; id: string; gid: string };

export function findSheetLink(text: string): SheetLink | null {
  const match = SHEET_LINK.exec(text);
  if (!match) return null;
  const gid = /[#?&]gid=(\d+)/.exec(match[0])?.[1] ?? '0';
  return { url: match[0], id: match[1], gid };
}

/** Minimal RFC 4180 CSV parser (quoted fields, escaped quotes, newlines inside quotes). */
export function parseCsv(csv: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let inQuotes = false;
  for (let i = 0; i < csv.length; i++) {
    const ch = csv[i];
    if (inQuotes) {
      if (ch === '"' && csv[i + 1] === '"') {
        field += '"';
        i++;
      } else if (ch === '"') inQuotes = false;
      else field += ch;
    } else if (ch === '"') inQuotes = true;
    else if (ch === ',') {
      row.push(field);
      field = '';
    } else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && csv[i + 1] === '\n') i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else field += ch;
  }
  if (field !== '' || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

const clean = (value: string | undefined) => (value ?? '').replace(/[ \t]+$/gm, '').trim();

/**
 * Renders the sheet as labelled blocks, e.g.
 *   [Tên bố]
 *   - Nhà gái: Nguyễn Văn A
 * The index column (STT) is dropped, the first remaining column is the row label, the others are sides.
 * Rows without any value are skipped so empty form questions are not mistaken for answers.
 */
export function sheetToText(rows: string[][]): string {
  if (rows.length < 2) return '';
  const header = rows[0].map((h) => clean(h));
  const columns = header.map((name, index) => ({ name, index })).filter((c) => !INDEX_HEADER.test(c.name));
  if (columns.length < 2) return rows.map((r) => r.map(clean).filter(Boolean).join(' | ')).join('\n');
  const [labelColumn, ...valueColumns] = columns;
  const blocks: string[] = [];
  for (const row of rows.slice(1)) {
    const label = clean(row[labelColumn.index]).replace(/\s*\n\s*/g, ' - ');
    const values = valueColumns
      .map((c) => ({ side: c.name || `Cột ${c.index + 1}`, value: clean(row[c.index]) }))
      .filter((v) => v.value);
    if (!values.length) continue;
    // Continuation lines of multi-line cells are indented so they stay attached to their column.
    blocks.push([`[${label || 'Không có nhãn'}]`, ...values.map((v) => `- ${v.side}: ${v.value.replace(/\n\s*/g, '\n    ')}`)].join('\n'));
  }
  return blocks.join('\n\n');
}

/** Downloads the sheet tab as CSV. The sheet must be shared as "Anyone with the link can view". */
export async function fetchSheetText(link: SheetLink): Promise<string> {
  const exportUrl = `https://docs.google.com/spreadsheets/d/${link.id}/export?format=csv&gid=${link.gid}`;
  const res = await fetch(exportUrl, { redirect: 'follow' });
  const type = res.headers.get('content-type') ?? '';
  if (!res.ok || !type.includes('text/csv')) {
    throw new Error('Không đọc được Google Sheet. Hãy bật chia sẻ "Bất kỳ ai có đường liên kết đều có thể xem" cho sheet, hoặc copy nội dung dán vào.');
  }
  return sheetToText(parseCsv(await res.text()));
}

/** Replaces a Google Sheet link inside the customer content with the sheet's text; other text is kept. */
export async function expandSheetLink(content: string): Promise<{ content: string; fromSheet: boolean }> {
  const link = findSheetLink(content);
  if (!link) return { content, fromSheet: false };
  const sheetText = await fetchSheetText(link);
  const rest = content.replace(link.url, '').trim();
  const combined = ['Dữ liệu form Google Sheet của khách (mỗi khối là một dòng của form, mỗi gạch đầu dòng là một cột):', sheetText, rest ? `\nGhi chú thêm của khách:\n${rest}` : '']
    .filter(Boolean)
    .join('\n');
  return { content: combined, fromSheet: true };
}

/** Photo links the customer shared (Google Drive / Google Photos), shown to the user for downloading. */
export function findPhotoLinks(content: string): string[] {
  const links = content.match(/https?:\/\/(?:drive\.google\.com|photos\.app\.goo\.gl|photos\.google\.com)\/[^\s,)]+/g) ?? [];
  return [...new Set(links)];
}
