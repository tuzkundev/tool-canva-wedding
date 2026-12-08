---
title: Rust desktop app replaces the Node web app
date: 2026-12-08
summary: "Full rewrite to Rust + egui with parallel order tabs, KV-shared templates, universal dmg"
---

# Rust desktop app replaces the Node web app

## What changed
The Node/Express web tool was rewritten as a 100% Rust macOS app: `crates/core` (all logic, 117 tests including every former TS case) and `crates/app` (egui UI). Orders run in parallel tabs with live per-step status; macOS notifications fire only at analysis done, fill done and on error. The template link is checked automatically (500 ms debounce). Approved template maps go to Cloudflare Workers KV (namespace `canva-wedding-templates`, created with wrangler) with a local cache. `scripts/build-dmg.sh` produces a universal, ad-hoc-signed `CanvaWedding.dmg`; secrets are compiled in from `.env` by `crates/core/build.rs`.

## Decisions and why
- egui instead of Tauri: the user required Rust for the UI too; the cost is slower UI iteration.
- KV through the Cloudflare REST API, no Worker: nothing to deploy; only an API token is needed.
- One Canva MCP session per order and an app-wide Gemini limiter (2 concurrent, Retry-After waits) so parallel tabs do not collide.

## Pitfalls hit
- Command Line Tools SDK 27 `.tbd` files are rejected by the linker ("unknown architecture"); `.cargo/config.toml` points SDKROOT at Xcode's 26.5 SDK.
- notify-rust on an unbundled binary opens a modal "Choose Application" dialog; the sender app is set explicitly.
- `analyze_order`/`fill_order` futures are not `Send`-provable for `tokio::spawn` (compiler limitation with stream helpers); the app runs them on the blocking pool with a cancel signal.
- Copying the old web app's Canva token into the new data dir made the Rust app refresh it, which revoked the web app's copy.
- Disk fell below 10 GB during builds; debug artifacts were cleaned twice.

## Still open
- Cloudflare KV API token (Workers KV Storage: Edit) must be created by the user; sharing stays local-only until then.
- Not exercised live: Finder drag & drop, pool-to-slot drag, Canva login flow, map approval, a 3-tab run to Canva links.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
