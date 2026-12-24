# Nagoya UI Library — component review build

Standalone component gallery for the seven shared components in scope:

1. Global navigation
2. Page header
3. Section tabs
4. Beatmap card
5. Ranking row
6. Score row
7. Pagination

This replaces the rejected "Beat Sheet" direction entirely. It is a
**visual review build**, not a homepage, campaign or site redesign. No
backend calls, no production SvelteKit changes, and all names, beatmaps,
scores and counts are **synthetic fixtures**.

The existing `web/src/` API client, auth logic, models and routes are
untouched.

## Run locally

```sh
cd web/prototype
../node_modules/.bin/vite --port 4173 --host 127.0.0.1
```

Open <http://127.0.0.1:4173/>.

No install step, new dependency, API proxy or backend is required. The page
uses only system UI fonts and inline original SVG icons/avatar marks; there
are no external assets or font requests.

## What the gallery demonstrates

- **Global navigation** — 50px desktop bar with task links, search button,
  notification icon, account menu and a separate mobile panel.
- **Page header** — compact section-tinted row driven by `--section`. The
  section theme switch (Home, Beatmaps, Rankings, Community, Help) retints
  the page header, active navigation item, tab underline, sorted column and
  active pagination page together.
- **Section tabs** — underline tabs with optional counts and compact ruleset
  tabs (osu!, taiko, catch, mania). Click and arrow keys operate both.
- **Beatmap card** — metadata-led card with mode, difficulty-spectrum dots,
  status, BPM/length, title, artist/mapper and difficulty badges. No cover
  artwork is invented.
- **Ranking row** — dense standings row in a table with rank, procedural
  avatar, player, country code, accuracy, play count, ranked score and
  emphasised performance pp. Secondary columns hide on phones.
- **Score row** — grade tile, beatmap/difficulty, mode, stars, mod chips,
  date, accuracy and pp; failed play shows a `Failed` result label.
- **Pagination** — full Previous/page-numbers/Next control and a compact
  `Page N of M` variant. Both stay in sync when clicked.

Review links in the navigation and account menu are intentionally
non-navigating in this build.

## Design and research

- Source-level osu!web study and mapping to these components:
  [`docs/research/web-design-direction.md`](../../docs/research/web-design-direction.md)
- Proposed token system: [`DESIGN.md`](../../DESIGN.md)
- Surface brief: `.impeccable/surfaces/web.md`
- Design sidecar: `.impeccable/design.json`

The reference clone is outside the repository; no upstream source, CSS,
image, icon, logo, font or asset is copied.

## Files

- `index.html` — component gallery page
- `assets/css/app.css` — tokens and component styles
- `assets/js/fixtures.js` — synthetic data
- `assets/js/components.js` — component render functions and inline icons
- `assets/js/app.js` — rendering and interactions
- `assets/img/favicon.svg` — simple Nagoya N mark
- `screenshots/` — real-browser captures (desktop, mobile, states)

## Verification

Chromium (Playwright) captures in `screenshots/`:

- `gallery-desktop.png` (1440×900 full page)
- `gallery-mobile.png` (390×844 full page)
- `states/rankings-theme.png` (Rankings section theme active)
- `states/user-menu.png`
- `states/mobile-nav.png`
- `states/pagination-page5.png`

Checks performed:

- No console or page errors; no failed resources; no broken images.
- No page-level horizontal overflow at 1440, 1280, 1024, 768 or 390px.
- 25 interaction/layout assertions passing (theme switch across nav/header/
  token, tab click + arrow keys, ruleset tabs, user menu/Escape, pagination
  page/next/compact sync, mobile nav, mobile ranking table fit).
- Impeccable detector: only the intentional `cramped-padding` warning on
  edge-to-edge table/list stages remains.

## Scope gate

Only these seven components are implemented. Do not add a homepage,
promotional copy, additional pages, backend integration or production
migrations until the owner reviews and approves this component direction.
