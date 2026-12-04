---
title: "template-text-maps"
description: "Approve-once text maps per no-label template (placeholder patterns filled by code) plus a post-fill check for leftover sample text and text overflow."
status: completed
priority: P1
effort: "1.5d"
tags: [text, templates, canva-mcp]
created: 2026-12-02
---

# template-text-maps

## Overview

About 20 no-label templates are reused for many orders. Today every order asks the AI to guess which text box is what. This plan adds a **text map per template**: the AI proposes, for each text box, an action (keep / fill / ai / manual) and, for "fill", a pattern with placeholders such as `Đám cưới của \n{bride_name|last2} & {groom_name|last2}`; the user corrects and approves it once on a "Quản lý mẫu" page. Orders on an approved, unchanged template only extract the customer's facts; code renders every pattern, so the same order always yields the same text. After filling, the tool reports boxes that still hold sample text, boxes that could not be written, and boxes whose text grew taller than the sample (overflow).

Decision record: ak-advise session 2026-12-01 (AI proposes + user approves once; post-fill check included; no auto font shrinking; labelled/autofill templates unchanged).

## Phases

| Phase | Name | Status |
|-------|------|--------|
| 1 | [Spike: text height after edit](./phase-01-spike-text-height.md) | Completed |
| 2 | [Map model, patterns, store](./phase-02-map-model-patterns-store.md) | Completed |
| 3 | [AI proposal and template API](./phase-03-ai-proposal-and-api.md) | Completed |
| 4 | [Quản lý mẫu page](./phase-04-template-manager-page.md) | Completed |
| 5 | [Orders use approved maps](./phase-05-orders-use-maps.md) | Completed |
| 6 | [Post-fill check](./phase-06-post-fill-check.md) | Completed |
| 7 | [Live verify and docs](./phase-07-live-verify-and-docs.md) | Completed |

## Out of scope

Training/fine-tuning, automatic font shrinking, photo/tone changes, maps for labelled (autofill) templates.

## Success Criteria

- [x] A template can be proposed, edited and approved on the Quản lý mẫu page; the map is saved under `.data/templates/`
- [x] Same order run 3 times on an approved template gives identical text in every "fill" box
- [x] A long-name order reports the overflowing box on the result screen
- [x] Unapproved templates work as before with a "Mẫu chưa duyệt" note; a changed template is flagged "cần duyệt lại"
- [x] `npm test` passes
