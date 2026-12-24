# Nagoya web platform (`web/`)

The first-party web frontend for the Nagoya game server. A static
single-page app built with **SvelteKit 2 + Svelte 5 runes + TypeScript**
(`adapter-static`). It talks to the Rust backend exclusively through
the typed client in `src/lib/api.ts` — no second backend, no duplicated
business logic, no mock data.

## Pages

| Route | Data and purpose |
|---|---|
| `/` | Community hub: players online, latest news, featured beatmaps, top players, active rooms, recent community plays |
| `/rankings` | Global/country-filtered rankings per ruleset and ranking type, pagination |
| `/users/[id]` | Player profile: identity, statistics hierarchy, ruleset switcher, score listings |
| `/beatmaps` | Beatmapset search with ruleset and status filters, difficulty chips, pagination |
| `/beatmaps/[id]` | Set details, difficulty selector, per-difficulty stats, leaderboard + personal best |
| `/multiplayer` | Public playlist/realtime room browser with status filters |
| `/multiplayer/[id]` | Room details, resolved playlist, room leaderboard |
| `/news` | News index with year archive, month groups and cursor pagination |
| `/news/[id]` | Announcement rendered from operator markdown (safe client-side AST, no raw HTML) |
| `/search` | Full global search results for players and beatmapsets |
| `/login`, `/register` | Cookie-session login and self-service registration |
| `/settings` | Account identity, country, password change, active sessions, logout-all |
| `/mod` | Moderator workspace: overview, report queue, audit log, user actions |
| `/status` | Infrastructure status: version, storage, uptime, probes and documentation |

Global search is available from the header (button or `Cmd/Ctrl+K`)
and in the mobile navigation menu. It searches users and beatmapsets
through the real API.

## Design system and component library

The UI is an original, section-aware rhythm-game community system
(research: `docs/research/web-ui.md` and
`docs/research/osu-web-components.md`):

- **Section themes:** `ThemeProvider` sets `data-section` and every
  component inherits HSL-derived canvas, surface, raised/interactive
  surfaces, borders, text hierarchy, accent, focus, hover and selected
  tokens. Home is violet, Beatmaps sky-blue, Players rose, Rankings
  mint, Multiplayer indigo, News amber, Settings/Admin muted neutral
  and Status teal. Gameplay semantics (difficulty ramp, grades,
  rulesets, statuses) stay constant across themes.
- **Typography and composition:** moderate weights, clean sans with
  `LINE Seed JP` first and DIN-style tabular numerals; normal-case
  labels; connected lists/tables and section rules instead of a wall
  of cards; reduced-motion support.
- **Honest fallbacks:** avatars and beatmap covers use subdued
  consistent placeholders (no artificial artwork or oversized
  initials); both components accept an optional `src` for future
  authorized artwork. No upstream logos/images/fonts/assets are used.

Foundation tokens live in `src/app.css`. Reusable components live in
`src/lib/ui/`:

- `foundation/` — `ThemeProvider`, `Surface`, `BrandMark`, `Pill`,
  `EmptyState`, `ErrorNotice`, `LoadingBlock`, theme tokens/helper.
- `navigation/` — `GlobalNav`, `CompactNav`, `PageHeader`,
  `SectionTabs`, `Breadcrumbs`, `Pagination`, `SearchDialog`,
  `SiteFooter`.
- `controls/` — `Button`, `IconButton`, `Dropdown`, `Tooltip`,
  `Toggle`, `SearchInput`, `Select`.
- `community/` — `Avatar`, `CountryFlag`, `PlayerIdentity`,
  `RankingRow`, `NewsPreview`, `ProfileHeader`, `Markdown`.
- `gameplay/` — `BeatmapCard`, `BeatmapCover`, `DifficultyIndicator`,
  `DifficultySelector`, `RulesetIndicator`, `GradeIndicator`,
  `ModIndicator`, `ScoreRow`, `ScoreTable`.
- `layouts/` — `CommunityPage`, `ListingLayout`, `ArticleLayout`,
  `ProfileLayout`, `AuthPanel`.

### Component gallery

Run the development server and open `http://127.0.0.1:5173/dev/ui`.
The gallery is development-only (disabled in production builds) and
renders synthetic fixtures across all eight section themes with
default/selected/disabled/open states, long/short content, missing
artwork and desktop/mobile layouts. It is not linked from public
navigation.

## Authentication

Web sessions use HttpOnly cookies set by `POST /api/v2/auth/login`
(`nagoya_session` + JS-readable `nagoya_csrf`). The client sends
`credentials: 'include'` and echoes the CSRF token in `X-CSRF-Token`
for state-changing requests. **No tokens are stored in
localStorage.** The backend also accepts the read-only web session
cookie on the beatmap leaderboard/room GET endpoints so authenticated
browser views work without bearer tokens.

## Develop

```sh
cd web
npm install
npm run dev        # Vite dev server; proxies /api, /oauth, /health, /ready
                   # to NAGOYA_API_TARGET (default http://127.0.0.1:8080)
```

Run the backend first (`cargo run -p nagoya-server -- run`), with
`NAGOYA_COOKIE_SECURE=false` for local HTTP development. Beatmap pages
need a configured provider, e.g.:

```sh
python3 tools/make-test-beatmap/make-test-beatmap.py /tmp/nagoya-beatmaps
NAGOYA_DATABASE_URL=postgres://… \
NAGOYA_BEATMAP_PROVIDER=local NAGOYA_BEATMAPS_DIR=/tmp/nagoya-beatmaps \
NAGOYA_COOKIE_SECURE=false cargo run -p nagoya-server -- run
```

## Verify

```sh
npm run check      # svelte-kit sync + svelte-check (TypeScript + Svelte)
npm run build      # static build → web/build
```

Visual verification is recorded in
`docs/verification/web-ui-overhaul.md`.

## Production serving

`npm run build` emits plain static files to `web/build/` (SPA fallback
`index.html`). Serve them from the **same origin** as the API so the
browser calls `/api/...` without CORS, e.g. with a reverse proxy:

```nginx
location /api/  { proxy_pass http://127.0.0.1:8080; }
location /oauth/ { proxy_pass http://127.0.0.1:8080; }
location /health { proxy_pass http://127.0.0.1:8080; }
location /ready  { proxy_pass http://127.0.0.1:8080; }
location /      { root /srv/nagoya/web/build; try_files $uri /index.html; }
```

The WebSocket endpoint (`/api/v2/notifications/ws`) and SignalR hubs
need Upgrade proxying when game clients connect through the same proxy
(see `docs/self-hosting.md`).

## Configuration (build-time env)

| Variable | Default | Meaning |
|---|---|---|
| `NAGOYA_API_TARGET` | `http://127.0.0.1:8080` | dev-server proxy target |
| `VITE_NAGOYA_API_BASE` | same origin | API base URL override |

## Known scope

- Client-rendered only (SSR disabled): every page fetches real API
  data in the browser; there is no server-side SEO surface.
- Beatmap browsing and leaderboards depend on the server's configured
  beatmap provider; without one the API answers honestly and the UI
  shows an explicit error/empty state.
- Account settings expose only what the backend supports: profile
  read-out, country code, password change, sessions and logout.
- Moderation UI requires a moderator account; the API enforces every
  permission independently.
