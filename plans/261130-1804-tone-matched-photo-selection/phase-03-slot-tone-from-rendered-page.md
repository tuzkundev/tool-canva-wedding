---
phase: 3
title: "Slot tone from rendered page"
status: completed
priority: P1
effort: "3h"
dependencies: [1, 2]
---

# Phase 3: Slot tone from rendered page

## Files
- Modify: `src/canva/design-structure.ts` (keep left/top/width/height per image for cropping)
- Modify: `src/orders/edit-mode.ts` (slot tones), `src/orders/order-workflow.ts` (use tone assignment in edit mode; store photo + slot tones), `src/orders/order-store.ts`

## Steps
1. Tone source per phase-1 finding.
2. Customer photo tones from existing 768px thumbnails.
3. Edit mode: tone assignment replaces theme assignment; autofill mode unchanged.

## Verification
- `npm test`; live analyze on both real templates.
