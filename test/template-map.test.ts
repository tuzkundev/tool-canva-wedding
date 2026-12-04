import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPattern, reproducesSample, textFingerprint, validatePattern } from '../src/templates/template-map.ts';

const values = {
  bride_name: 'Nguyễn Thị Phương Loan',
  groom_name: 'Trần Trường Giang',
  ceremony_solar_date: '2026-12-19',
  ceremony_venue: 'Nhà văn hóa xã Đà Bắc',
};

test('renders names with short-name and case filters', () => {
  const r = renderPattern('Đám cưới của \n{bride_name|last2} & {groom_name|last1|upper}', { values, side: 'chung' });
  assert.equal(r.text, 'Đám cưới của \nPhương Loan & GIANG');
});

test('renders dates: custom format, weekday and lunar from code', () => {
  const r = renderPattern('{ceremony_solar_date|weekday}, {ceremony_solar_date|D/M/YYYY} ({ceremony_solar_date|lunar_dm} âm)', { values, side: 'chung' });
  assert.equal(r.text, 'Thứ Bảy, 19/12/2026 (11/11 âm)');
  assert.equal(renderPattern('{ceremony_solar_date}', { values, side: 'chung' }).text, '19.12.2026', 'default DD.MM.YYYY');
  assert.equal(renderPattern('{ceremony_solar_date|lunar}', { values, side: 'chung' }).text, 'ngày 11 tháng 11 năm Bính Ngọ');
});

test('ceremony name follows the copy side', () => {
  assert.equal(renderPattern('{ceremony_name|upper}', { values, side: 'nha_gai' }).text, 'LỄ VU QUY');
  assert.equal(renderPattern('{ceremony_name}', { values, side: 'nha_trai' }).text, 'Lễ Thành Hôn');
});

test('a missing value leaves the whole box unrendered', () => {
  const r = renderPattern('{party_venue} - {ceremony_venue}', { values, side: 'chung' });
  assert.deepEqual(r, { text: null, missing: ['party_venue'] });
  assert.deepEqual(renderPattern('{party_solar_date|weekday}', { values: { party_solar_date: '21.12.2026' }, side: 'chung' }).missing, ['party_solar_date'], 'non-ISO date is missing');
});

test('validates fields, filters and braces', () => {
  assert.deepEqual(validatePattern('{bride_name|last2} & {ceremony_solar_date|DD.MM}'), []);
  assert.equal(validatePattern('{bride_nam}').length, 1);
  assert.equal(validatePattern('{bride_name|weekday}').length, 1, 'date filter on a name');
  assert.equal(validatePattern('{ceremony_solar_date|xyz}').length, 1);
  assert.equal(validatePattern('{bride_name').length, 1);
  assert.equal(validatePattern('  ').length, 1);
});

test('sample check ignores accents, case and spacing', () => {
  const sample = { bride_name: 'Anh Thư', groom_name: 'Công Giang', ceremony_solar_date: '2026-12-16' };
  assert.ok(reproducesSample('Đám cưới của \n{bride_name|last2} & {groom_name|last2}', sample, 'Dam cuoi cua \nAnh Thu & Cong Giang'));
  assert.ok(!reproducesSample('{bride_name|last1} & {groom_name|last1}', sample, 'Anh Thu & Cong Giang'));
  assert.ok(reproducesSample('{ceremony_solar_date|DD.MM.YYYY}', sample, '16.12.2026'));
});

test('fingerprint changes when a box changes, not when order changes', () => {
  const a = [{ elementId: 'LB1', text: 'A' }, { elementId: 'LB2', text: 'B' }];
  assert.equal(textFingerprint(a), textFingerprint([...a].reverse()));
  assert.notEqual(textFingerprint(a), textFingerprint([{ elementId: 'LB1', text: 'A' }, { elementId: 'LB2', text: 'C' }]));
});

test('proposal: one box per text, bad patterns fall back to "ai", sample values filtered', async () => {
  const { normalizeProposal } = await import('../src/ai/propose-template-map.ts');
  const texts = [
    { elementId: 'LBname', page: 1, section: 1, top: 0, text: 'Anh Thu & Cong Giang' },
    { elementId: 'LBbad', page: 1, section: 1, top: 1, text: 'x' },
    { elementId: 'LBnone', page: 2, section: 2, top: 0, text: 'Save the date' },
    { elementId: 'LBswap', page: 2, section: 2, top: 1, text: 'Thu & Giang' },
  ];
  const p = normalizeProposal(
    {
      boxes: [
        { id: 'LBname', action: 'fill', pattern: '{bride_name|last2} & {groom_name|last2}' },
        { id: 'LBbad', action: 'fill', pattern: '{bride_nam}' },
        { id: 'LBswap', action: 'fill', pattern: '{groom_name|last1} & {bride_name|last1}' },
        { id: 'LBhack', action: 'keep' },
      ],
      sample_values: [{ field: 'bride_name', value: ' Anh Thư ' }, { field: 'groom_name', value: 'Công Giang' }, { field: 'evil', value: 'x' }],
    },
    texts,
  );
  assert.deepEqual(p.boxes.map((b) => [b.elementId, b.action, b.pattern]), [
    ['LBname', 'fill', '{bride_name|last2} & {groom_name|last2}'],
    ['LBbad', 'ai', undefined],
    ['LBnone', 'ai', undefined],
    ['LBswap', 'fill', '{bride_name|last1} & {groom_name|last1}'],
  ], 'swapped couple is repaired only because the swap rebuilds the sample');
  assert.deepEqual(p.sampleValues, { bride_name: 'Anh Thư', groom_name: 'Công Giang' });
});

