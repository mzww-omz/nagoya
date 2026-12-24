# Nagoya web design direction — Beat Sheet (prototype)

- **Status:** proposed visual direction, awaiting owner approval. Production
  SvelteKit pages have not been migrated.
- **Prototype:** `web/prototype/` (static HTML/CSS/JS, synthetic fixtures only,
  no backend calls).
- **Direction seed:** grounded candidate 4 of 7, `c1c0e1cb` (operate mode,
  code-led).
- **Reference studied:** `https://github.com/ppy/osu-web`, local clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754` (research note in
  `docs/research/web-ui.md` records the earlier inspection at
  `1fc73b8e857e1dba69c10fbf2648960165dd474d`).

No upstream source, stylesheet, image, icon, logo, font or other asset is
copied into Nagoya. The findings below are functional and visual observations
used to derive an independent system.

## 1. What the reference components actually do

### Section colour themes

`resources/css/colors.less` defines a single base hue per page (`--base-hue`)
and derives surface, text and accent ramps from it. `section_to_hue_map()` in
`app/helpers.php` maps sections to hues: home → purple (255), beatmaps → blue
(200), rankings → green (115), community/user/multiplayer → pink (333), help
→ orange (45), store → darkorange (20), admin → red (0). The colour changes
the page's whole ground and header treatment, not a single badge.

**Nagoya translation:** four named section inks (Home tangerine, Beatmaps
cobalt, Rankings jade, Player gold) are used on the beat rail, active
indicators and section identity. The page ground stays consistent warm paper
so the site reads as one product; section colour never substitutes for a
semantic state.

### Surfaces and hierarchy

`resources/css/bem/nav2.less` uses a 90px tall header that shrinks to 50px
when pinned. `resources/css/bem/header-v4.less` puts a large art header behind
section pages. `resources/css/bem/beatmapset-panel.less` layers a 100px cover
row with a compact stats row, and `ranking-page-table.less` uses a 3px row
gap with `b5` page ground and `b4` row surfaces. `play-detail.less` builds
score rows from a `b3` base and `b2` leading segment with a `10px` radius.

**Nagoya translation:** we keep the layered surface idea but replace the
large art header with a compact editorial page head (beat rail, title,
summary, meta). Depth comes from paper → darker stock → ink shell and 2px
rules. Beatmap cards and score rows are open editorial bands rather than
filled floating cards; rounded corners are reserved for controls and stamps.

### Navigation and search

`resources/views/layout/_nav2.blade.php` groups primary links by task and
marks the current section with a short bar under the label. Search is a
first-class icon next to the links; `resources/js/quick-search/worker.ts`
backs a grouped search overlay. Mobile navigation in
`resources/views/layout/header_mobile/nav.blade.php` is a separate
accordion-style menu.

**Nagoya translation:** the ink shell groups Home, Beatmaps, Rankings, News,
Status and Gallery. The active section sits on a slightly rotated highlighter
swipe. A `/`-triggered search overlay groups synthetic beatmap, player and
news results. Mobile has its own menu below 960px, with a separate search
overlay and account menu.

### Beatmap previews

`resources/js/beatmapset-panel/index.tsx` renders a cover column, status
badge, title/artist, mapper link, mode icon, difficulty dots and a hover stats
strip. Difficulty colour comes from `getDiffColour()` in
`resources/js/utils/beatmap-helper.ts`. The search page
(`resources/js/beatmaps/search-content.tsx`) keeps search, filters and sort
above a two-column virtualised list.

**Nagoya translation:** a horizontal beatmap card puts original cover art on
the left, then status stamp, mode badge, display title, artist/mapper, BPM,
length and difficulty chips. The browser uses a two-column grid, a search
field, ruleset tabs, status chips and sort above the grid, plus an honest
empty state. A stacked variant serves the homepage deck. Because Nagoya has
no authorised cover-art contract, all covers are original flat SVG
illustrations authored for the prototype.

### Ranking rows

`resources/views/rankings/index.blade.php` puts the ruleset selector in the
page header and a table below; `_main_column.blade.php` combines country,
avatar and username. `ranking-page-table.less` centres numeric columns,
keeps the sorted column at full contrast, dims secondary columns and uses
separate `b4` row surfaces with `3px` spacing.

**Nagoya translation:** a compact table with printed rank plates for the top
three, emblem + name + country chip, right-aligned tabular accuracy, play
count, ranked score and pp. The active sort column gets a highlighter-soft
wash; secondary columns step back. On phones the secondary columns and the
inactive metric hide so the sorted value stays on screen. Country filtering
uses the real `?country=` contract and shows a clearable filter notice.

### Score rows and grade marks

`resources/js/profile-page/play-detail.tsx` places the grade at the leading
edge, beatmap title and difficulty in the middle, accuracy and pp at the
trailing edge, with mods and date as secondary signals. `score-rank.less`
loads official grade SVGs from upstream assets.

**Nagoya translation:** score rows use a 46px typographic grade stamp (not
copied badge art), beatmap title/difficulty, mode, stars, mods and date,
then accuracy and pp. Raw score is the quietest column and hides on phones.
Failed plays show a dashed F and an explicit "Failed" label instead of a pp
number. Grade colours are semantic: SS ink/gold, S highlighter lime, A jade,
B cobalt, C gold, D tangerine, F dashed red; silver variants map from the
API's XH/SH values.

### Profiles

`resources/js/profile-page/header.tsx` uses a cover-driven header and
`detail.tsx` separates identity, stats and action bar. `detail-stats.tsx`
groups rank, pp and counts in one integrated block rather than independent
cards. `game-mode-switcher.tsx` changes the whole profile context.

**Nagoya translation:** an identity header with a large original emblem,
name, country, online state, join date and ruleset tabs; one full-width ink
statistics strip; then an 8/4 split between scorebook tabs (Top plays,
Recent, Firsts, Pinned) and a side rail with Japan standings and player
facts. No covers, bios, medals, rank charts or level bars are invented
because the API does not provide them.

## 2. Nagoya's original direction: Beat Sheet

Beat Sheet is a community rhythm club's printed scorebook and gig-night
programme. It refuses both common defaults for this category: the generic
SaaS card grid and the dark neon gamer dashboard. It also refuses to imitate
osu!web's pink/black interface.

- **Ground and ink:** warm paper `#f4eedf`, darker stock `#ebe3d1`, aubergine
  ink `#1b1725`, ink-soft `#51485e`, muted `#655c70`, rule `#cdc2ac`.
