---
phase: 1
title: "Spike: text height after edit"
status: completed
priority: P1
effort: "0.5h"
dependencies: []
---

# Phase 1: Spike: text height after edit

Verified live on DAHcXIa_5wU (transaction cancelled, nothing saved):
- Raw text elements carry `width`, `height`, `fontSize`, `lineHeight`.
- After `replace_text`, Canva recomputes height: 2-line sample 141 → 1 line 65 → 3 lines 217 (width fixed).
- The `edit-design` result already contains the page `document` with the new heights, so the check needs no extra call. `read-design` with `transaction_id` also works.
- Sample text can be unaccented ("Dam cuoi cua \nAnh Thu & Cong Giang") and boxes mix several facts → patterns, not one field per box.
