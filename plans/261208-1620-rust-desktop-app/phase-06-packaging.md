---
phase: 6
title: "Phase 6: Packaging"
status: in-progress
priority: P2
dependencies: [5]
---

# Phase 6: macOS packaging

## Goal
`scripts/build-dmg.sh` produces `dist/CanvaWedding.dmg` with a universal (arm64 + x86_64) `CanvaWedding.app`.

## Tasks & Steps
1. Bundle metadata in `crates/app/Cargo.toml` (`[package.metadata.bundle]`, identifier `vn.canvawedding.app`, icon).
2. Script: build both targets (if the x86_64 target is missing, build arm64 only and say so), `lipo`, `cargo bundle` or manual `.app` layout, ad-hoc `codesign -s -`, `hdiutil create`.
3. `dist/` git-ignored.

## Verification
- `open dist/CanvaWedding.dmg`, copy app, launch; `file` shows the expected architectures.
