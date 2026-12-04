import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeExtraction, sidesFor } from '../src/ai/extract-content.ts';
import { normalizeClassification } from '../src/ai/classify-photos.ts';
import { orientationOf } from '../src/photos/photo-prep.ts';

const fields = ['bride_name', 'groom_name', 'solar_date', 'lunar_date'];

test('extraction keeps known fields, drops unknown ones and invalid ISO dates', () => {
  const result = normalizeExtraction(
    {
      copies: [
        {
          side: 'nha_gai',
          fields: [{ name: 'bride_name', value: ' Lan ' }, { name: 'hacker', value: 'x' }],
          solar_dates: [{ field: 'solar_date', iso: '2026-12-20' }, { field: 'groom_name', iso: '20/12' }],
        },
      ],
      unmatched: ['Lễ ăn hỏi 15/12', '', 3],
    },
    fields,
    sidesFor('both'),
  );
  assert.equal(result.copies.length, 2, 'one copy per requested side even if AI returned fewer');
  assert.deepEqual(result.copies[0].values, { bride_name: 'Lan', groom_name: '', solar_date: '', lunar_date: '' });
  assert.deepEqual(result.copies[0].solarDates, { solar_date: '2026-12-20' });
  assert.equal(result.copies[1].side, 'nha_trai');
  assert.deepEqual(result.unmatched, ['Lễ ăn hỏi 15/12']);
});

test('couple names and parents are shared across copies, venues stay per side', () => {
  const result = normalizeExtraction(
    {
      copies: [
        { side: 'nha_gai', fields: [{ name: 'bride_mother', value: 'Mẹ dâu' }, { name: 'party_venue', value: 'Nhà gái' }] },
        { side: 'nha_trai', fields: [{ name: 'groom_mother', value: 'Mẹ rể' }, { name: 'party_venue', value: 'Nhà trai' }] },
      ],
    },
    ['bride_mother', 'groom_mother', 'party_venue'],
    sidesFor('both'),
  );
  assert.deepEqual(result.copies[0].values, { bride_mother: 'Mẹ dâu', groom_mother: 'Mẹ rể', party_venue: 'Nhà gái' });
  assert.deepEqual(result.copies[1].values, { bride_mother: 'Mẹ dâu', groom_mother: 'Mẹ rể', party_venue: 'Nhà trai' });
});

test('single copy accepts the first AI copy whatever its side label', () => {
  const result = normalizeExtraction({ copies: [{ side: 'other', fields: [{ name: 'groom_name', value: 'Minh' }] }] }, fields, sidesFor('single'));
  assert.equal(result.copies[0].side, 'chung');
  assert.equal(result.copies[0].values.groom_name, 'Minh');
});

test('classification fills gaps and clamps quality', () => {
  const result = normalizeClassification({ photos: [{ index: 2, theme: ' Áo Dài ', quality: 14 }, { index: 9, theme: 'x', quality: 3 }] }, 3);
  assert.deepEqual(result, [
    { theme: 'khác', quality: 5 },
    { theme: 'áo dài', quality: 10 },
    { theme: 'khác', quality: 5 },
  ]);
});

test('orientation from dimensions', () => {
  assert.equal(orientationOf(3000, 2000), 'landscape');
  assert.equal(orientationOf(2000, 3000), 'portrait');
  assert.equal(orientationOf(1000, 1000), 'square');
});
