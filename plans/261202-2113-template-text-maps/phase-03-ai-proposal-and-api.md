---
phase: 3
title: "AI proposal and template API"
status: completed
priority: P1
effort: "2h"
dependencies: [2]
---

# Phase 3: AI proposal and template API

## Files
- Create: `src/ai/propose-template-map.ts` — Gemini gets every meaningful box + field/filter list; returns per box action + pattern, plus the sample couple's values/dates (for the reproduce check). Invalid patterns are downgraded to "ai".
- Modify: `src/server.ts` — `GET /api/templates` (list with status/stale), `POST /api/templates/propose` {designLink}, `GET /api/templates/:id`, `PUT /api/templates/:id` {boxes, approve} (validates patterns; approving recomputes fingerprint from a fresh read).
- Previews: each box returns rendered sample + reproduce ✓/✗.

## Verification
- Unit test of proposal normalisation; propose live on DAHcXIa_5wU.
