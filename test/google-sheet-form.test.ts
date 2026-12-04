import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findPhotoLinks, findSheetLink, parseCsv, sheetToText } from '../src/forms/google-sheet-form.ts';
import { findLunarMismatches } from '../src/lunar/lunar-date-check.ts';

// Same layout as the real customer form, with made-up data.
const SAMPLE_CSV = [
  'STT,Thông tin,Nhà trai,Nhà gái',
  '1,Tên cô dâu,Trần Thị Mai,',
  '2,Tên chú rể,Lê Văn Hùng ,',
  ',Tên bố ,,Trần Văn Bình ',
  ',Tên mẹ,Phạm Thị Hoa,Đỗ Thị Lan ',
  '3,Ngày cưới/tiệc thân mật,- Lễ Thành hôn : Ngày 19/12/2026 ( 11/11 Bính Ngọ ) ,"- Lễ Vu quy : Ngày 19/12/2026 ( 11/11 Bính Ngọ ) lúc 8h00   ',
  '- Tiệc nhà gái: 18/12/2026 ( 11/11 Bính Ngọ ) "',
  '"4","Thời gian',
  'Nếu có timeline cụ thể dâu rể ghi rõ","Đón khách 10h00, vào tiệc ""10h30""",',
  '5,Địa chỉ tổ chức + Link map,,',
  '7,Link ảnh cưới,https://drive.google.com/drive/folders/abcDEF123?usp=drive_link,',
].join('\n');

test('parses quoted CSV with newlines and escaped quotes', () => {
  const rows = parseCsv(SAMPLE_CSV);
  assert.equal(rows[0].length, 4);
  assert.equal(rows.length, 9);
  assert.match(rows[5][3], /Lễ Vu quy[\s\S]*Tiệc nhà gái/);
  assert.equal(rows[6][2], 'Đón khách 10h00, vào tiệc "10h30"');
});

test('renders the form as labelled blocks per row and side, skipping empty rows', () => {
  const text = sheetToText(parseCsv(SAMPLE_CSV));
  assert.match(text, /\[Tên cô dâu\]\n- Nhà trai: Trần Thị Mai/);
  assert.match(text, /\[Tên bố\]\n- Nhà gái: Trần Văn Bình/);
  assert.match(text, /\[Tên mẹ\]\n- Nhà trai: Phạm Thị Hoa\n- Nhà gái: Đỗ Thị Lan/);
  assert.match(text, /\[Thời gian - Nếu có timeline cụ thể dâu rể ghi rõ\]/);
  assert.doesNotMatch(text, /Địa chỉ tổ chức/, 'empty form question is skipped');
  assert.doesNotMatch(text, /STT|^1$/m);
});

test('finds sheet links with gid and photo links', () => {
  assert.deepEqual(findSheetLink('xem form https://docs.google.com/spreadsheets/d/1abc_DEF-9/edit?gid=42#gid=42 nhé'), {
    url: 'https://docs.google.com/spreadsheets/d/1abc_DEF-9/edit?gid=42#gid=42',
    id: '1abc_DEF-9',
    gid: '42',
  });
  assert.equal(findSheetLink('không có link'), null);
  assert.deepEqual(findPhotoLinks(SAMPLE_CSV), ['https://drive.google.com/drive/folders/abcDEF123?usp=drive_link']);
});

test('warns when the customer-written lunar date is wrong', () => {
  const warnings = findLunarMismatches(SAMPLE_CSV);
  assert.equal(warnings.length, 1, '19/12/2026 = 11/11 is correct, 18/12/2026 is 10/11');
  assert.match(warnings[0], /18\/12\/2026 là 11\/11 .* là 10\/11 năm Bính Ngọ/);
  assert.deepEqual(findLunarMismatches('Ngày 20.12.2026 (âm lịch 12/11)'), []);
});
