---
phase: 5
title: "Orders use approved maps"
status: completed
priority: P1
effort: "2h"
dependencies: [2]
---

# Phase 5: Orders use approved maps

## Files
- Modify: `src/orders/order-workflow.ts` (`planTemplate` edit branch): approved + fingerprint match → `extractContent` for the fields the map uses, render "fill" boxes, `mapTemplateText` only for "ai" boxes, "manual" boxes always listed as missing. Otherwise current path + note "Mẫu chưa duyệt" / "Mẫu đã đổi, cần duyệt lại".
- Modify: `src/orders/order-store.ts` (`templateMap` status on the order), `public/app.js` (note).
- Test: rendering an order from a map (pure function).

## Verification
- `npm test`; same order 3× identical fill text.
