---
phase: 5
title: "Local web UI and fill flow"
status: done
priority: P1
effort: "4h"
dependencies: [1, 2, 3, 4]
---

# Phase 5: Local web UI and fill flow

## Goal
One-page localhost UI wired to server routes: analyse, review/edit, fill, result report.

## Files to Create / Modify
- Create: `src/server.ts` (Express on `127.0.0.1:3210`)
- Create: `src/orders/order-store.ts` (per-order folder in `.data/orders/<id>/`, JSON state, Canva asset ID cache per photo)
- Create: `public/index.html`, `public/app.js`, `public/styles.css`

## Routes
- `GET /api/status` — Canva connected, Gemini key present
- `GET /oauth/start`, `GET /oauth/redirect`
- `POST /api/template/check` — dataset fields, slot parse warnings
- `POST /api/orders` (multipart: `designLink`, `content`, `copies`, `photos[]`) — dataset → photo prep → Gemini extract + classify → lunar → slot assignment → review model
- `GET /api/orders/:id/photos/:photoId` — thumbnail
- `POST /api/orders/:id/fill` (edited fields per copy, slot map) — upload used photos, autofill each copy, return links + report

## UI
Status bar with connect button; form (link, "Kiểm tra nhãn", content textarea, drop zone, 1 bản / 2 bản); review (editable fields per copy, slides with slot thumbnails, click slot then click pool photo to swap, unused pool); result (design links, missing fields, unmatched info, unused photos, warnings).

## Verification
- Server boots; `/api/status` responds; static page loads (curl)
- Full flow live with user credentials (phase 6)