test('orders use a map only when approved and the template is unchanged', async () => {
  const { resolveMapStatus } = await import('../src/templates/template-service.ts');
  const texts = [{ elementId: 'LB1', text: 'A' }];
  const map = { designId: 'DAHtest01', title: 't', status: 'approved' as const, fingerprint: textFingerprint(texts), boxes: [], sampleValues: {}, updatedAt: '' };
  assert.equal(resolveMapStatus(null, texts).status, 'unapproved');
  assert.equal(resolveMapStatus({ ...map, status: 'draft' }, texts).status, 'unapproved');
  assert.equal(resolveMapStatus(map, texts).status, 'approved');
  assert.equal(resolveMapStatus(map, [{ elementId: 'LB1', text: 'B' }]).status, 'stale');
});

test('short sample names get a given-name filter so full customer names do not land in them', async () => {
  const { normalizeProposal } = await import('../src/ai/propose-template-map.ts');
  const texts = [
    { elementId: 'A', page: 1, section: 1, top: 0, text: 'Dam cuoi cua \nAnh Thu & Cong Giang' },
    { elementId: 'B', page: 1, section: 1, top: 1, text: 'Thu' },
  ];
  const p = normalizeProposal(
    {
      boxes: [
        { id: 'A', action: 'fill', pattern: 'Dam cuoi cua \n{bride_name} & {groom_name|upper}' },
        { id: 'B', action: 'fill', pattern: '{bride_name|last1}' },
      ],
      sample_values: [{ field: 'bride_name', value: 'Anh Thư' }, { field: 'groom_name', value: 'Công Giang' }],
    },
    texts,
  );
  assert.equal(p.boxes[0].pattern, 'Dam cuoi cua \n{bride_name|last2} & {groom_name|last2|upper}');
  assert.equal(p.boxes[1].pattern, '{bride_name|last1}', 'existing filter kept');
});

test('review flags unaccented fixed text', async () => {
  const { checkBox, unaccentedLiteral } = await import('../src/templates/template-service.ts');
  assert.equal(unaccentedLiteral('Dam cuoi cua \n{bride_name|last2}'), 'Dam cuoi cua');
  assert.equal(unaccentedLiteral('Đám cưới của {bride_name}'), null);
  assert.equal(unaccentedLiteral('{bride_name} & {groom_name}'), null);
  const c = checkBox({ action: 'fill', pattern: 'Dam cuoi cua {bride_name|last2}', sample: 'Dam cuoi cua Anh Thu' }, { bride_name: 'Anh Thư' });
  assert.equal(c.reproduces, true);
  assert.equal(c.notes?.length, 1);
});

test('repair picks the right person and given-name length only when it rebuilds the sample', async () => {
  const { normalizeProposal } = await import('../src/ai/propose-template-map.ts');
  const texts = [
    { elementId: 'A', page: 1, section: 1, top: 0, text: 'Anh Thu' },
    { elementId: 'B', page: 1, section: 1, top: 1, text: 'Thu & Giang' },
    { elementId: 'C', page: 1, section: 1, top: 2, text: 'Hoang Gia' },
    { elementId: 'D', page: 1, section: 1, top: 3, text: 'Thu & Giang - 16.12.26' },
  ];
  const p = normalizeProposal(
    {
      boxes: [
        { id: 'A', action: 'fill', pattern: '{bride_mother}' },
        { id: 'B', action: 'fill', pattern: '{bride_name|last2} & {groom_name|last2}' },
        { id: 'C', action: 'fill', pattern: '{bride_name}' },
        { id: 'D', action: 'fill', pattern: '{groom_name|last1} & {bride_name|last1} - {ceremony_solar_date|YY.MM.DD}' },
      ],
      sample_values: [{ field: 'bride_name', value: 'Anh Thư' }, { field: 'groom_name', value: 'Công Giang' }, { field: 'ceremony_solar_date', value: '2026-12-16' }],
    },
    texts,
  );
  assert.deepEqual(p.boxes.map((b) => b.pattern), ['{bride_name|last2}', '{bride_name|last1} & {groom_name|last1}', '{bride_name|last2}', '{bride_name|last1} & {groom_name|last1} - {ceremony_solar_date|DD.MM.YY}'], 'no variant rebuilds "Hoang Gia": left for the user');
});
