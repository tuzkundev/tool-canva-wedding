import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findDateFacts } from '../src/lunar/date-facts.ts';

test('computes weekday and lunar date for each distinct solar date', () => {
  const facts = findDateFacts('Lễ 19/12/2026 (11/11), tiệc 18.12.2026, nhắc lại 19/12/2026, sai 31/02/2026');
  assert.deepEqual(facts, [
    { solar: '19/12/2026', iso: '2026-12-19', weekday: 'Thứ Bảy', lunar: 'ngày 11 tháng 11 năm Bính Ngọ' },
    { solar: '18/12/2026', iso: '2026-12-18', weekday: 'Thứ Sáu', lunar: 'ngày 10 tháng 11 năm Bính Ngọ' },
  ]);
});
