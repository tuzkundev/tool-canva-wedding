---
phase: 7
title: "Phase 7: Remove-Node-And-Docs"
status: completed
priority: P2
dependencies: [6]
---

# Phase 7: Remove the Node app and update docs

## Goal
The repo contains only the Rust app; docs describe installing and using it.

## Tasks & Steps
1. Only after phases 4–5 verification passed on a real order: delete `src/`, `public/`, `test/`, `package.json`, `package-lock.json`.
2. Rewrite `docs/huong-dan-su-dung.md`: build `.dmg` (for the maintainer), install and first launch on macOS 15 (Open Anyway), connect Canva, tabs, notifications, Quản lý mẫu shared via KV, KV token setup, limits.
3. Commit in focused conventional commits.

## Verification
- `git ls-files | grep -E '\.(ts|js|html)$'` returns nothing outside `.pi/`.
- `cargo test --workspace` passes.
