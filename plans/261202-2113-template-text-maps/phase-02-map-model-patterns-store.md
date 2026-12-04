---
phase: 2
title: "Map model, patterns, store"
status: completed
priority: P1
effort: "3h"
dependencies: [1]
---

# Phase 2: Map model, patterns, store

## Files
- Create: `src/templates/template-map.ts`
  - Fields (with Vietnamese labels): bride_name, groom_name, bride_father, bride_mother, groom_father, groom_mother, ceremony_solar_date, ceremony_time, ceremony_venue, ceremony_address, party_solar_date, party_time, party_venue, party_address; computed `ceremony_name` from side (nhà gái "Lễ Vu Quy", otherwise "Lễ Thành Hôn").
  - Box: `{ elementId, page, sample, action: 'keep'|'fill'|'ai'|'manual', pattern? }`; map: `{ designId, title, status: 'draft'|'approved', fingerprint, boxes, updatedAt }`.
  - `renderPattern(pattern, values, dates)`: filters `last1|last2|upper|lower|title`; date filters with tokens `DD D MM M YYYY YY`, `weekday`, `lunar` (existing "ngày 01 tháng 11 năm Bính Ngọ"), `lunar_dm` ("01/11"); returns `null` when a used value is missing.
  - `validatePattern` (unknown field/filter list), `reproducesSample(pattern, sampleValues, sample)` (diacritic/case/space-insensitive).
  - `fingerprint(texts)` from elementId+text of meaningful texts; store load/save/list in `.data/templates/<designId>.json`.
- Test: `test/template-map.test.ts`

## Verification
- `npm test`
