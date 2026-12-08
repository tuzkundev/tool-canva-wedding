---
title: "rust-desktop-app"
description: "Rewrite the Node/Express wedding-invitation autofill tool as a 100% Rust (egui) macOS app with parallel orders in tabs."
status: in-progress
priority: P1
effort: "large"
tags: [rust, egui, desktop, canva, gemini, cloudflare-kv]
created: 2026-12-08
---

# rust-desktop-app

## Overview

The tool today is a local web app (Node 24 + Express + vanilla JS, ~3.35k lines TS backend, ~1.44k lines UI). Coworkers (a few, macOS only) must install Node and run `npm start`, and only one order runs at a time behind an opaque spinner. This plan rewrites it as a single macOS app written entirely in Rust, including the UI (egui), with parallel orders in horizontal tabs, live per-step status, macOS notifications at milestones, auto link checking, and approved template maps shared through Cloudflare Workers KV (free plan). Source of the accepted scope: the `/ak-advise` session of 2026-12-08 (confirmed reframing).

## Goals

| # | Goal | Priority |
|---|------|----------|
| 1 | Coworkers install one `.dmg` and use the tool without Node or a terminal | P1 |
| 2 | Several orders run in parallel, one tab each, with live step status | P1 |
| 3 | Full feature parity with the web app, then the Node code is removed | P1 |
| 4 | Approved template maps are shared across machines through Cloudflare KV | P1 |

## Architecture

```
crates/core  (lib "wedding_core", no UI; all logic + ported tests)
  config      build-time secrets (build.rs reads .env -> rustc-env), data dir ~/Library/Application Support/CanvaWedding
  lunar/      calendar, date facts, lunar mismatch check
  canva/      design link, design structure parser, OAuth (loopback 127.0.0.1:3210), REST, MCP (session per order)
  ai/         Gemini REST client (POST v1beta/interactions) with app-wide queue + 429 backoff; prompts/normalizers
  forms/      Google Sheet CSV, Drive photos
  photos/     prep (image crate + EXIF, HEIC via sips), tone, slot + tone assignment (Hungarian)
  templates/  template map, fill-from-map, service, KV store (Cloudflare REST + local cache)
  orders/     store, edit mode, workflow emitting Progress events through a channel
crates/app   (bin "canva-wedding", eframe/egui)
  tabs, order wizard (3 steps + step list), review (fields, slots, photo pool, drag & drop),
  templates page, card OCR, notifications (notify-rust), auto link check (debounced)
```

## Constraints

- Rust only, including UI (egui/eframe). No HTML/JS/Node in the final repo.
- One shared Canva account (each Mac connects once) and one shared free Gemini key.
- Cloudflare free plan; KV accessed directly via the Cloudflare REST API (no Worker). Namespace created with wrangler.
- Repository is public: secrets are injected at build time from `.env`, never committed; the `.dmg` is not published on GitHub.
- One Canva MCP session per order; HEIC decoding stays on macOS `sips`.
- Run heavy builds/tests through `ak host gate --`.

## Non-goals

Windows, Canva app review, auto-update, Apple signing/notarization, a server or Worker, paid Gemini, per-user Canva accounts, Tauri/webview UI.

## Phases

| # | Phase | Status |
|---|-------|--------|
| 1 | [Phase 1: Start](./phase-01-start.md) | Pending |

## Success Criteria

- [x] `cargo test --workspace` passes with every behaviour covered by the 64 existing TS tests ported.
- [x] `cargo build --release` + packaging script produce `CanvaWedding.dmg`; the app opens on a Mac without Node.
- [ ] (partly verified: 2 tabs analysed in parallel, 1 fill reached a Canva link, all three notification kinds logged; a 3-tab run to Canva links is still open) Three orders run in parallel tabs, each reaches a Canva link; notifications fire at analysis done, fill done (with link) and on error.
- [x] Pasting/editing the template link triggers the check automatically (debounced).
- [ ] (waiting for the KV token) A map approved on one machine is readable from another through KV (verified by reading the KV key with wrangler).
- [x] `src/`, `public/`, `package.json`, `package-lock.json`, `test/*.ts` removed; `docs/huong-dan-su-dung.md` describes the app.

## Needs from the user

- A Cloudflare API token limited to "Account · Workers KV Storage · Edit" (wrangler's OAuth login cannot mint tokens). Until it exists the app falls back to the local cache and shows that sharing is off.

<!-- slug: rust-desktop-app -->
