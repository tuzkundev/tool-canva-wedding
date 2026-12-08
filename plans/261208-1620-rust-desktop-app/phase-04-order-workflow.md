---
phase: 4
title: "Phase 4: Order-Workflow"
status: in-progress
priority: P1
dependencies: [3]
---

# Phase 4: Order workflow with progress events

## Goal
`check_template`, `analyze_order`, `fill_order`, template service (`propose_map`, `get_map`, `save_map`) and `read_invitation_card` ported from `order-workflow.ts`, `edit-mode.ts`, `order-store.ts`, `template-service.ts`, emitting `Progress { step, state, detail }` events.

## Files to Create
- `orders/{store,edit_mode,workflow,progress}.rs`, `templates/service.rs`

## Tasks & Steps
1. Define steps: Đọc template, Tải nội dung form, Tải ảnh Drive, Chuẩn bị ảnh (n/N), Đọc nội dung, Phân loại ảnh, Nhận diện ảnh mẫu, Đo tone, Xếp ảnh; fill: Tải ảnh lên Canva (n/N), Tạo thiệp (bản k/K), Kiểm tra chữ.
2. Each workflow fn takes an `mpsc::UnboundedSender<Progress>` and its own `McpSession`.
3. Keep the order JSON format and 7-day cleanup in the data dir.
4. Example `examples/run_order.rs` runs one real order end to end (analysis only, plus fill on a copy when `--fill`).

## Implementation Status (2026-12-09)
- [x] Steps and `StepTracker` (`orders/progress.rs`); Gemini waits surface through `ai::gemini::observe_waits`.
- [x] Workflow fns take their own `McpSession` and a `ProgressTx`.
- [x] Order JSON format (all 28 existing TS orders parse) and 7-day cleanup.
- [x] Template store: KV first with a local cache, `sharing_status()`, legacy import and a one-time KV seed.
- [x] `examples/run_order.rs`: analysis and `--fill` verified live on DAHdIfLB8zE. DAHcv7K-fdc returns 404 for the connected Canva account.

## Verification
- `cargo test -p wedding_core` still green.
- `cargo run --example run_order -- <design link> <content file>` prints progress lines and a review summary equal in fields to the web app for the same input.
