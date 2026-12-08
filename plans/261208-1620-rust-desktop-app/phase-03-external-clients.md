---
phase: 3
title: "Phase 3: External-Clients"
status: completed
priority: P1
dependencies: [2]
---

# Phase 3: Network clients and image preparation

## Goal
Async clients (tokio + reqwest/rustls) for Gemini, Canva OAuth/REST/MCP, Google Drive, Google Sheet, Cloudflare KV, plus photo preparation.

## Files to Create
- `ai/gemini.rs`: POST `https://generativelanguage.googleapis.com/v1beta/interactions`, header `x-goog-api-key`, body `{model, input:[{type:"text",text}|{type:"image",data(b64),mime_type}], response_format:{type:"text",mime_type:"application/json",schema}}`; output = concatenated `steps[type=model_output].content[type=text].text`. Same retry/fallback/timeout/error messages as `gemini-client.ts`. App-wide semaphore (2 concurrent) and 429 wait-and-retry honouring `Retry-After` (max 3 waits), reporting "đang chờ lượt Gemini" through a callback.
- `canva/oauth.rs`: PKCE + state, authorize URL, loopback listener on 127.0.0.1:3210 for `/oauth/redirect`, token refresh, token file in data dir.
- `canva/api.rs`: dataset, asset upload, page export, autofill (as `canva-api.ts`).
- `canva/mcp.rs`: `McpSession` struct (one per order) with `call_tool`, `call_tool_list`, re-init on 404, `parse_concatenated_json` (+ its test).
- `forms/drive.rs`, `forms/sheet.rs` fetch parts.
- `photos/prep.rs`: `image` crate + `kamadak-exif` orientation; HEIC via `sips`; thumb 768, upload 3000, card OCR 2400.
- `templates/kv_store.rs`: get/put/list via `/accounts/{acc}/storage/kv/namespaces/{ns}/values/{key}` and `/keys`; local cache in data dir; when token is missing, local only with a visible status.
- `templates/store.rs`: load/save/list maps (KV first, cache fallback).

## Verification
- Unit tests for request building and response parsing (no network).
- `cargo run -p wedding_core --example smoke -- gemini` returns parsed JSON from the real API.
- KV round trip verified with `wrangler kv key get --namespace-id ... <key> --remote` once a token exists.

## Implementation status (2026-12-08)
- Done: `ai/gemini.rs`, `canva/{oauth,mcp,api}.rs`, `forms/drive.rs`, `photos/prep.rs`, `templates/kv_store.rs`, `examples/smoke.rs`, tests `crates/core/tests/external_*.rs` (26 tests, all passing).
- Live smokes passed: gemini (parsed JSON), canva (41 MCP tools listed), kv (disabled until a token exists).
- Not in this run's ownership: the fetch part of `forms/sheet.rs` and `templates/store.rs` (KV-first load/save with local cache).
