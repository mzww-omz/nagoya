# Nagoya web platform (`web/`)

The first-party web frontend for the Nagoya game server. A static
single-page application built with **SvelteKit 2 + Svelte 5 runes +
TypeScript** (`adapter-static`). It talks to the Rust backend exclusively
through the typed client in `src/lib/api.ts` — no second backend, no
duplicated business logic and no mock data in production pages.

The approved component gallery remains in [`prototype/`](prototype/) as the
visual source of truth and is not modified by production code.

## Pages

| Route | Theme | Data (live API) |
|---|---|---|
| `/` | home (262) | News feed, community presence, top players, recently ranked beatmaps, active multiplayer rooms |
| `/news`, `/news/[id]` | community (328) | News listing (year filter, cursor load-more), safe markdown article |
| `/beatmaps` | beatmaps (202) | Provider-backed search, status/ruleset filters, honest sorting, beatmap cards, pagination |
| `/beatmaps/[id]` | beatmaps (202) | Set details, difficulty selection, gameplay statistics, leaderboard (authenticated API), `.osz` download |
| `/rankings` | rankings (140) | Global and country-filtered rankings, ruleset + performance/score selection, selectable rows, pagination |
| `/users/[id]` | rankings (140) | Profile cover/avatar fallback, identity, global rank, country rankings link, ruleset selection, statistics, grade mix from best scores, best/recent/firsts/pinned scores, rank-history honest state |
| `/multiplayer`, `/multiplayer/[id]` | community (328) | Room discovery filters, room info, host/participant counts, playlist with beatmap metadata, room results, realtime match events or honest unavailable state |
| `/login`, `/register` | help (38) | Cookie-session login (`?next=` return path), self-service registration + automatic login |
| `/settings` | help (38) | Account summary, country selection, password change, active sessions + revoke + logout-all (section anchor `#sessions`) |
| `/mod` | help (38) | Moderator-gated overview, report queue with inline resolve/dismiss/restrict/silence forms, audit log, user action form (admin-gated role changes) |
| `/status` | help (38) | Status document, `/health` + `/ready` probes, OpenAPI/status links |
| any unknown route | help (38) | SvelteKit error page in the same visual system |

### Run locally

Requires the backend on `127.0.0.1:8080` and PostgreSQL for persistent data
(see repository `docs/development.md`):

```sh
# backend example (from repository root)
NAGOYA_DATABASE_URL=postgres://postgres@127.0.0.1:55432/nagoya \
NAGOYA_BEATMAP_PROVIDER=local \
NAGOYA_BEATMAPS_DIR=/path/to/local/beatmaps \
NAGOYA_COOKIE_SECURE=false \
cargo run -p nagoya-server -- run

# frontend
cd web
npm install
npm run dev        # Vite on 127.0.0.1:5173; proxies /api, /oauth, /health, /ready
```

`NAGOYA_API_TARGET` overrides the dev proxy target. In production build the
static files in `build/` are served from the **same origin** as the API.

### Build and verify

```sh
npm run check      # svelte-kit sync + svelte-check (0 errors / 0 warnings)
npm run build      # static production build → build/
npm run test:e2e   # Playwright desktop + mobile E2E and visual-system assertions
npm run capture:screens   # Playwright captures → screenshots/{desktop,mobile}
```

E2E tests expect the backend API at `NAGOYA_E2E_API_BASE` (default
`http://127.0.0.1:8080`) and the web app at `NAGOYA_E2E_WEB_BASE` (default
`http://127.0.0.1:5173`; the Playwright config reuses an existing dev server
or starts one). Optional authenticated tests read credentials from
environment variables — never from committed files:

```sh
NAGOYA_E2E_USER=... NAGOYA_E2E_PASSWORD=... \
NAGOYA_E2E_MOD_USER=... NAGOYA_E2E_MOD_PASSWORD=... \
npm run test:e2e
```

Without those variables, unauthenticated flows, registration, public pages
and mobile tests still run; signed-in-only assertions are skipped honestly.

## Design system implementation

- **Tokens:** `src/lib/styles/tokens.css` centralizes color/theme, typography
  (Quicksand display + Nunito body/meta), spacing, radius, elevation, motion,
  layering and layout tokens. `DESIGN.md` documents the accepted language.
- **Themes:** `src/lib/navigation.ts` maps routes to section themes (home 262,
  beatmaps 202, rankings 140, community 328, help 38); `+layout.svelte` sets
  `data-theme` on `<html>`. Components never pick their own theme.
- **Approved shell:** `GlobalNav` wraps the crisp four-panel cover collage and
  a fixed `CompactNav`; the navigation pins after 28px of scroll to a solid
  theme bar (68→50px desktop with logo 60→40px, 60→48px mobile with logo
  48→38px), preserving scroll-padding and no layout shift.
- **Production component library (`src/lib/components/`):**
  - `GlobalNav`, `CompactNav`
  - `PageHeader`, `SectionTabs`, `RulesetTabs`, `Pagination`
  - `BeatmapCard`, `RankingRow`, `ScoreRow`
  - `GradeIndicator`, `ModIndicator`, `DifficultyIndicator`,
    `RulesetIndicator`, `PlayerIdentity`, `Avatar`, `CountryFlag`
  - supporting: `Icon`, `StatePanel`, `NewsCard`, `RoomCard`
- **Icons:** every glyph comes from Font Awesome Free 6.7.2 Solid path data in
  `src/lib/icons.ts` (CC BY 4.0); there are no hand-drawn or custom icon paths.
