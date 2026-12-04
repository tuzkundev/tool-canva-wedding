---
phase: 1
title: "Project setup and Canva client"
status: done
priority: P1
effort: "4h"
dependencies: []
---

# Phase 1: Project setup and Canva client

## Goal
Bootstrap the Node project and implement Canva OAuth (PKCE + refresh) and the REST calls the tool needs.

## Files to Create / Modify
- Create: `package.json`, `.gitignore`, `.env.example`
- Create: `src/config.ts` (loads `.env` with `process.loadEnvFile`, constants, data dir)
- Create: `src/canva/canva-oauth.ts` (authorize URL with PKCE + state, code exchange, refresh, token file `.data/canva-token.json` mode 600)
- Create: `src/canva/canva-api.ts` (authorized fetch with refresh-on-expiry and 429 backoff; `getDesignDataset`, `uploadAsset` + poll, `createDesignAutofill` + poll)
- Create: `src/canva/design-link.ts` (extract design ID from Canva links)
- Create: `test/design-link.test.ts`

## Tasks & Steps
1. `package.json`: `type: module`, scripts `start` = `node src/server.ts`, `test` = `node --test test/`; deps `express`, `multer`, `sharp`, `@google/genai`.
2. OAuth: scopes `design:content:read design:content:write design:meta:read asset:read asset:write`; token endpoint `POST https://api.canva.com/rest/v1/oauth/token` with Basic auth; store `expires_at`; refresh 60 s before expiry.
3. API base `https://api.canva.com/rest/v1`: `GET /designs/{id}/dataset`, `POST /asset-uploads` (octet-stream, `Asset-Upload-Metadata: {"name_base64"}`, name ≤50 chars), `GET /asset-uploads/{job}`, `POST /autofills` (`type: create_from_design`, `design_id`, `title`, `data`), `GET /autofills/{job}`. Poll every 1.5 s, timeout 120 s.
4. Design link parser accepts `canva.com/design/<ID>/...` forms and raw IDs.

## Verification
- `node --test test/design-link.test.ts`
- Live: OAuth connect + dataset read (phase 6, needs user credentials)

## Risks
- Asset upload is limited to 30 requests/min per user; uploads run with concurrency 2 and back off on 429.
