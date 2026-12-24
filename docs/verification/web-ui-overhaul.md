# Web UI overhaul — verification report

- Date: 2026-12-24
- Branch: `feat/web-ui-overhaul` (created from `main` @ `1bdc811`)
- Scope: complete first-party web frontend overhaul (`web/`) built as a
  reusable component library with section-based theme inheritance, plus
  the minimal read-only web-cookie auth support needed by beatmap/room
  views.
- Reference research:
  - [`docs/research/web-ui.md`](../research/web-ui.md) — information
    architecture, page patterns and responsive conventions.
  - [`docs/research/osu-web-components.md`](../research/osu-web-components.md)
    — source-level study of the upstream component implementations.
  - Reference repository inspected outside Nagoya at
    `/Users/agemizu/osu-web-research`, revision
    `1fc73b8e857e1dba69c10fbf2648960165dd474d` (AGPL-3.0-or-later).

## Environment

- **Backend:** real `nagoya-server` built from the branch, connected to a
  real local PostgreSQL 16.15 instance (`127.0.0.1:55432`, database
  `nagoya`). Migrations ran through the normal server startup path.
- **Beatmap content:** operator-style local provider
  (`NAGOYA_BEATMAP_PROVIDER=local`, `NAGOYA_BEATMAPS_DIR=…`) with 12
  original synthetic beatmapsets generated from Nagoya's own
  `tools/make-test-beatmap` approach (26–64 circles each, multiple
  difficulties, all statuses represented). No third-party or official
  beatmap assets were used.
- **Data seeded through real contracts:**
  - 14 accounts via `nagoya create-user --kind raw-password` (one
    administrator/moderator, 13 players), countries set through
    `PUT /api/v2/auth/country` with cookie + CSRF.
  - 49 competitive scores submitted through the lazer solo token +
    submission pipeline (`POST …/solo/scores`, `PUT …/solo/scores/{token}`),
    producing real pp/accuracy/rankings. Twenty extra seed attempts
    were rejected with 422 (mismatched claimed grades) — real server
    validation, not UI faults.
  - Rankings recalculated with `nagoya recalculate-rankings`.
  - 5 news posts published via `nagoya publish-news` with original
    markdown bodies (publish dates spread across 2026/2025 for archive
    coverage).
  - 3 multiplayer rooms created via `POST /api/v2/rooms` (2 playlist
    rooms, 1 realtime head-to-head room), with second participants
    joined via `PUT /api/v2/rooms/{id}/users/{user}`.
- **Frontend:** SvelteKit dev server on `127.0.0.1:5173` proxying to the
  backend; `before` baseline served from a `git archive main web`
  snapshot on `127.0.0.1:5174` against the same backend.
- **Browser automation:** Playwright (chromium-1259) via a local
  verification script outside the repository. Screenshots and the raw
  capture JSON live in the git-ignored lab directory:
  `/private/var/folders/9m/6w3kk1817f9d8zq7967yn0mh0000gn/T/opencode/nagoya-lab/screenshots/`
  (`before/` has 9 baseline PNG captures + `report.json`; `after/` has
  70 final screenshot entries in `report.json`, 73 PNG files including
  the open-state search dialog capture and two superseded captures).
- **Credentials:** test accounts use ephemeral local lab passwords
  only; no credentials are recorded in this report or the repository.

## Stage 1 — source-level component research

`docs/research/osu-web-components.md` documents upstream
`ppy/osu-web` implementations for beatmap preview cards, ranking rows,
score/best-performance rows, page headers, global navigation, compact
navigation, section tabs, pagination, buttons, difficulty indicators,
game-mode indicators, grade indicators, player avatars, country flags,
profile elements, article/wiki layouts, tooltips and dropdowns. For
each it records source paths, component structure, visual hierarchy,
theme inheritance, typography, spacing, interaction states, responsive
behaviour and reuse, plus a mapping to Nagoya's independent components.
No upstream source code, stylesheets, images, icons or fonts were
copied.

## Stage 2–3 — Nagoya UI library and section themes

