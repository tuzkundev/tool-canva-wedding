---
phase: 4
title: "Review UI tone badges"
status: completed
priority: P2
effort: "2h"
dependencies: [3]
---

# Phase 4: Review UI tone badges

## Files
- Modify: `public/app.js`, `public/styles.css`, `src/orders/order-workflow.ts` (result report)

## Steps
1. Red badge + reason on mismatched slots; recomputed client-side on swaps (tone data in review model).
2. Pool sorted by tone fit for the selected slot.
3. Result page lists slots still mismatched.

## Verification
- Playwright run through review with real order data, no JS errors.
