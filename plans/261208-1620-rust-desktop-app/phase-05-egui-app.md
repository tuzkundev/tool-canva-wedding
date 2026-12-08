---
phase: 5
title: "Phase 5: Egui-App"
status: in-progress
priority: P1
dependencies: [4]
---

# Phase 5: egui desktop app

## Goal
`crates/app` gives every web-app screen in egui with horizontal order tabs, live step lists, notifications and auto link check.

## Files to Create
- `crates/app/src/{main,app,theme,notify}.rs`, `ui/{tabs,order_input,step_list,review,photo_pool,result,templates_page,card_ocr,status_bar}.rs`

## Tasks & Steps
1. Tokio runtime in a background thread; each order is an `OrderTab` with its own channel; UI drains channels each frame and calls `ctx.request_repaint`.
2. Tab title: couple names (or "Đơn mới N") + current step / ✓ state / ● when attention needed; "+ Đơn mới"; close tab with confirmation while running.
3. Step 1: template link (debounced 500 ms auto check on change), content box, card OCR panel (files picker + drag & drop, checkbox list, add to content), photos (picker + drag & drop, thumbnails), 1/2 copies.
4. Step list with ✓/⟳/· , duration, and Gemini waiting note.
5. Step 2 review: copy tabs, field editors (flagged), slots by slide with tone flags, pool with filter, click-to-place and drag & drop between pool and slots, side notes.
6. Step 3 result: links (copy/open), notes, unused photos.
7. Templates page (Quản lý mẫu) with propose/edit/check/approve and KV sharing status.
8. Top bar: Canva connected/connect, Gemini ready, KV sharing on/off.
9. Notifications via `notify-rust`: analysis done, fill done (with link), error. Vietnamese font with full diacritics bundled (e.g. Be Vietnam Pro / Noto Sans).

## Verification
- `ak host gate -- cargo build -p canva-wedding --release`.
- Manual run: three tabs in parallel each reach a Canva link; screenshots in `plans/reports/`.
