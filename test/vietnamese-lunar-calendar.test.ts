import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatLunarFromIso, solarToLunar } from '../src/lunar/vietnamese-lunar-calendar.ts';

const lunar = (iso: string) => {
  const [y, m, d] = iso.split('-').map(Number);
  return solarToLunar(d, m, y);
};

test('Tết (1/1) dates match the Vietnamese calendar', () => {
  assert.deepEqual(lunar('2024-02-10'), { day: 1, month: 1, year: 2024, leap: false, yearName: 'Giáp Thìn' });
  assert.deepEqual(lunar('2025-01-29'), { day: 1, month: 1, year: 2025, leap: false, yearName: 'Ất Tỵ' });
  assert.deepEqual(lunar('2026-02-17'), { day: 1, month: 1, year: 2026, leap: false, yearName: 'Bính Ngọ' });
  assert.deepEqual(lunar('2027-02-06'), { day: 1, month: 1, year: 2027, leap: false, yearName: 'Đinh Mùi' });
});

test('1985 Tết follows UTC+7 (differs from the Chinese calendar)', () => {
  assert.deepEqual(lunar('1985-01-21'), { day: 1, month: 1, year: 1985, leap: false, yearName: 'Ất Sửu' });
});

test('leap month is detected (2023 has leap month 2)', () => {
  assert.deepEqual(lunar('2023-03-22'), { day: 1, month: 2, year: 2023, leap: true, yearName: 'Quý Mão' });
  assert.deepEqual(lunar('2023-02-20'), { day: 1, month: 2, year: 2023, leap: false, yearName: 'Quý Mão' });
});

test('dates late in the solar year can belong to the previous lunar year', () => {
  // 2026-01-10 is still in lunar year Ất Tỵ (Tết 2026 is 17 Feb).
  const result = lunar('2026-01-10');
  assert.equal(result.year, 2025);
  assert.equal(result.month, 11);
});

test('formats ISO dates as Vietnamese lunar text', () => {
  assert.equal(formatLunarFromIso('2026-02-17'), 'ngày 01 tháng 01 năm Bính Ngọ');
  assert.equal(formatLunarFromIso('2023-03-22'), 'ngày 01 tháng 02 nhuận năm Quý Mão');
  assert.equal(formatLunarFromIso('2026-02-30'), null);
  assert.equal(formatLunarFromIso('20/12/2026'), null);
});
