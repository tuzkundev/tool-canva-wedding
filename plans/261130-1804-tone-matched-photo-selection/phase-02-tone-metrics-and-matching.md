---
phase: 2
title: "Tone metrics and matching"
status: completed
priority: P1
effort: "3h"
dependencies: []
---

# Phase 2: Tone metrics and matching

## Files
- Create: `src/photos/photo-tone.ts` (measure: saturation → monochrome flag, mean luminance, warmth R−B, Hasler–Süsstrunk colourfulness; distance with heavy B&W/colour penalty; mismatch reason text)
- Create: `src/photos/tone-assignment.ts` (Hungarian assignment: cost = tone distance + tiny theme/quality tie-break; mismatch flags)
- Tests: `test/photo-tone.test.ts`, `test/tone-assignment.test.ts`

## Verification
- `npm test`
