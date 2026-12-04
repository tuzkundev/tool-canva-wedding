---
title: "tone-matched-photo-selection"
description: "Pick customer photos per template slot by colour tone (no editing) and flag slots that still mismatch."
status: completed
priority: P1
effort: "1d"
tags: [photos, tone, canva-mcp]
created: 2026-12-01
---

# tone-matched-photo-selection

## Overview

In no-label mode, measure the tone (B&W vs colour, brightness, warmth, colourfulness) of each slot's sample photo as rendered on the page and of each customer photo, then assign photos by smallest tone distance (theme/quality only break ties). Slots without a close match get the nearest photo plus a red "lệch tone" badge. Customer photos are never edited.

Decision record: user interview 2026-11-30 (advice in session): tone first, no colour editing, nearest + red badge when no match.

## Phases

| Phase | Name | Status |
|-------|------|--------|
| 1 | [Verify sample filters (spike)](./phase-01-start.md) | Completed |
| 2 | [Tone metrics and matching](./phase-02-tone-metrics-and-matching.md) | Completed |
| 3 | [Slot tone from rendered page](./phase-03-slot-tone-from-rendered-page.md) | Completed |
| 4 | [Review UI tone badges](./phase-04-review-ui-tone-badges.md) | Completed |
| 5 | [Calibrate and verify](./phase-05-calibrate-and-verify.md) | Completed |

## Out of scope

Colour grading/filters (incl. B&W conversion), face-aware cropping, labelled (autofill) mode, a tone/theme priority slider.

## Success Criteria

- [x] B&W slots of the test template receive the most monochrome/dark customer photos available
- [x] Every B&W-vs-colour mismatch carries a red "lệch tone" badge with reason
- [x] Uploaded photos are colour-identical to originals
- [x] Unit tests for tone metrics and assignment pass; analysis adds ≤10 s