- **States:** loading, empty, error, unavailable, auth-required and access-
  denied states use the shared `StatePanel` component; long titles and
  usernames truncate with tooltips; tabs, ranking rows, menus, pagination and
  forms are keyboard operable with visible focus.

## Authentication and security

- Web login (`POST /api/v2/auth/login`) sets the HttpOnly `nagoya_session`
  cookie; session tokens never touch JavaScript-readable storage.
- State-changing requests echo the JS-readable `nagoya_csrf` cookie in the
  `X-CSRF-Token` header (double-submit); `api.ts` applies this centrally.
- All requests use `credentials: 'include'`; production is same-origin with no
  CORS surface. No tokens are written to `localStorage`.
- Moderator/admin UI is convenience only; the Rust API enforces every
  permission independently.

## API integration status and honest limitations

All production pages fetch live API data; no prototype fixtures are imported.
Where the current API cannot provide a feature, the UI shows an honest empty,
unavailable or auth-required state rather than fabricating data:

| Capability | Status |
|---|---|
| Server status, `/health`, `/ready` | Live |
| News listing, year filter, cursor pagination, markdown body | Live (no image/art fields; typographic cards, no fake artwork) |
| Registration, cookie login/logout/logout-all, sessions, country, password | Live |
| Profiles, ruleset statistics, best/recent/firsts/pinned scores | Live |
| Global + country-filtered rankings (`?country=XX`, `country_rank`) | Live |
| Beatmap search (q, ruleset `m`, status `s`, cursor), details, download | Live when a content provider is configured; otherwise explicit unavailable state |
| Beatmap search sorting | Backend change: `title`, `artist`, `creator`, `difficulty`, `ranked`, `updated` are honored; unsupported orderings fail closed with an empty result. Previously `sort` was only echoed. |
| Beatmap leaderboards | Live with authenticated HttpOnly session (API requires auth; anonymous gets an explicit sign-in state) and `x-api-version` header |
| Multiplayer room discovery, details, playlist, leaderboard results | Live |
| Realtime match history / events | Live for realtime rooms; playlist rooms are ephemeral and answer 422 → honest unavailable state |
| Profile cover imagery | API emits `cover.url = null` → gradient fallback |
| Player avatars | API `avatar_url` is an external placeholder host (`a.ppy.sh`); the UI refuses cross-origin placeholders and renders deterministic initials avatars. Same-origin URLs would be used automatically when the API adds them. |
| Beatmap cover artwork | Omitted by the current API (documented provider gap) → approved music-icon fallback panel |
| Profile country rank | Not returned by profile API; profile links to `/rankings?country=XX` where country rank is shown. |
| Grade distribution | API does not store grade totals; profile chart is explicitly computed from up to 100 best performances. |
| Rank history | Not stored/emitted by the API → honest unavailable panel |
| Room participant roster | Room JSON exposes only the host and counts; UI shows host + participant counts and participants with result rows. |
| Notifications UI | Not implemented for web cookie sessions; nav bell links to news. |

### Backend change in this milestone

Only one narrowly scoped change was made: honest beatmapset search sorting
(`crates/nagoya-beatmaps`, `crates/nagoya-lazer-gateway/src/beatmaps.rs`,
OpenAPI and `docs/protocol/lazer.md`, with unit/integration tests). No other
backend endpoints or contracts were modified.

## Assets

Production assets live in `static/assets/` and are credited in
[`static/assets/CREDITS.md`](static/assets/CREDITS.md): owner-supplied
`nagoya-logo.svg`, self-hosted Quicksand + Nunito WOFF2 (SIL OFL 1.1), Font
Awesome Free 6.7.2 Solid icons (CC BY 4.0), MIT `lipis/flag-icons` flags and
four authorized CC0 Art Institute of Chicago hero artworks. Prototype-only
covers, DiceBear avatars and fictional fixtures remain under `prototype/` and
are not shipped in production pages.

## Screenshots and visual regression

Reference captures for every major page at 1440×900 and 390×844 live in
[`screenshots/`](screenshots/) (`desktop/*.png`, `mobile/*.png`). The
approved component-gallery references live in
[`prototype/screenshots/`](prototype/screenshots/). Automated visual-system
assertions (`e2e/visual.spec.ts`) check frozen tokens, typography loading,
theme retinting, fixed gameplay colours, component geometry (108px beatmap
cards, fixed-layout ranking rows, fixed-column score rows, 44px grade medals,
pinned header sizes) and no-overflow widths. Automated checks do not replace
owner visual acceptance.

## Production serving

`npm run build` emits static files to `web/build/` with `index.html` SPA
fallback. Serve them from the same origin as the API, for example:

```nginx
location /api/  { proxy_pass http://127.0.0.1:8080; }
location /oauth/ { proxy_pass http://127.0.0.1:8080; }
location /health { proxy_pass http://127.0.0.1:8080; }
location /ready  { proxy_pass http://127.0.0.1:8080; }
location /      { root /srv/nagoya/web/build; try_files $uri /index.html; }
```

Configuration (build-time env):

| Variable | Default | Meaning |
|---|---|---|
| `NAGOYA_API_TARGET` | `http://127.0.0.1:8080` | dev-server proxy target |
| `VITE_NAGOYA_API_BASE` | same origin | API base URL override |
| `NAGOYA_E2E_API_BASE` | `http://127.0.0.1:8080` | E2E/screenshot API target |
| `NAGOYA_E2E_WEB_BASE` | `http://127.0.0.1:5173` | E2E/screenshot web URL |

Design references: [`DESIGN.md`](../DESIGN.md),
[`docs/research/web-design-direction.md`](../docs/research/web-design-direction.md),
[`prototype/README.md`](prototype/README.md).
