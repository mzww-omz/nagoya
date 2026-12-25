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
| `/users/[id]` | rankings (140) | Profile cover/avatar (uploaded media with fallbacks), identity, global + country rank, ruleset selection, all-score grade distribution, maximum combo, best/recent/firsts/pinned scores, rank-history chart from collected snapshots with honest empty state |
| `/multiplayer`, `/multiplayer/[id]` | community (328) | Room discovery filters, room info, host + full participant roster, playlist with beatmap metadata + cover thumbnails, room results, durable match history (`/matches`) + realtime events and honest empty states |
| `/friends` | help (38) | Signed-in player search, add/remove friends, block/unblock, mute/unmute, relationship lists with avatars/online presence and privacy explanation |
| `/notifications` | help (38) | Signed-in notification bundle: unread count, read/unread states, mark one/all read, links to related resources; bell popover in compact nav opens real notifications |
| `/login`, `/register` | help (38) | Cookie-session login (`?next=` return path), self-service registration + automatic login |
| `/settings` | help (38) | Account summary, avatar/profile cover upload with live crop preview + progress + remove, country selection, password change, active sessions + revoke + logout-all (section anchor `#sessions`) |
| `/mod` | help (38) | Moderator-gated overview, report queue with inline resolve/dismiss/restrict/silence forms (with reporter/target avatars), audit log, user action form (admin-gated role changes) |
| `/mod/news` | help (38) | Moderator-gated news management: all/published/draft lists, create/edit drafts, publish/unpublish, delete, Markdown preview (escaped), artwork upload/replace/remove |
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
  - v0.10.0 media/community additions: `ImageUploadField` (client crop
    preview/zoom/pan + XHR progress), `NotificationBell`,
    `NotificationRow`, `RankHistoryChart` — all built from the same tokens
    and surfaces; the approved gallery in `prototype/` is unchanged.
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
| Registration, cookie login/logout/logout-all, sessions, country, password | Live |
| Media delivery (`/api/v2/media/{id}/{variant}`) | Live (when `NAGOYA_MEDIA_DIR` is configured) with immutable cache, ETag/304 |
| Avatar + profile cover upload/replace/remove | Live in `/settings`; preview via client crop canvas, real XHR progress, error states, fallback restoration |
| News listing, year filter, cursor pagination, Markdown body, artwork | Live; safe escaping renderer; cards/articles show uploaded artwork or typographic fallback |
| News management (`/mod/news`) | Live for moderators: drafts, publish/unpublish, delete, artwork upload/remove |
| Profiles, ruleset statistics, best/recent/firsts/pinned scores | Live |
| Accurate grade distribution / maximum combo / country rank | Live (all stored scores in the bucket; no best-100 sampling; unsupported play time is omitted) |
| Rank history chart | Live from periodically collected snapshots; honest empty state before/without data, no backfilled history |
| Global + country-filtered rankings (`?country=XX`) | Live |
| Beatmap search (q, ruleset `m`, status `s`, cursor, supported sorts), details, download | Live when a beatmap content provider is configured |
| Beatmap artwork | Live when covers were imported from authorized local beatmaps or uploaded by a moderator; approved music-icon fallback otherwise |
| Beatmap leaderboards | Live with authenticated HttpOnly session and `x-api-version`; anonymous gets an explicit sign-in state |
| Notifications | Live for signed-in users (bell popover + `/notifications`, mark one/all read); refresh on open/focus/poll — no new browser WebSocket client |
| Friends / blocks / mutes | Live on `/friends` (search, add/remove, block/unblock, mute/unmute); per-user profile privacy and notification preferences are not configurable yet |
| Multiplayer room details, participant roster, playlist, covers, results | Live; private-room visibility rules enforced server-side |
| Match history | Live durable match list via `/api/v2/rooms/{id}/matches`; realtime events for realtime rooms; honest empty state when none recorded |
| Moderation dashboard | Live; reports/audit show player avatars where profiles resolve |
| Unsupported beatmap sorts (`rating`, `plays`, `favourites`, `nominations`) | Fail closed with an honest empty list (no fabricated ordering) |
| Static SPA SSR | Not used (approved ADR-0020 same-origin static SPA) |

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
