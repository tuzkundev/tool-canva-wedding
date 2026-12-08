---
phase: 2
title: "Phase 2: Core-Logic-Port"
status: completed
priority: P1
dependencies: [1]
---

# Phase 2: Port pure logic with tests

## Goal
Every pure (no network) module of `src/` exists in `crates/core` with the behaviour of its TS original and the 64 TS tests ported to Rust.

## Files to Create
- `crates/core/src/lunar/{mod,calendar,date_facts,date_check}.rs` from `src/lunar/*`
- `crates/core/src/canva/{mod,design_link,design_structure}.rs` (parsers only)
- `crates/core/src/fields.rs` from `src/fields/field-data.ts`
- `crates/core/src/forms/sheet.rs` (find link, CSV parse, sheet-to-text, photo links)
- `crates/core/src/photos/{tone,slot_assignment,tone_assignment}.rs` (tone from RGB pixels, Hungarian)
- `crates/core/src/templates/{map,fill_from_map}.rs` + pure parts of `template-service.ts` (checkBox, unaccentedLiteral, DEMO_VALUES, resolveMapStatus, mapView)
- `crates/core/src/ai/*.rs`: prompt builders, JSON schemas (serde_json::Value) and `normalize_*` functions of every `src/ai/*.ts`
- `crates/core/src/orders/written_text_check.rs` (`checkWrittenTexts`, `describeUneditable`)
- `crates/core/tests/*.rs` mirroring `test/*.test.ts`

## Tasks & Steps
1. Port module by module, keeping names (snake_case) and Vietnamese strings byte-identical.
2. Port each `test/*.test.ts` file to an integration test with the same cases and expected values.

## Verification
- `ak host gate -- cargo test -p wedding_core`: test count >= 64, all pass.
