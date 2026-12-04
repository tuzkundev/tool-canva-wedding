---
phase: 1
title: "Verify sample filters (spike)"
status: completed
priority: P1
effort: "1h"
dependencies: []
---

# Phase 1: Verify sample filters (spike)

## Goal
Find out whether sample photos carry Canva-level filters (so the asset thumbnail differs from what is rendered) and whether filters survive `update_fill`.

## Tasks & Steps
1. Export pages with photo slots (REST `POST /exports`, png, width 400); crop each slot by its frame box; compare tone with the asset thumbnail.
2. On a blank copy, `update_fill` a colour photo into a visually B&W frame, export, check whether it renders B&W. Cancel/do not keep.

## Verification
- Recorded finding decides the tone source used in phase 3 (rendered crop vs asset thumbnail).
