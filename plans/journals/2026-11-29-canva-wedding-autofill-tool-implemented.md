---
title: Canva wedding autofill tool implemented
date: 2026-11-29
summary: Local web tool fills tagged Canva templates via REST Autofill + Gemini; live run pending user credentials
---

# Canva wedding autofill tool implemented

## What happened
- Built a localhost tool (Node 24 native TS, Express) per plan `plans/261129-0645-canva-wedding-autofill-tool/`.
- Canva: OAuth PKCE + refresh, `GET /designs/{id}/dataset`, asset upload jobs, `POST /autofills` with `create_from_design` (source template never modified).
- Gemini Interactions API (`gemini-4-hydrogen`, free tier): one call extracts field values per copy, one call classifies all 768px thumbnails by theme and quality.
- Code (not AI) computes the Vietnamese lunar date (Ho Ngoc Duc, UTC+7) and assigns photos to `sNN_photo_M` slots (theme grouping, spill to next slide, drop lowest quality).

## Pitfalls found
- `node --test test/` treats the folder as a file; use a glob.
- sharp prebuilt cannot decode HEIC; convert with macOS `sips`.
- multer delivers UTF-8 filenames as latin1; re-decode.
- The Gemini SDK sends a `Request` object, so fetch fakes must read `input.clone().text()`.

## Verification
- 20 unit tests pass; full analyze+fill flow verified against simulated Canva/Gemini endpoints; UI checked with Playwright.

## Next steps
- User: create Developer Portal app, enable MFA, fill `.env`, tag 1 invitation + 1 slide template, run a real ~40-photo order.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
