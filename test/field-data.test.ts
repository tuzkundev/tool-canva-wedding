import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildAutofillData, deriveLunarFields, findMissingFields, splitDataset } from '../src/fields/field-data.ts';

test('splits a Canva dataset into text, image and unsupported fields', () => {
  const split = splitDataset({ bride_name: { type: 'text' }, s01_photo_1: { type: 'image' }, chart: { type: 'chart' } });
  assert.deepEqual(split, { textFields: ['bride_name'], imageFields: ['s01_photo_1'], unsupported: ['chart'] });
});

test('derives lunar fields from their solar twins and overrides AI values', () => {
  const fields = ['solar_date', 'lunar_date', 'party_solar_date', 'party_lunar_date', 'other_lunar_date'];
  const values = { solar_date: '17.02.2026', lunar_date: 'AI guess', party_solar_date: '22/03/2023' };
  const result = deriveLunarFields(fields, values, { solar_date: '2026-02-17', party_solar_date: '2023-03-22' });
  assert.equal(result.lunar_date, 'ngày 01 tháng 01 năm Bính Ngọ');
  assert.equal(result.party_lunar_date, 'ngày 01 tháng 02 nhuận năm Quý Mão');
  assert.equal(result.other_lunar_date, '', 'no solar source means empty, reported as missing');
});

test('finds missing fields and omits them from the autofill payload', () => {
  const values = { bride_name: 'Lan', groom_name: '  ', venue: 'Nhà hàng A' };
  assert.deepEqual(findMissingFields(['bride_name', 'groom_name', 'venue', 'time'], values), ['groom_name', 'time']);
  assert.deepEqual(buildAutofillData(values, { s01_photo_1: 'asset1' }), {
    bride_name: { type: 'text', text: 'Lan' },
    venue: { type: 'text', text: 'Nhà hàng A' },
    s01_photo_1: { type: 'image', asset_id: 'asset1' },
  });
});
