# ADR-0020 — First-party web platform foundation

- Status: Accepted
- Date: 2026-12-24

## Context

Nagoya is a backend-only repository (ADR-0019) whose HTTP surface was
built for game-client compatibility (Bancho HTTP, lazer API v2
subset, SignalR hubs, stable web endpoints). A first-party web
platform — profiles, rankings, beatmap browsing, server status,
registration, news — needs endpoints and a frontend that are not game
client contracts. Two risks had to be avoided: duplicating business
logic in a second backend, and bending client-compatibility routes
into shapes the pinned clients no longer accept.

## Decision

1. **One backend.** The Rust workspace remains the only backend. The
   web platform consumes the same shared services
   (`nagoya-core`, `nagoya-social`, `nagoya-multiplayer`, …) through
   the lazer gateway; no business logic is duplicated.
2. **Two contract kinds, clearly separated.**
   - *Client-compatibility routes* keep their evidenced contracts
     (ppy/osu @ 88a1332, ppy/osu-web @ 110e9d0, community-verified
     stable behavior). They are not restyled for the web.
   - *Web-platform routes* added in v0.8.0 (`GET /api/v2/status`,
     `POST /api/v2/users` registration, `GET /api/v2/openapi.json`)
     are **Nagoya-defined contracts**, documented in
     `docs/protocol/lazer.md` and the served OpenAPI document, with
     consistent `{"error": ...}` responses, typed models, input
     validation and rate limiting. Endpoints that serve both audiences
     (news, reports) keep the client contract shape and document
     deviations explicitly.
3. **Static SPA frontend, same origin.** `web/` is a SvelteKit 2 +
   Svelte 5 + TypeScript app built with `adapter-static` (SSR
   disabled). The build output is plain static files served by any web
   server or reverse proxy **from the same origin as the API** — no
   Node server in production, no CORS surface, no second backend. The
   frontend talks to the backend only through the typed client in
   `web/src/lib/api.ts`; no mock data.
4. **Registration uses the RawPassword credential kind** (ADR-0005
   credential kinds are enforced, never unified): web-registered
   accounts log in via the web platform and the lazer OAuth password
   grant; osu!stable login continues to require operator-provisioned
   stable-MD5 accounts. Registration is rate-limited per client IP and
   can be disabled by the operator.
5. **Operational endpoints are plain text.** `/health` and `/ready`
   answer simple text probes (no new dependencies); the JSON status
   document for humans lives at `/api/v2/status`.

## Consequences

- The web frontend can be developed and verified independently
  (`npm run check`, `npm run build`, dev proxy via
  `NAGOYA_API_TARGET`) while sharing the backend's quality gates.
- Client-compatibility evidence levels are untouched by web work;
  actual-client verification remains a separate laboratory activity.
- Foundation limits accepted explicitly: access tokens in
  `localStorage` (httpOnly cookie sessions are future hardening), and
  client-side rendering only (no SSR/SEO surface yet).
