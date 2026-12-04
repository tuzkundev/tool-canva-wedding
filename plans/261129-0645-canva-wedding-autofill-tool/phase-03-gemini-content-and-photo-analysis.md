---
phase: 3
title: "Gemini content and photo analysis"
status: done
priority: P1
effort: "3h"
dependencies: [1]
---

# Phase 3: Gemini content and photo analysis

## Goal
Two Gemini calls per order: one extracts text field values per copy, one classifies all photo thumbnails by theme, quality and subject.

## Files to Create / Modify
- Create: `src/ai/gemini-client.ts` (`@google/genai` Interactions API, JSON schema output, readable errors for missing key / 429 quota)
- Create: `src/ai/extract-content.ts` (prompt with field names, copies `single` | `bride` + `groom`, Vietnamese wedding conventions; output `copies[{side, fields[{name,value}]}]`, `solarDates[{field, iso}]`, `unmatched[]`)
- Create: `src/ai/classify-photos.ts` (one request with all thumbnails; output `photos[{index, theme, quality, subject}]`, consistent theme labels)
- Create: `src/photos/photo-prep.ts` (sharp: EXIF rotate, 768 px JPEG thumbnail, orientation; 3000 px JPEG for Canva upload)
- Create: `test/ai-response-parsing.test.ts`

## Tasks & Steps
1. Client reads `GEMINI_API_KEY`, `GEMINI_MODEL` (default `gemini-4-hydrogen`).
2. Extraction rules: fill only listed fields; leave lunar fields empty (code computes); keep long text verbatim; bride side lists bride family as host, groom side the groom family; put info with no matching field in `unmatched`.
3. Normalise responses defensively: unknown field names dropped, missing photos default to theme `khác`, quality 5.
4. Thumbnails keep total inline payload well under 20 MB (40 × ~100 KB).

## Verification
- `node --test test/ai-response-parsing.test.ts`
- Live Gemini call needs the user's key (phase 6)

## Risks
- Free tier rate limits and content used to improve Google products (accepted by user).
