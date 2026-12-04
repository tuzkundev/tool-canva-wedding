---
phase: 6
title: "Post-fill check"
status: completed
priority: P1
effort: "2h"
dependencies: [1]
---

# Phase 6: Post-fill check

## Files
- Modify: `src/canva/design-structure.ts` (text height, fontSize), `src/orders/edit-mode.ts` (`createEditedCopy` compares each changed box in the edit results' `document` with the copy's original: text not written, or height grew > 15% → issue), `src/orders/order-workflow.ts` (`textIssues` in fill result), `public/app.js` (result note).
- Test: pure check function on before/after structures.

## Verification
- `npm test`; live long-name order shows the overflowing box.
