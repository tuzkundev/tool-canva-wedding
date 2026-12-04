import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fieldsUsedByMap, fillFromMap } from '../src/templates/fill-from-map.ts';
import type { TemplateMap } from '../src/templates/template-map.ts';

const map: TemplateMap = {
  designId: 'DAHtest01',
  title: 'Mẫu thử',
  status: 'approved',
  fingerprint: 'x',
  sampleValues: {},
  updatedAt: '',
  boxes: [
    { elementId: 'LBtitle', page: 1, sample: 'Save the date', action: 'keep' },
    { elementId: 'LBnames', page: 1, sample: 'Anh Thu & Cong Giang', action: 'fill', pattern: '{bride_name|last2} & {groom_name|last2}' },
    { elementId: 'LBdate', page: 2, sample: 'Thứ Tư, 16.12.2026', action: 'fill', pattern: '{ceremony_solar_date|weekday}, {ceremony_solar_date}' },
    { elementId: 'LBparty', page: 2, sample: 'Tiệc lúc 18h', action: 'fill', pattern: '{ceremony_name|upper} - Tiệc lúc {party_time}' },
    { elementId: 'LBstory', page: 3, sample: 'Chúng mình gặp nhau...', action: 'ai' },
    { elementId: 'LBmail', page: 3, sample: 'a@b.com', action: 'manual' },
  ],
};

const copy = (side: 'nha_gai' | 'nha_trai', extra: Record<string, string> = {}) => ({
  side,
  values: { bride_name: 'Nguyễn Thị Phương Loan', groom_name: 'Trần Trường Giang', ceremony_solar_date: '19.12.2026', party_time: '', ...extra },
  solarDates: { ceremony_solar_date: '2026-12-19' },
});

test('extracts only the fields the patterns use', () => {
  assert.deepEqual(fieldsUsedByMap(map).sort(), ['bride_name', 'ceremony_solar_date', 'groom_name', 'party_time']);
});

test('renders fill boxes per copy, takes AI text for ai boxes, leaves manual and incomplete boxes empty', () => {
  const ai = { copies: [{ side: 'nha_gai' as const, changes: { LBstory: 'Loan và Giang gặp nhau…' }, unfilled: [] }], unmatched: [] };
  const fill = fillFromMap(map, [copy('nha_gai', { party_time: '18h' }), copy('nha_trai')], ai);
  assert.deepEqual(fill.textFields, ['LBnames', 'LBdate', 'LBparty', 'LBstory', 'LBmail'], 'keep boxes are not shown');
  assert.equal(fill.fieldLabels.LBdate, 'Trang 2: Thứ Tư, 16.12.2026');
  assert.deepEqual(fill.copies[0].values, {
    LBnames: 'Phương Loan & Trường Giang',
    LBdate: 'Thứ Bảy, 19.12.2026',
    LBparty: 'LỄ VU QUY - Tiệc lúc 18h',
    LBstory: 'Loan và Giang gặp nhau…',
    LBmail: '',
  });
  assert.equal(fill.copies[1].values.LBparty, '', 'missing party time leaves the box for the user');
  assert.equal(fill.copies[1].values.LBstory, '');
});

test('same input always renders the same text', () => {
  const a = fillFromMap(map, [copy('nha_gai')], null);
  const b = fillFromMap(map, [copy('nha_gai')], null);
  assert.deepEqual(a, b);
});
