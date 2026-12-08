---
phase: 1
title: "Phase 1: Start"
status: completed
priority: P1
dependencies: []
---

# Phase 1: Workspace scaffold, build-time secrets, Cloudflare KV namespace

## Goal
A compiling Cargo workspace (`crates/core`, `crates/app`) with build-time secret injection and a KV namespace created by wrangler.

## Files to Create / Modify
- Create: `Cargo.toml` (workspace), `crates/core/Cargo.toml`, `crates/core/build.rs`, `crates/core/src/lib.rs`, `crates/core/src/config.rs`
- Create: `crates/app/Cargo.toml`, `crates/app/src/main.rs` (empty eframe window)
- Modify: `.gitignore` (add `target/`), `.env.example` (add `CLOUDFLARE_ACCOUNT_ID`, `CLOUDFLARE_KV_NAMESPACE_ID`, `CLOUDFLARE_KV_TOKEN`)

## Tasks & Steps
1. `build.rs` reads `.env` at the repo root and emits `cargo:rustc-env=` for CANVA_CLIENT_ID, CANVA_CLIENT_SECRET, GEMINI_API_KEY, GEMINI_MODEL, GEMINI_FALLBACK_MODEL, GOOGLE_DRIVE_API_KEY, CLOUDFLARE_*; `rerun-if-changed=.env`. Real process env overrides `.env`.
2. `config.rs`: `option_env!` values with the same defaults as `src/config.ts`; data dir `~/Library/Application Support/CanvaWedding` (`orders/`, `templates/`, `canva-token.json`); port 3210 loopback redirect.
3. `wrangler kv namespace create canva-wedding-templates`; record the namespace id and account id in `.env` (not committed) and in this phase as the operational route.
4. `ak host gate -- cargo build --workspace`.

## Verification
- `cargo build --workspace` succeeds; `git status` shows no secret file staged.
- `wrangler kv namespace list` lists the namespace.
