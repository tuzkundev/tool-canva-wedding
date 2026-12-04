---
phase: 4
title: "Photo slot assignment"
status: done
priority: P1
effort: "2h"
dependencies: [2]
---

# Phase 4: Photo slot assignment

## Goal
Deterministically assign classified photos to image slots following the user's theme rules.

## Files to Create / Modify
- Create: `src/photos/slot-assignment.ts`
- Create: `test/slot-assignment.test.ts`

## Tasks & Steps
1. Parse slot names `sNN_photo_M` with optional orientation suffix `_doc`/`_v` (portrait) or `_ngang`/`_h` (landscape); non-conforming image fields go last and are flagged.
2. If photos exceed slots, keep the highest-quality photos (stable order on ties); the rest are `unused`.
3. Group by theme, best quality first. Keep the current theme until exhausted (spill to the next slide). When a new theme is needed for `free` slots, pick an exact-size theme, else the smallest theme larger than `free`, else the largest remaining.
4. Within a slide, match orientation hints greedily.
5. Return `{ assignments: {slot: photoId}, unused: [], emptySlots: [], warnings: [] }`.

## Verification
- `node --test test/slot-assignment.test.ts` covering: exact fit, spill to next slide, overflow dropped by quality, fewer photos than slots, orientation hints, non-conforming names.
