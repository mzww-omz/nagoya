# Nagoya web frontend — production integration verification

- **Date:** 2026-12-25
- **Branch:** `feat/web-rebuild` (baseline; the v0.10.0 Media & Community
  follow-up report is `docs/verification/v0.10.0-media-community.md`)
- **Scope:** approved design system → production SvelteKit 2 / Svelte 5 /
  TypeScript frontend + live Nagoya backend + PostgreSQL.
- **Design source of truth:** `web/prototype/` (approved seven-component
  gallery, unchanged) and `DESIGN.md`.

## Environment

- Local Nagoya server built from this workspace (`target/debug/nagoya`,
  package version 0.4.2) with `NAGOYA_DATABASE_URL` pointing at a real
  PostgreSQL 16.15 database, `NAGOYA_BEATMAP_PROVIDER=local` (local
  directory provider with operator/lab test content), `NAGOYA_COOKIE_SECURE=false`
  for local HTTP.
- Vite dev server at `http://127.0.0.1:5173` proxying `/api`, `/oauth`,
  `/health`, `/ready` to `http://127.0.0.1:8080`.
- Lab database seeded with test accounts, real API-created scores/news/rooms
  (through the real services) solely for verification; no lab fixture data,
  test credentials or synthetic content is committed to the repository.
- Browser: Playwright 1.66 Chromium headless.

## Automated checks

| Check | Result |
|---|---|
| `cd web && npm run check` (svelte-kit sync + svelte-check) | **PASS** — 0 errors, 0 warnings |
| `cd web && npm run build` (`adapter-static` production build) | **PASS** — static SPA written to `web/build/` |
| `cd web && npm run test:e2e` (Playwright desktop + mobile) | **PASS** — 20/20 tests passed (1.0m) |
| `impeccable detect --json web/src` | **PASS** — 0 findings |
| `impeccable detect --json web/prototype` | **PASS** — 0 findings |
| `cargo fmt --all -- --check` | **PASS** |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | **PASS** |
| `cargo test -p nagoya-beatmaps -p nagoya-lazer-gateway --all-features` | **PASS** — all unit/integration tests (including `beatmap_discovery` 7/7 with sort assertions) |

### E2E coverage (20/20 passed)

Desktop functional (13):
1. Home community sections from live API data
2. News listing, year filter, article markdown rendering
3. Beatmap browser search, status filter, ruleset filter, backend sorting and pagination wiring
4. Beatmap details metadata, difficulty selection, stats, download link, auth-gated leaderboard
5. Rankings ruleset/type switching, country filter, row selection, pagination state
6. Player profile identity, statistics, score listings, grade mix, honest rank-history state
7. Multiplayer discovery and room details (playlist, results, history honesty)
8. Server status page + probes
9. Login rejection + HttpOnly cookie login, CSRF-protected flows, avatar menu logout, authenticated leaderboard
10. Settings account/country/password/session controls (client validation, logout-all confirmation)
11. Registration creates a raw-password web account and signs in
12. Moderation privilege gate, overview, report queue, audit log, user actions
13. Unknown route renders designed 404 page

Desktop visual-system assertions (5):
14. Frozen tokens (10/8px radii, 220ms motion, cubic-bezier, 1160px frame), Quicksand + Nunito loaded, page-header radius, owner logo path
15. Five section themes retint surfaces/headers/accents while fixed gameplay tokens stay identical
16. Component geometry matches approved gallery (108px / 10px beatmap cards, 2-column grid, title ellipsis; fixed-layout ranking rows, `0px 3px` spacing, visible overflow, no nested scroll, `6px 10px` cells; ≥58px / 10px score rows with fixed `56px … 132px 184px` grid, 44×44 grade medals, 184px stats area, 38×24 mod tokens)
17. Desktop navigation pins 68→50px with logo 60→40px and solid theme bar, restores on top
18. No horizontal overflow at 1440, 1280, 1024 and 768px across major routes

Mobile (2):
19. Mobile navigation opens, switches theme, closes; header 60→48px with logo 48→38px pinned; no overflow
20. All major pages fit at 390px without horizontal overflow

### Backend change verification

The only backend change is honest beatmapset search sorting:

- `nagoya-beatmaps`: `BeatmapSearchSort` enum + deterministic
  `sort_beatmap_sets` applied by local/mock providers before pagination;
  unit tests cover all supported keys and tie-breaking (33 tests pass in
  `nagoya-beatmaps`).
- `nagoya-lazer-gateway`: maps `sort` request values to the honest subset,
  fails closed with an empty result for unsupported orderings; OpenAPI +
  `docs/protocol/lazer.md` updated; integration test asserts supported and
  fail-closed sorting over real HTTP.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` and
  affected crate tests pass.

## Visual comparison against the approved gallery

- `web/prototype/screenshots/` remains the approved reference set.
- Production pages were captured at 1440×900 and 390×844 into
  `web/screenshots/desktop/` and `web/screenshots/mobile/` (29 screenshots):
  - Desktop: home, news, news article, beatmaps, beatmap details (public
    sign-in state + signed-in leaderboard), rankings, country rankings,
    player profile, multiplayer discovery, multiplayer room, status, login,
    register, settings/sessions, moderation, error 404.
  - Mobile: home, news, news article, beatmaps, beatmap details, rankings,
    player profile, multiplayer discovery, multiplayer room, status, login,
    settings.
- Automated geometry/token assertions above confirm the production
  components preserve the approved shapes and interaction states. Visual
  inspection of the captures found no blocking typography, color, spacing,
  layout, component or responsive regressions; long titles/usernames use
  ellipsis + tooltips, missing artwork uses the approved fallback panels,
  and all themes keep hue-derived surface/text families with fixed gameplay
  colors.
- **Automated checks and screenshots do not replace owner visual
  acceptance.**

## Remaining API limitations / honest states

1. `avatar_url` is emitted as an external placeholder host
   (`https://a.ppy.sh/{id}`); production `Avatar.svelte` only loads
   same-origin URLs and otherwise renders deterministic initials avatars.
2. Profile cover URLs are `null`; gradient cover fallback is rendered.
3. Beatmapset cover art is omitted by the current API; approved music-icon
   fallback panels are used on cards/details.
4. News posts carry no artwork fields; typographic date cards are used, no
   synthetic images.
5. Profile API has no country-rank field; profile links to
   `/rankings?country=XX` where country rank is shown via the rankings API.
6. Grade distribution is not stored server-side; the profile chart is
   explicitly labelled as computed from up to 100 best performances.
7. Rank history is not stored/emitted; an honest unavailable panel is shown.
8. Beatmap leaderboards require an authenticated session (cookie accepted)
   and current `x-api-version`; anonymous visitors get a sign-in state.
9. Playlist rooms retain no match history (ephemeral; events 422); the UI
   states this and shows aggregate room results. Realtime room events use
   the existing events endpoint.
10. Room details expose host + participant counts, not a full live roster;
    the UI shows host, counts and players with result entries.
11. No web notification bundle/UI; the navigation bell links to news.
12. Unsupported beatmap sorts (`rating`, `plays`, `favourites`,
    `nominations`) fail closed with an empty list because no honest stored
    ordering exists.
13. Static SPA has no SSR (existing ADR-0020 foundation choice).

## Remaining visual issues

No blocking visual regressions were found. Intentional, documented fallback
presentation remains where the API has no imagery: initials avatars,
gradient profile covers, music-icon beatmap artwork and typographic news
cards. Owner review of the captured screenshots is requested before any
further visual changes.
