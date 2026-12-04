---
title: "canva-wedding-autofill-tool"
description: "Local web tool that fills tagged Canva wedding templates with customer text and AI-selected photos via Canva Autofill and Gemini."
status: in-progress
priority: P1
effort: "2d"
tags: [canva, autofill, gemini, local-web]
created: 2026-11-29
---

# canva-wedding-autofill-tool

## Overview

A localhost web page (Node 24 + Express) where the user pastes a tagged Canva design link, customer content and drops photos. Gemini extracts field values and classifies photos by theme; code computes the Vietnamese lunar date and assigns photos to `sNN_photo_M` slots; the user reviews, then the tool uploads photos and calls Canva `POST /v1/autofills` (`create_from_design`) for one or two copies and returns design links plus a mismatch report.

Decision record: `../reports/261129-0112-brainstorm-canva-wedding-autofill.md`.

## Goals

| # | Goal | Priority |
|---|------|----------|
| 1 | Fill text + image fields of a tagged template into a new design without touching the source | P1 |
| 2 | AI picks photos: theme-grouped per slide, overflow to next slide, extras dropped and listed | P1 |
| 3 | One copy or two copies (bride side / groom side) per order | P1 |
| 4 | Report missing fields, unmatched customer info, unused photos; ≤5 min per order | P1 |

## Phases

| Phase | Name | Status |
|-------|------|--------|
| 1 | [Project setup and Canva client](./phase-01-start.md) | Completed |
| 2 | [Lunar calendar and field data](./phase-02-lunar-calendar-and-field-data.md) | Completed |
| 3 | [Gemini content and photo analysis](./phase-03-gemini-content-and-photo-analysis.md) | Completed |
| 4 | [Photo slot assignment](./phase-04-photo-slot-assignment.md) | Completed |
| 5 | [Local web UI and fill flow](./phase-05-local-web-ui-and-fill-flow.md) | Completed |
| 6 | [Setup docs and verification](./phase-06-setup-docs-and-verification.md) | In Progress |

## Out of scope

MP4 export, sharing links, adding/removing slides, shortening text, payments, sending to customers, template design, browser automation, `update_design` mode.

## Constraints

Canva Teams with one-time OAuth (PKCE, redirect `http://127.0.0.1:3210/oauth/redirect`); Gemini free tier (`GEMINI_MODEL`, default `gemini-4-hydrogen`) with key in gitignored `.env`; macOS localhost; Node 24 native TypeScript type stripping (no build step); lunar date computed in code at UTC+7.

## Success Criteria

- [x] `npm test` passes (lunar, slot assignment, field data, link parsing, AI response parsing)
- [x] Server starts and all routes respond; UI renders and slot swapping works (Playwright, no JS errors)
- [x] Fill flow creates 1 or 2 designs via `create_from_design` and returns links + report (verified against simulated Canva/Gemini endpoints)
- [x] Setup and labeling guide in `docs/`
- [ ] Live end-to-end run with the user's credentials and tagged templates: OAuth connect, label check, ~40-photo order, source template unchanged (needs user)
