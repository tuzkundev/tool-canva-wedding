---
phase: 6
title: "Setup docs and verification"
status: in-progress
priority: P2
effort: "2h"
dependencies: [5]
---

# Phase 6: Setup docs and verification

## Goal
Document setup and labeling, run all automated checks, and hand the live end-to-end check to the user.

## Files to Create / Modify
- Create: `docs/huong-dan-su-dung.md` (Developer Portal app, scopes, redirect URL, MFA, `.env`, `npm install`, `npm start`, label convention, daily workflow, limits)

## Tasks & Steps
1. Write the guide in Vietnamese with the exact label convention (`bride_name`, `groom_name`, `solar_date`, `lunar_date`, `sNN_photo_M[_doc|_ngang]`, etc.).
2. Run `npm test`, boot the server, curl `/api/status` and `/`.
3. Code review of the diff.
4. Live check (user): connect Canva, check labels on 1 invitation + 1 slide template, run a ~40-photo sample order, confirm source template unchanged.

## Verification
- `npm test` green; server smoke test passes
- Live checklist completed by user
