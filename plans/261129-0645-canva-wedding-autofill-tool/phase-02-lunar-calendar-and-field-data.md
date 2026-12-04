---
phase: 2
title: "Lunar calendar and field data"
status: done
priority: P1
effort: "3h"
dependencies: [1]
---

# Phase 2: Lunar calendar and field data

## Goal
Convert solar to Vietnamese lunar dates (UTC+7) and turn a Canva dataset plus extracted values into autofill payloads and a mismatch report.

## Files to Create / Modify
- Create: `src/lunar/vietnamese-lunar-calendar.ts` (Ho Ngoc Duc algorithm, timezone 7; returns day, month, year, leap, can-chi year; `formatLunarDate`)
- Create: `src/fields/field-data.ts` (split dataset into text fields and image slots; derive `*lunar*` fields from matching `*solar*` field ISO dates; list missing fields; build autofill `data`)
- Create: `test/vietnamese-lunar-calendar.test.ts`, `test/field-data.test.ts`

## Tasks & Steps
1. Lunar: implement new-moon / sun-longitude based conversion at UTC+7. Tests: 2024-02-10 → 1/1 Giáp Thìn; 2025-01-29 → 1/1 Ất Tỵ; 2026-02-17 → 1/1 Bính Ngọ; 1985-01-21 → 1/1 Ất Sửu (Vietnam differs from China); a leap-month date (2023 has leap month 2: 2023-03-22 → 1/2 nhuận Quý Mão).
2. Format: `ngày 01 tháng 11 năm Bính Ngọ` (leap: `tháng 2 nhuận`).
3. Lunar field rule: field name containing `lunar` takes its source from the same name with `lunar` → `solar`; code value overrides AI.
4. Payload: only non-empty text values and assigned image slots; empty fields are reported (template default text stays).

## Verification
- `node --test test/vietnamese-lunar-calendar.test.ts test/field-data.test.ts`