`web/src/lib/ui/` contains original Svelte 5 components:

- `foundation/` — `ThemeProvider`, `Surface`, `BrandMark`, `Pill`,
  `EmptyState`, `ErrorNotice`, `LoadingBlock`, `theme.ts` (section
  path → theme mapping).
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

The legacy `web/src/lib/components/` directory and conflicting per-page
CSS were removed; all imports use `$lib/ui/`.

**Theme inheritance:** `ThemeProvider` provides the active section
through Svelte context and sets `data-section` on the site wrapper.
`web/src/app.css` derives every surface token (canvas, base/raised/
interactive surface, accent, accent foreground, primary/secondary/muted
text, hover, selected, border, focus ring) from HSL variables per
section: Home violet, Beatmaps sky blue, Players rose, Rankings mint,
Multiplayer indigo, News amber, Settings/Admin muted neutral and Status
teal. Components read only semantic tokens, so the same `BeatmapCard`,
`ScoreTable` or `Button` adapts automatically in any section.
Gameplay semantics (difficulty ramp, grades, rulesets, statuses) are
theme-independent tokens and keep their meaning everywhere.

## Stage 4–5 — component gallery and visual rules

`/dev/ui` (`web/src/routes/dev/ui/+page.svelte`) is a development-only
gallery gated on `import.meta.env.DEV`; production builds render only a
"Development only" notice. Synthetic fixtures in `fixtures.ts` are
clearly labelled sample records and never used by production pages.
The gallery renders:

- the theme inheritance matrix: identical buttons, tabs, pills,
  difficulty/grade indicators, player identity, flag and ruleset
  indicator across all eight section themes side by side;
- controls in default/selected/disabled/error states, open dropdown,
  open and hover tooltips, search/select/toggle inputs, surfaces,
  loading/empty/error states;
- breadcrumbs, section tabs with keyboard support, pagination states;
- gameplay components in the beatmaps theme: beatmap cards (row,
  compact, search; missing artwork, long text), difficulty/ruleset/
  grade/mod indicators, interactive difficulty selector and score table;
- community components: avatars, flags, player identities (short, long,
  no country), news previews, ranking rows in the rankings theme and a
  full profile layout in the players theme;
- article layout + markdown in the news theme.

Gallery captures: `after/ui-gallery-1440.png`,
`after/ui-gallery-768.png`, `after/ui-gallery-390.png`.

Visual rules applied: consistent 3–12px radii and type scale, connected
lists/tables with thin rules instead of card walls, no gradients, no
uppercase letter-spaced eyebrow labels, no decorative badges, no
fabricated graph/history data, inset-only box-shadows for tab/search
state lines, subdued neutral artwork/avatar fallbacks (a neutral waveform cover
mark and restrained initial avatars; optional `src` hook for future
authorized assets), and a content-first homepage without an oversized
hero.

## Stage 6 — production pages integrated

Every page composes shared components:

- **Home** (`/`) — immediate content hub: news, beatmap cards from the
  real search endpoint, recent real plays, online presence, top players,
  multiplayer rooms and account links. Infrastructure/version/storage/
  probes live only on `/status`.
- **Rankings** (`/rankings`) — `ListingLayout`, `SectionTabs`,
  `Pagination`, `RankingRow`; ruleset/type switches, validated country
  filter, honest empty state.
- **Profiles** (`/users/[id]`) — `ProfileLayout`, `ProfileHeader`,
  `SectionTabs`, `ScoreTable`; ruleset switching, compact statistics,
  score listing tabs with counts and "show more".
- **Beatmaps** (`/beatmaps`, `/beatmaps/[id]`) — `BeatmapCard`,
  `DifficultySelector`, `ScoreTable`, `Breadcrumbs`; search/filter
  controls, detail metadata, statistics grid and cookie-authenticated
  leaderboard/personal best.
- **Multiplayer** (`/multiplayer`, `/multiplayer/[id]`) — listing with
  room type/status filters and room detail with playlist, modifiers and
  room leaderboard.
- **News** (`/news`, `/news/[id]`) — `NewsPreview`, `ArticleLayout`,
  `Markdown`, archive sidebar and year tabs.
