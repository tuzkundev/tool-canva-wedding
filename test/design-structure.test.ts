import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildPhotoSlots, meaningfulTexts, parseDesignContent } from '../src/canva/design-structure.ts';
import { describeUneditable } from '../src/orders/edit-mode.ts';

// Trimmed copy of the real read-design shape: a scrolling page with two sections plus a fixed page.
const content = {
  pages: [
    {
      type: 'concatenated_fixed',
      isEditable: true,
      pages: [
        {
          dimensions: { height: 2000 },
          elements: [
            { type: 'text', locator_id: 'PB1-PBa-LBname', top: 300, textRegions: [{ characters: 'Ngoc Anh - ' }, { characters: 'Duc Luong' }] },
            { type: 'text', locator_id: 'PB1-PBa-LBquote', top: 280, textRegions: [{ characters: '‘' }] },
            { type: 'rect', locator_id: 'PB1-PBa-LBcover', top: 100, width: 700, height: 1500, fill: { media: { type: 'image', mediaId: 'MAcover' }, isMediaReplaceable: true } },
          ],
        },
        {
          dimensions: { height: 3000 },
          elements: [
            {
              type: 'group',
              locator_id: 'PB1-PBb-LBgroup',
              top: 500,
              // Members use section coordinates (the group starts at 500, so do its members).
              children: [
                { type: 'text', locator_id: 'PB1-PBb-LBgroup-LBdate', top: 520, textRegions: [{ characters: '21.12.2026' }] },
                { type: 'rect', locator_id: 'PB1-PBb-LBgroup-LBwide', top: 500, width: 1000, height: 600, fill: { media: { type: 'image', mediaId: 'MAwide' }, isMediaReplaceable: true } },
              ],
            },
            { type: 'embed', locator_id: 'PB1-PBb-LBmusic', top: 1200, url: 'https://www.youtube.com/watch?v=x' },
            { type: 'rect', locator_id: 'PB1-PBb-LBlocked', top: 900, width: 300, height: 300, fill: { media: { type: 'image', mediaId: 'MAicon' }, isMediaReplaceable: false } },
          ],
        },
      ],
    },
    {
      type: 'fixed',
      elements: [{ type: 'rect', locator_id: 'PB2-LBcover2', top: 0, width: 700, height: 1500, fill: { media: { type: 'image', mediaId: 'MAcover' }, isMediaReplaceable: true } }],
    },
  ],
};

test('flattens pages, sections and groups into texts and images in reading order', () => {
  const s = parseDesignContent(content);
  assert.deepEqual(s.pages, [
    { index: 1, type: 'concatenated_fixed', editable: true, width: 0 },
    { index: 2, type: 'fixed', editable: true, width: 0 },
  ]);
  assert.deepEqual(
    s.texts.map((t) => [t.elementId, t.page, t.section, t.top, t.text]),
    [
      ['LBquote', 1, 1, 280, '‘'],
      ['LBname', 1, 1, 300, 'Ngoc Anh - Duc Luong'],
      ['LBdate', 1, 2, 2520, '21.12.2026'],
    ],
  );
  assert.deepEqual(s.images.map((i) => [i.elementId, i.section, i.replaceable]), [
    ['LBcover', 1, true],
    ['LBwide', 2, true],
    ['LBlocked', 2, false],
    ['LBcover2', 3, true],
  ]);
  assert.deepEqual(meaningfulTexts(s.texts).map((t) => t.elementId), ['LBname', 'LBdate']);
  assert.deepEqual(s.others, [{ page: 1, type: 'embed', url: 'https://www.youtube.com/watch?v=x' }]);
  assert.match(describeUneditable(s)[0], /Trang 1: có nhạc\/video YouTube/);
});

test('reads each cell of a photo grid as its own image with the cell locator', () => {
  const s = parseDesignContent({
    pages: [
      {
        type: 'fixed',
        elements: [
          {
            type: 'grid',
            locator_id: 'PB1-LBgrid',
            top: 50,
            left: 10,
            width: 1000,
            height: 1200,
            templateAreas: ['a b', 'c c'],
            cells: [
              { id: 'a', locator_id: 'PB1-LBgrid-a', fill: { media: { type: 'image', mediaId: 'MAa', imageBox: { width: 600, height: 900 } }, isMediaReplaceable: true } },
              { id: 'b', locator_id: 'PB1-LBgrid-b', fill: { color: '#fff' } },
              { id: 'c', locator_id: 'PB1-LBgrid-c', fill: { media: { type: 'image', mediaId: 'MAc' }, isMediaReplaceable: true } },
            ],
          },
        ],
      },
    ],
  });
  assert.deepEqual(s.images, [
    { elementId: 'LBgrid-a', locatorId: 'PB1-LBgrid-a', page: 1, section: 1, top: 50, left: 10, width: 500, height: 600, mediaId: 'MAa', replaceable: true, holder: 'grid' },
    // "c c" spans the whole second row
    { elementId: 'LBgrid-c', locatorId: 'PB1-LBgrid-c', page: 1, section: 1, top: 650, left: 10, width: 1000, height: 600, mediaId: 'MAc', replaceable: true, holder: 'grid' },
  ]);
});

test('reads a Canva Frame (shape with an image-filled path) as a photo holder', () => {
  const s = parseDesignContent({
    pages: [
      {
        type: 'fixed',
        elements: [
          { type: 'shape', locator_id: 'PB1-LBframe', top: 10, width: 440, height: 437, paths: [{ d: 'M0 0H64V64H0z', fill: { media: { type: 'image', mediaId: 'MAcouple' }, isMediaReplaceable: true } }] },
          { type: 'shape', locator_id: 'PB1-LBdeco', top: 20, width: 100, height: 100, paths: [{ d: 'M0 0', fill: { color: { type: 'solid', color: '#fff' } } }] },
        ],
      },
    ],
  });
  assert.deepEqual(s.images, [
    { elementId: 'LBframe', locatorId: 'PB1-LBframe', page: 1, section: 1, top: 10, left: 0, width: 440, height: 437, mediaId: 'MAcouple', replaceable: true, holder: 'frame' },
  ]);
});

test('builds one slot per distinct sample photo, numbered by section, with orientation hints', () => {
  const s = parseDesignContent(content);
  const slots = buildPhotoSlots(s.images, new Set(['MAcover', 'MAwide', 'MAicon']));
  assert.deepEqual(slots.slotNames, ['s01_photo_1_doc', 's02_photo_1_ngang']);
  assert.deepEqual(slots.slotElements, { s01_photo_1_doc: ['LBcover', 'LBcover2'], s02_photo_1_ngang: ['LBwide'] });
});
