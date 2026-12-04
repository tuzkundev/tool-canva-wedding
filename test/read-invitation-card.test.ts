import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeCardItems } from '../src/ai/read-invitation-card.ts';

test('card items are trimmed, empty values and duplicates across photos dropped', () => {
  const items = normalizeCardItems({
    items: [
      { label: ' Cô dâu ', value: ' Nguyễn Thị Lan ' },
      { label: 'Chú rể', value: '' },
      { label: 'cô dâu', value: 'nguyễn thị lan' },
      { label: '', value: 'Thứ Bảy, 20.12.2026' },
      { label: 3, value: 7 },
    ],
  });
  assert.deepEqual(items, [
    { label: 'Cô dâu', value: 'Nguyễn Thị Lan' },
    { label: 'Thông tin', value: 'Thứ Bảy, 20.12.2026' },
  ]);
});

test('missing items yield an empty list', () => {
  assert.deepEqual(normalizeCardItems({}), []);
});