- **Search** (`/search` + global `SearchDialog`) — shared player
  identities and beatmap cards; `Cmd/Ctrl+K` dialog with live results.
- **Settings** (`/settings`), **Moderation** (`/mod`), **Status**
  (`/status`), **Login/Register** (`AuthPanel`), error page — all use
  shared `Button`, `SectionTabs`, `Pill`, notices and state blocks.

**Read-only cookie auth support:** the first-party web frontend uses an
HttpOnly `nagoya_session` cookie. Public-with-viewer read endpoints
(`GET /api/v2/beatmaps/{id}/scores`, room discovery/details/leaderboard)
now accept that cookie as an alternative to a bearer token through
`web_auth::resolve_optional_session` / `scores::authenticate_read`.
Bearer precedence is unchanged, invalid cookies resolve anonymous where
the viewer is optional (401 where auth is required), and mutating
endpoints keep bearer/CSRF rules. Documented in
`docs/protocol/lazer.md`; regression test
`leaderboard_accepts_web_session_cookie` in
`crates/nagoya-lazer-gateway/tests/beatmap_discovery.rs`.

## Screenshots (before → after)

All paths below are relative to
`/private/var/folders/9m/6w3kk1817f9d8zq7967yn0mh0000gn/T/opencode/nagoya-lab/screenshots/`.

| View | Before (`main`) | After (overhaul) |
|---|---|---|
| Home 1440 | `before/home-1440.png` | `after/home-1440.png` |
| Home 390 | `before/home-390.png` | `after/home-390.png` |
| Rankings 1440 | `before/rankings-1440.png` | `after/rankings-1440.png` |
| Rankings 390 | `before/rankings-390.png` | `after/rankings-390.png` |
| Player profile 1440 | `before/user-kaito-1440.png` | `after/user-kaito-1440.png` |
| Beatmap browser 1440 | `before/beatmaps-1440.png` | `after/beatmaps-1440.png` |
| Beatmapset details 1440 | `before/beatmap-9002-1440.png` | `after/beatmap-9002-1440.png` |
| News article 1440 | `before/news-detail-1440.png` | `after/news-detail-1440.png` |
| Login 1440 | `before/login-1440.png` | `after/login-1440.png` |

Additional after captures cover 1920, 768 and 390 breakpoints; news
index; global search results and search dialog; multiplayer browser and
room details; authenticated settings/moderation; status page;
empty/error states; mobile navigation; and the component gallery at
1440, 768 and 390.

## Responsive and interaction verification

- Captures at **1440, 1920, 768 and 390 px** for public pages (plus
  authenticated settings/moderation at 1440 and 390).
- Automated DOM checks across every captured page found **zero
  horizontal document overflow**.
- Network/console capture showed no application errors or page errors.
  The only non-2xx responses were the expected anonymous
  `GET /api/v2/auth/me` 401 session probe (58 requests) and deliberate
  missing-resource routes (`beatmapsets/999999` 404 ×2,
  `users/does-not-exist` 404 ×1).
- Authenticated journey verified through the real login form
  (`aeris`), HttpOnly cookie session persisted across navigation,
  settings/session table rendered, moderation workspace rendered, and
  beatmap leaderboards loaded through the read-only cookie auth with
  personal best (`Your best #1`) displayed.
- Search dialog produced 3 live results for `ka`; keyboard checks
  passed: first Tab focuses "Skip to main content", Enter targets
  `#main-content`, `Cmd/Ctrl+K` opens the search dialog with focus in
  the search input, Escape closes it, and arrow keys change selected
  tabs.
