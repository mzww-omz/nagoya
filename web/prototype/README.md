# Nagoya web design prototype — Beat Sheet

Standalone, browser-accessible design prototype for the clean-slate Nagoya
web redesign. It is **not connected to the backend**, does not import the
existing SvelteKit UI or stylesheet, and uses **synthetic development
fixtures only**. The existing API client, authentication logic, TypeScript
models and production routes remain untouched.

The visual direction is proposed and **awaits owner approval**. No production
page migration should start from this branch until that approval is recorded.

## Run locally

From the repository root, using the Vite already installed for `web/`:

```sh
cd web/prototype
../node_modules/.bin/vite --port 4173 --host 127.0.0.1
```

Open <http://127.0.0.1:4173/>. No install step, no new dependencies, no API
proxy and no backend are required.

## Pages

| URL | What it demonstrates |
|---|---|
| `/index.html` | Homepage: global shell, featured beatmap programme cover, server pulse, recent score rows, news desk, beatmap deck |
| `/beatmaps.html` | Beatmap browser: search, ruleset tabs, status chips, sort, beatmap cards, empty state, pagination |
| `/player.html` | Player profile: emblem identity, ruleset switcher, ink statistics strip, scorebook tabs, standings rail |
| `/rankings.html` | Rankings: ruleset tabs, performance/ranked-score sort, country filter, dense table, pagination |
| `/gallery.html` | Component gallery: foundations, page headers, tabs, buttons, pagination, beatmap cards, ranking rows, score rows, difficulty indicators, grade indicators, player identities |

## Synthetic fixtures

Every name, score, beatmap, news item, count and server figure is invented for
visual evaluation. The prototype strip at the top of every page and the footer
say so, and page meta repeats it where numbers appear.

- **Players:** `sora_drift`, `kuroame`, `tidal.rin`, `hana.exe`, `nori_pop`,
  `velvet_tempo`, `pixel_garden`, `aoi_loop`, `static_bloom`,
  `mochi_circuit`, `lumen_arcade`, `cafe_break`, `rainy_day`,
  `nordic_note`, and the current fixture user `mizu`.
- **Beatmaps:** eight invented sets across osu!, taiko, catch and mania.
- **Scores / rankings / news / server pulse:** all generated in
  `assets/js/fixtures.js`.

Features Nagoya's API does not expose today (favourites, audio previews,
chat, medals, followers, replays without a replay, rank history, settings
page, live login/logout) are absent or visibly disabled.

## Design direction

**Beat Sheet** — a community rhythm-club scorebook and gig-night programme:
warm paper, aubergine ink, highlighter-lime active state, four section inks,
heavy rules, stamped grades, self-hosted Anybody / Bricolage Grotesque /
Spline Sans Mono, original flat SVG cover art and non-initial player emblems.

- Full rationale and osu!web component study:
  [`docs/research/web-design-direction.md`](../../docs/research/web-design-direction.md)
- Proposed token-bearing system: [`DESIGN.md`](../../DESIGN.md)
- Surface brief and direction contract: `.impeccable/surfaces/web.md`
- Font provenance and licenses: `assets/fonts/OFL-NOTICE.md`

## Functional prototype behavior

- Global search opens from the button or `/`, groups synthetic beatmap,
  player and news results, filters as you type, and closes with Escape.
- Account menu and mobile navigation open and close with keyboard/outside
  click handling.
- Beatmap search, ruleset tabs, status chips, sort, reset and empty state
  work against the eight synthetic sets. Pagination page 2+ explains that
  only page 1 is populated instead of faking results.
- Player ruleset tabs update the whole stats strip and listing; Top plays,
  Recent, Firsts and Pinned tabs filter the synthetic score rows.
- Rankings ruleset tabs, performance/ranked-score sort, country filter,
  clear-filter notice and sorted-column emphasis work against synthetic
  standings.
- Gallery tabs and pagination are interactive specimens.
- A thin highlighter playhead tracks scroll progress across the sticky shell.

## Verification

Real-browser full-page captures are in `screenshots/`:

- `home-desktop.png`, `home-mobile.png`
- `beatmaps-desktop.png`, `beatmaps-mobile.png`
- `player-desktop.png`, `player-mobile.png`
- `rankings-desktop.png`, `rankings-mobile.png`
- `gallery-desktop.png`, `gallery-mobile.png`
- interaction states: `search-dialog.png`, `account-menu.png`,
  `mobile-nav.png`, `mobile-search.png`, `beatmaps-empty.png`

Checked with Chromium (Playwright) at 1440×900 and 390×844: no console/page
errors, no failed requests, no broken images, all three fonts loaded, no
page-level horizontal overflow at 1440, 1280, 1024, 768 or 390px, and 31
interaction/layout assertions passing. The Impeccable detector was run once;
only the intentional `cream-palette` warning remains because the warm paper
stock is the committed Beat Sheet ground.

## Ownership and scope

- Original prototype code and artwork: AGPL-3.0-only, matching Nagoya.
- No files from `references/osu-web` are copied, linked or shipped.
- Do not wire this prototype to the backend or replace production pages until
  the owner explicitly approves the visual direction.