- **Active voice:** highlighter lime `#d9f24a` for active nav, primary
  actions, the first rank plate, the scroll playhead and selected states.
- **Section inks:** Home tangerine `#ff6a3d`, Beatmaps cobalt `#3d5ce0`,
  Rankings jade `#0d9164`, Player gold `#e3a008`, plus danger `#c42d24`.
- **Type:** self-hosted open-source Anybody (display/numerals), Bricolage
  Grotesque (UI/body) and Spline Sans Mono (data/labels). Font files are in
  `web/prototype/assets/fonts/` with sources recorded in
  `web/prototype/assets/fonts/OFL-NOTICE.md`.
- **Signature move:** a 20-tick beat rail at the top of each page head, a
  highlighter swipe on the active nav item and a thin scroll playhead across
  the header. The homepage feature is a programme cover with difficulty chips
  and a small row of stamped grades.
- **Artwork:** eight original flat SVG cover illustrations (Glass Orbit, Neon
  Rain, Paper Cranes at Dawn, Midnight Tram, Coral Bloom, Sunset Sprint,
  Tidal Lock, Arcade Heart) and a 14-symbol original emblem sprite. Emblems
  are non-initial shapes (koi, fox, wave, flower, cat, moon, leaf, bird,
  star, lantern, bolt, comet, note, cloud).
- **No costume:** no gradients, glass blur, neon glow, hard offset shadows,
  gradient text, emoji icons, kicker labels, marketing hero or official
  assets.

## 3. What was borrowed as discipline, not clothes

- From the seed's airport wayfinding challenger: edge-locked navigation and
  filter clarity; section identity stays legible at a glance.
- From the doujin event catalog: whole-cell beatmap cards and a circled /
  highlighted active state; the grid stays dense without becoming a card
  wall.
- From the orienteering map: one reserved highlighter ink for the active
  state, and a legend-like component gallery.
- From the factory catalog: compact catalogue codes (`#01`) and a disciplined
  use of numbered artifacts, without adopting the matte-black sleeve look.
- From the emission-line rail: state shown through line weight, fill and
  placement, not only colour.

## 4. Prototype inventory and review notes

| File | Purpose |
|---|---|
| `web/prototype/index.html` | Homepage: featured beatmap, server pulse, recent scores, news desk, beatmap deck |
| `web/prototype/beatmaps.html` | Beatmap browser: search, ruleset tabs, status chips, sort, cards, empty state, pagination |
| `web/prototype/player.html` | Player profile: identity header, ruleset tabs, ink stats strip, scorebook tabs, side rail |
| `web/prototype/rankings.html` | Rankings: ruleset, performance/score sort, country filter, dense table, pagination |
| `web/prototype/gallery.html` | Component gallery: foundations, headers, tabs, buttons, pagination, beatmap cards, ranking rows, score rows, difficulty indicators, grade indicators, player identities |
| `web/prototype/assets/` | Original SVG covers/emblems/icons, self-hosted fonts, CSS tokens, fixture data and shared JS |
| `web/prototype/screenshots/` | Real-browser full-page captures at 1440px and 390px |

All fixture names, scores, beatmaps, news, counts and server figures are
synthetic and identified as such in the prototype strip, page meta, footer
and README. Unsupported features (favourites, audio previews, chat, medals,
followers, replay downloads, settings page, live login/logout) are absent or
visibly disabled.

## 5. Verification performed

- Chromium (Playwright) full-page captures at 1440×900 and 390×844 for all
  five pages; no page-level horizontal overflow at 1440, 1280, 1024, 768 or
  390px.
- No console errors, page errors, failed requests or broken images; all
  three self-hosted fonts load.
- Interaction checks: search open/filter/Escape, account menu, mobile menu,
  beatmap search/mode/status/reset/empty state, profile ruleset and listing
  tabs, rankings country filter/clear/sort/ruleset, gallery tabs and
  pagination.
- Impeccable mechanical detector on `web/prototype`: only the intentional
  `cream-palette` warning remains (the warm paper stock is the committed
  Beat Sheet ground, not a default). All undersized-text and icon-tile
  findings were resolved.
- Contrast checked for text, chips, stamps, grades, dark panels and section
  accents against their actual surfaces.