- Defects found from screenshots and fixed before final capture:
  - `.container.page` padding override removed page gutters at narrow
    widths — fixed.
  - News previews showed raw markdown/truncated headings — added safe
    preview cleanup and title-heading suppression.
  - Mobile profile score table hid pp off-screen — kept pp visible and
    hid mods on small screens.
  - Beatmap detail stat grid left empty cells — fixed responsive column
    counts.
  - Room playlist ordering was 2-based — now 1-based.
  - Settings dates used mixed locale/short-screen clipping — fixed
    locale formatting and hid secondary columns on mobile.
  - Mobile navigation toggle closed itself when the icon SVG swapped —
    fixed event propagation and recaptured.
  - Homepage previously exposed infrastructure/uptime/PostgreSQL info —
    removed from home; retained on `/status`.
  - Gallery open dropdown/tooltip overlapped adjacent panels — rendered
    the open dropdown in flow and reserved space for the open tooltip.
  - Gallery ranking table kept Accuracy/Plays headers on mobile while
    rows correctly hide those cells — hid matching headers at ≤700px.
  - Settings section nav links ran together at 390px — added spacing.
  - Site footer wrapped the API column awkwardly at 768px — stack footer
    at ≤900px.
  - News archive tabs stretched when the sidebar became two columns at
    768px — start-aligned archive blocks.

## Build and test results

| Check | Result |
|---|---|
| `cd web && npm run check` (svelte-check) | **PASS** — 0 errors, 0 warnings |
| `cd web && npm run build` (static production build) | **PASS** — emitted `web/build` via `@sveltejs/adapter-static` |
| `cargo fmt --all -- --check` | **PASS** |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | **PASS** |
| `cargo test --workspace --all-features --no-fail-fast` | **PASS** — all suites ok, 0 failed (71 test-result groups) |
| New `leaderboard_accepts_web_session_cookie` integration test | **PASS** (cookie auth accepted, invalid cookie 401) |
| Browser E2E verification (Playwright, real backend + PostgreSQL) | **PASS** — 72 report entries (70 screenshots), 0 overflow, login/search/keyboard probes passed |

Notes: the Vite production build prints SvelteKit's own generated
`.svelte-kit/generated/root.svelte` deprecation notice; project source
has zero svelte-check diagnostics. PostgreSQL-gated storage test suites
in the workspace run with skips when `NAGOYA_TEST_DATABASE_URL` is
unset; the live server verification exercised PostgreSQL migrations and
data paths directly.

## Licence and asset considerations

- Reference `ppy/osu-web` (AGPL-3.0-or-later) was inspected externally
  only; no code, stylesheets, images, logos, fonts, music or other
  assets were copied into Nagoya.
- Nagoya remains AGPL-3.0-only; all new Svelte/CSS/Rust code is
  original to this repository.
- Beatmaps used for verification are original synthetic content
  generated by Nagoya's own tooling. Avatars and beatmap artwork in the
  UI are subdued original placeholders (theme-token neutral tiles with
  a small waveform mark and restrained initial avatars), not official
  or third-party artwork; no external image hotlinks. Both accept an
  optional `src` integration point for future authorized artwork.
- Preferred fonts (`LINE Seed JP`, DIN-style numerals) are referenced by
  CSS stack only; no font binaries are vendored and system fallbacks
  apply.
- The development gallery uses only synthetic fixtures, never
  fabricated production data.

## Remaining limitations / notes

- The public API does not expose uploaded avatar image URLs for the web
  contract or beatmap cover art; subdued placeholders are used instead.
  If the backend later adds authorized asset URLs, `Avatar` and
  `BeatmapCover` accept an optional `src`.
- Beatmap leaderboards require authentication (existing lazer contract);
  anonymous visitors see a clear sign-in state, while signed-in web
  sessions now work through the read-only cookie fallback.
- There is no global recent-scores endpoint in the backend contract;
  the home "Recent plays" section honestly samples recent public plays
  from top-ranked players via existing profile score listings. A future
  web-defined activity endpoint could make this a complete firehose.
- Private room visibility and room leaderboard personalization rely on
  the same read-only cookie fallback; creating/joining rooms remains a
  lazer client action.
- UI copy is English (matching the existing frontend); font stacks
  include Japanese coverage when LINE Seed JP / system CJK fonts are
  installed.
- Browser automation lives in the local lab and is not committed as a
  project dependency; the repository intentionally keeps the frontend
  dependency set to SvelteKit/Svelte/TypeScript/Vite.
