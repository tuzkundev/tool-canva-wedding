import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeTextMapping } from '../src/ai/map-template-text.ts';
import { normalizeImageKinds } from '../src/ai/classify-template-images.ts';
import { sidesFor } from '../src/ai/extract-content.ts';

const texts = [
  { elementId: 'LBname', page: 1, section: 1, top: 0, text: 'Queendy & Linda' },
  { elementId: 'LBdate', page: 1, section: 1, top: 10, text: '21.12.2026' },
  { elementId: 'LBmail', page: 2, section: 2, top: 0, text: 'qenlin@gmail.com' },
];

test('text mapping keeps known boxes, drops unchanged text and unknown ids', () => {
  const result = normalizeTextMapping(
    {
      copies: [
        {
          side: 'nha_gai',
          changes: [{ id: 'LBname', text: 'Loan & Giang' }, { id: 'LBdate', text: '21.12.2026' }, { id: 'LBhack', text: 'x' }],
          unfilled: ['LBmail', 'LBname', 'nope'],
        },
      ],
      unmatched: ['Lễ ăn hỏi 15/12', ''],
    },
    texts,
    sidesFor('both'),
  );
  assert.deepEqual(result.copies[0], { side: 'nha_gai', changes: { LBname: 'Loan & Giang' }, unfilled: ['LBmail'] });
  assert.deepEqual(result.copies[1], { side: 'nha_trai', changes: {}, unfilled: [] }, 'missing side still gets an entry');
  assert.deepEqual(result.unmatched, ['Lễ ăn hỏi 15/12']);
});

test('sample couple details are detected in unchanged boxes', async () => {
  const { looksLikeSampleDetails } = await import('../src/orders/order-workflow.ts');
  assert.equal(looksLikeSampleDetails('15.05.2025 -  DẠM NGÕ'), true);
  assert.equal(looksLikeSampleDetails('If there any questions, email us on: qenlin@gmail.com'), true);
  assert.equal(looksLikeSampleDetails('Gọi 0912345678'), true);
  assert.equal(looksLikeSampleDetails('Có những cuộc gặp gỡ '.repeat(15)), true);
  assert.equal(looksLikeSampleDetails('save the date'), false);
  assert.equal(looksLikeSampleDetails('Chạm để mở'), false);
});

test('image kinds: only images labelled "photo" are replaced', () => {
  const images = ['MA1', 'MA2', 'MA3'].map((mediaId) => ({ mediaId, thumbnail: Buffer.from('x'), smartTags: [], ownUpload: true, inPhotoHolder: false }));
  const photos = normalizeImageKinds({ images: [{ index: 1, kind: 'photo' }, { index: 2, kind: 'decor' }, { index: 9, kind: 'photo' }] }, images);
  assert.deepEqual([...photos], ['MA1']);
});
