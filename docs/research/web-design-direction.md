# Nagoya component system — osu!web reference study and decisions

- **Status:** seven-component review build, awaiting visual approval.
- **Prototype:** `web/prototype/` — one static gallery page with synthetic
  fixtures, no backend calls.
- **Reference source:** `https://github.com/ppy/osu-web`, local clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754`.
- **Rendered reference:** public pages `https://osu.ppy.sh/`,
  `/rankings/osu/performance` and `/beatmapsets` were inspected locally on
  2026-12-25 for visual comparison. Reference captures were kept outside the
  repository and are not redistributed.
- **Licence:** osu-web is AGPL-3.0-or-later; Nagoya is AGPL-3.0-only. No
  upstream source, stylesheet, image, icon, logo, font or asset is copied.
  Nagoya keeps its own circular wordmark, Quicksand typography, CSS grade
  circles with Font Awesome category icons, Font Awesome Free interface
  icons and its own component styling. Font Awesome Free is used under its
  own CC BY 4.0 licence, not copied from osu-web.

## 1. What the source and rendered reference actually do

### 1.1 One hue produces a complete tinted surface and text family

Source:

- `resources/views/master.blade.php` writes `--base-hue-default` and
  `--base-hue-override` on `<body>` using `section_to_hue_map()` from
  `app/helpers.php` (home 255, beatmaps 200, rankings 115, community 333,
  help 45, etc.).
- `resources/css/layout.less` resolves `--base-hue` from those two values.
- `resources/css/colors.less` derives every role from that hue:
  highlights `h1`/`h2`; light content `c1`/`c2`; light accents `l1`–`l4`;
  muted `f1`; dark theme surfaces `d1`–`d6`; neutral surfaces `b1`–`b6`.
  Saturation and lightness are fixed; only hue changes.
- `resources/css/sections.less` reuses section colours for menu accents.
- Components consume the roles: `header-v4.less` (`d5` title row, `d4` link
  bar), `osu-page.less` (`b5` generic body, `d3` ranking-info block),
  `ranking-page-table.less` (`b4` rows, `b3` hover), `beatmapset-panel.less`
  (`b2` panel, `b4`/`b3` hover), `play-detail.less` (`b3` row, `b2` segments).

Rendered reference: the rankings page is a complete dark green room (page
`b5`, header block `d3`/`d4`, rows `b4`); the beatmaps page is blue-grey; the
header wash carries rich artwork tinted into the section's palette. The page
is not a neutral dark shell with a coloured accent.

**Nagoya implementation:** `assets/css/app.css` defines `--hue` per
`data-theme` (home 262, beatmaps 202, rankings 140, community 328, help 38)
and derives all tokens with `hsl(var(--hue) …)`: `b6`–`b1` surfaces,
`d6`–`d1` stronger theme blocks, `h1`/`h1-soft` accents, `c1`/`c2`/`l1`–`l3`/
`f1` text. Because every component uses these tokens, switching theme retints
the nav wash, page header, tab bar, content panel, beatmap card cards, table
rows, score rows and pagination together. Screenshot evidence exists for all
five themes.

### 1.2 Global navigation sits on the page's atmospheric top wash

Source:

- `resources/views/layout/_nav2.blade.php` renders logo, task-group links,
  search circle, utility actions and account avatar.
- `resources/css/bem/nav2.less`: 90px bar shrinking to 50px, 10px link
  gutters, 3px yellow hover marker, 40px circular search button, link bar under
  the active section.
- `resources/css/bem/nav-button.less`: circular icon buttons with a
  translucent light hover fill.
- `resources/js/core/sticky-header.ts`: pins `body.js-header-is-pinned`
  once `pageYOffset > 30`; `nav2.less` transitions the bar 90px → 50px,
  `avatar.less` 70px → 40px, logo 80px → 40px, and `nav2-header.less` fades
  a section-colour overlay (`h2`) to 100% over the fixed header, leaving a
  solid theme-coloured compact bar while scrolling.
- `resources/views/layout/_header_user.blade.php` and
  `resources/views/layout/header_mobile/nav.blade.php` +
  `navbar-mobile*.less` handle account and mobile navigation separately.

Rendered reference: desktop navigation is transparent over a full-width
artwork wash; the circular brand badge and lowercase task links sit directly
on it. Once scrolled, the same navigation becomes a solid, compact,
theme-coloured 50px bar pinned to the top with a smaller badge, smaller
avatar and a thin accent bottom edge. The active link has a thick coloured
underline; search and account stay on the right; there is no floating
toolbar container.

**Nagoya implementation:** a full-width `.nav-hero` holds four cover images
blurred into a theme-tinted wash that fades into `b6` (with reserved height so
the fixed header overlays it). The navigation is fixed to the top: at rest it
is transparent, 68px tall, with a circular `nagoya` wordmark badge, lowercase
links, 4px `h1` active underline, Font Awesome Free magnifying-glass/bell
icons, 38px circular DiceBear Lorelei avatar and account menu. After 28px of
scroll, `initStickyHeader()` adds `.is-pinned`: height shrinks to 50px, badge
58→38px, avatar 38→30px, buttons 38→32px, and the bar becomes a solid
theme-coloured strip (`hsl(var(--hue) 50% var(--pinned-l))`) with a soft
shadow and `h1-soft` bottom edge; mobile shrinks 60→48px. `scroll-padding-top`
keeps in-page tab targets below the pinned bar. Clicking a nav link switches
the active section and preview theme.

### 1.3 Page header and section tabs form one compact block

Source:

- `resources/views/layout/_page_header_v4.blade.php` and
  `resources/js/components/header-v4.tsx` render a title row (icon + page
  title + optional content) and a second row of section links.
- `header-v4.less`: `d5` title row, `d4` link bar, 55px desktop title height,
  generic icon slot keyed by section.
- `header-nav-v4.less`: 14px section links with a 5px rounded active/hover
  bar at the bottom; `header-nav-mobile.less` collapses them into a select
  toggle on small screens.
- `resources/views/objects/_ruleset_selector.blade.php`,
  `playmode-tabs.tsx`, `game-mode.less` / `game-mode-link.less`: icon-led
  ruleset switches at the top-right of the title row, active white/bold.
- `page-tabs.less` / `page-mode-link.less`: underline page tabs, 5px active
  stripe, transparent inactive state.

Rendered reference: the rankings page header is a single tinted block with a
lowercase title row and a tab row, no subtitle or description. Inactive tabs
are softly tinted by the section hue; the active tab is white with a bright
thick underline. Ruleset icons sit at the right of the title row.

**Nagoya implementation:** `.page-header` is a 10px-rounded `d4`/`d3` block:
title row with outline icon, lowercase `component gallery`, and a five-pill
theme switch; below it, the integrated component tab bar (navigation, page
header, tabs, beatmap card, ranking row, score row, pagination). Active tabs
are `c1` 700 with a 4px `h1` bar; inactive tabs are `l1` (theme-tinted); hover
previews the bar. The content panel is a separate `b5` rounded block 6px
below. Duplicate section underline and ruleset tab variants are demonstrated
in the tabs section using soft, borderless states.

### 1.4 Beatmap card is cover-led and compact

Source:

- `resources/js/beatmapset-panel/index.tsx` composes the panel: cover column,
  status badge, title, artist, mapper, mode icon, difficulty dots, extra
  stats and hover actions.
- `beatmapset-panel.less`: 100px desktop panel, `b2` base, `b4` hover info
  background, cover column, right menu, play button.
- `beatmapset-cover.less`: fixed cover sizes (`45×30`, `50×50`, `70×60`,
  `--full`).
- `resources/js/utils/beatmap-helper.ts` maps star rating through a
  `difficultyColourSpectrum` (blue → cyan → green → yellow → orange → red →
  purple).
- `beatmapset-status.less`: status colours come from real status roles.

Rendered reference: two-column grid of ~100px cards. Cover art is a crisp
square on the left; the info area shows a darkened, blurred continuation of
the same cover behind title, artist and mapper. Status is a bright pill,
followed by the mode icon and a row of coloured difficulty dots. No BPM,
length or star duplicates clutter the base card.

**Nagoya implementation:** four public-domain cover artworks are first-class
left-hand 106px images; a blurred copy fills the card behind a theme-tinted
gradient. Text hierarchy is 16px 700 title → 13px 600 `by artist` → 12px 500
`mapped by mapper`. The bottom row is bright status pill + mode icon +
6×12px difficulty dots only. Hover lifts the card 1px, brightens the overlay
and scales the cover. No duplicate difficulty labels or metadata table.

### 1.5 Ranking rows are soft, separate rows with real identity

Source:

- `resources/views/rankings/index.blade.php` puts ruleset, filters, sort,
  table and pagination in the page structure.
- `rankings/global.blade.php`: rank, player, accuracy, play count, ranked
  score, performance and grade-count columns; non-sorted columns receive
  `--dimmed`, active sort column `--focused`.
- `rankings/_main_column.blade.php`: country flag, avatar and username are
  one compact player cluster.
- `ranking-page-table.less`: separate `b4` rows with 3px spacing, `b3`
  hover, dimmed `f1` columns, no visible grid borders.
- `sort.less`: compact filled sort buttons, e.g. active Performance.

Rendered reference: table headers are 11–12px title case, not uppercase.
Rows are independent rounded `b4` bands with flag + avatar + username; the
sorted Performance column is bright/bold while other numbers recede.

**Nagoya implementation:** `border-spacing: 0 4px` table; rounded `b4` rows
and `b3` hover; 21×16px MIT flag SVGs, 26px DiceBear Lorelei CC0 avatars,
13px 700 username; columns `#rank`, player, accuracy, play count, ranked
score and performance; title-case 11.5px headers with Performance
white/bold; secondary numbers `l2`, performance `c1` 700 with small `pp`.
On phones only rank, player and performance remain. No grade-count columns
or rank-change arrows because Nagoya's API does not provide them.

### 1.6 Score rows are compact segmented bands with expressive grades

Source:

- `resources/js/profile-page/play-detail.tsx`: grade at the leading edge,
  beatmap title/artist, difficulty name, time, accuracy, weighted pp, mods,
  pp and optional menu.
- `play-detail.less`: `b3` row, `b2` main segments, 10px radius, 5px vertical
  padding, mods block, pp arrow clip-path, accuracy yellow, difficulty
  yellow-dark, time `f1`.
- `score-rank.less`: official rank SVGs mapped by grade string.
- `mod.less`: mod category colours (Automation blue, Conversion purple,
  DifficultyIncrease red, DifficultyReduction lime, Fun pink, System
  yellow), icon masks; `colors.less`: `@colour-rank-d`…`@colour-rank-ss`.

Rendered reference (from profile listings): a slim horizontal band where
main score detail and right stats are separate tonal segments; grade badge
leads; mod icons sit before pp; pp is the loudest value.

**Nagoya implementation:** 62px row with three tonal sections: `b3` main,
`b2` mods and `b2` stats. Grade is a CSS colour circle with the grade letter
and a small Font Awesome Free category icon bubble (SS crown, S medal,
A shield-halved, B star, C certificate, D bolt, F ban). Title 14px 700 +
`[Difficulty]` in a lightened difficulty colour; 12px subline with Font
Awesome mode icon, artist and date; mod chips are bright semantic fills with
dark text; accuracy is 13px `l1`, pp is 17px `h1-soft`. No metric labels.
Failed play shows the muted F circle, dimmed title and a red `Failed` value.

### 1.7 Pagination is soft pills with a confident active page

Source:

- `resources/views/objects/_pagination_v2.blade.php`: Previous/Next quick
  controls plus page window (first page when useful, ±2 around current,
  ellipses, last page); disabled spans at edges; active page is a span.
- `pagination-v2.less`: 12px text, pill links, `h1` active background with
  `b5` text, `b4` quick buttons, disabled opacity 0.5.

Rendered reference: rounded Previous/Next controls and page numbers; the
current page is a solid accent pill; inactive numbers are quiet; disabled
controls are visibly dimmed.

**Nagoya implementation:** pill page buttons; active page `h1` fill with
`d6` text and a soft shadow; quick prev/next pills on `b2`; disabled buttons
drop to 40% opacity with a faint neutral fill; hover adds a translucent wash.
Compact variant shows `page N of M` between round icon buttons. All controls
are real buttons; page changes keep full and compact variants in sync.

### 1.8 Typography is rounded and compact

Source:

- `resources/css/variables.less`: default stack `Torus, Inter, "Helvetica
  Neue", Tahoma, Arial, CJK fallbacks, sans-serif`; Vietnamese fallback stack
  starts with `Quicksand`.
- Compact type scale: 12px `normal`, 14px `title-small`, 16px
  `title-small-3`, 18px `title-small-4`, 20px `large`, 24px `title`; large
  35px+ sizes are reserved for landing/marketing surfaces.
- `base.less`, `layout.less`: body font, resets and gutters.

Rendered reference: rounded geometric letters, lowercase section/title
labels, title-case small table headers, strong weight contrast (600–700)
instead of large sizes.

**Nagoya implementation:** self-hosted **Quicksand** variable (400–700,
Latin subset, SIL OFL 1.1) with rounded fallbacks. Body 14px/500; page title
21px/600; section and card titles 16px/700; navigation 14.5px/600; meta and
table headers 11.5–12px/600 in title case. No separate display face, no
monospace, no uppercase table headings, nothing below 11px at screen scale.

## 2. Why the reference feels coherent

1. **One input, complete room:** `--base-hue` feeds all roles, so header,
   body, rows and states always agree and theme switches never break
   contrast.
2. **Surface roles are numeric and reused:** page `b5`, rows `b4`, hover
   `b3`, card `b2`, header `d4`/`d3`. Components compose from the same
   ladder.
3. **Repeated component grammar:** flags + avatars + names in rankings;
   cover + status + difficulty dots in beatmap cards; grade + identity +
   right-aligned stats in scores; pills for pagination and status.
4. **Density with hierarchy:** 12–16px type, tight padding, bright primary
   metrics and muted secondary ones; borders are mostly absent.

## 3. What Nagoya does not copy

- No osu! logo, pink brand, Torus/Inter font files, FontAwesome icons,
  official rank SVGs, mode icons, cover images, backgrounds, BEM classes or
  pixel-identical layouts.
- No grade-count columns, rank-change arrows, beatmap play buttons or
  profile covers that Nagoya's API does not support.
- Original Nagoya circular wordmark badge; all interface, mode and grade
  category icons use **Font Awesome Free 6.7.2 Solid** (CC BY 4.0), the same
  icon family osu!web uses, attributed in `assets/FONT-AWESOME-LICENSE.txt`.
  No hand-drawn icon set is authored.

## 4. Assets and licensing

- **Cover art:** four public-domain / CC0 works from the Art Institute of
  Chicago (Monet *Water Lilies*, Monet *Arrival of the Normandy Train*,
  Hokusai *Under the Wave off Kanagawa*, Degas *Ballet at the Paris Opéra*),
  downloaded at 600px via the AIC IIIF endpoint and mapped to synthetic
  beatmapsets. Object IDs, image IDs and credits are in
  `web/prototype/assets/CREDITS.md`. These are authorized evaluation covers,
  not Nagoya user uploads.
- **Flags:** `lipis/flag-icons` (MIT), credits and license in
  `assets/img/flags/`.
- **Type:** Quicksand (SIL OFL 1.1), source and license in
  `assets/fonts/OFL-Quicksand.txt` and `assets/CREDITS.md`.
- **Font Awesome Free 6.7.2 Solid** (CC BY 4.0): interface, mode, account
  and grade-category icons; path data in `assets/js/icons.js`; license and
  attribution in `assets/FONT-AWESOME-LICENSE.txt`.
- **DiceBear Lorelei** avatars (CC0 1.0): six synthetic player avatars in
  `assets/img/avatars/`; each SVG carries embedded license metadata.
- **Original:** circular `nagoya` wordmark badge and all component
  CSS/JS/fixtures: AGPL-3.0-only.

## 5. Nagoya theme family

| Theme | Hue | Page `b6` | Panel `b5` | Row `b4` | Header `d4` | Tab bar `d3` | Accent `h1` |
|---|---:|---|---|---|---|---|---|
| home | 262 | `#1b191f` | `#25222a` | `#322d39` | `#322942` | `#3e3154` | `#a87ef1` |
| beatmaps | 202 | `#191d1f` | `#22272a` | `#2d3439` | `#293942` | `#314754` | `#7ec7f1` |
| rankings | 140 | `#191f1b` | `#222a25` | `#2d3931` | `#294231` | `#31543d` | `#7ef1a5` |
| community | 328 | `#1f191c` | `#2a2227` | `#392d33` | `#422936` | `#543143` | `#f17ebb` |
| help | 38 | `#1f1d19` | `#2a2722` | `#39342d` | `#423929` | `#544731` | `#f1c77e` |

Text tokens inherit the same hue (`c1 35% 98%`, `c2 28% 92%`, `l1 32% 84%`,
`l2 26% 76%`, `l3 22% 68%`, `f1 14% 72%`). Gameplay colours do not inherit;
they stay fixed across themes.

## 6. Implementation map

| Component | Files | Review build behaviour |
|---|---|---|
| Global navigation | `components.js` `navHtml()`, `icons.js` Font Awesome, `.nav-hero` | Cover-wash top band, circular wordmark badge, theme-switching links, account menu, mobile panel |
| Page header | `index.html` `.page-header`, `app.js` `renderThemeSwitch()`, CSS tokens | `d4`/`d3` compact block, lowercase title, Font Awesome layer icon, five-theme switcher, integrated component tabs |
| Section tabs | `components.js` `galleryTabsHtml()`, `sectionTabsHtml()`, `modeTabsHtml()` | Integrated header tabs + underline tabs with counts + borderless ruleset pills with Font Awesome mode icons; arrow-key roving focus |
| Beatmap card | `components.js` `beatmapCard()`, `.beatmap-card` | Four CC0 covers, blurred cover backdrop, title/artist/mapper hierarchy, status pill, mode, difficulty dots |
| Ranking row | `components.js` `rankingRows()`, `.ranking-table` | Flags, DiceBear avatars, rounded `b4` rows, sorted Performance emphasis, responsive column hiding |
| Score row | `components.js` `scoreRow()`, `gradeMedal()`, `.score-row` | CSS grade circles with Font Awesome icons, segmented band, mod chips, accuracy + pp, failed state |
| Pagination | `components.js` `paginationHtml()`, `app.js` `renderPagination()` | Pill controls, Font Awesome chevrons, accent active page, disabled states, full + compact sync |
| Shared tokens | `assets/css/app.css` `:root` / `[data-theme]` | Hue-derived surface, text and accent family; Quicksand `@font-face` |

## 7. Verification

- Chromium/Playwright at 1440×900: no console, page or request errors; all
  images loaded; Quicksand loaded.
- 35 assertions passing:
  - 27 core assertions: all five themes change hue and every sampled
    surface (body, content panel, header, ranking row, score stats); gallery
    tabs click/scroll; tabs click + arrow keys; ruleset tabs; account menu;
    pagination page/next/compact sync; mobile nav theme switching; no
    overflow at 1440, 1280, 1024, 768 or 390px; mobile ranking, cards and
    score rows fit.
  - 8 pinned-header assertions: fixed transparent 68px desktop header at
    rest; pins to 50px solid theme bar after 28px scroll with 38px badge and
    30px avatar; unpins to 68px on return to top; in-page targets clear the
    pinned bar (`scroll-padding-top: 68px`); mobile fixed 60px header pins to
    48px with 38px badge and 30px avatar; mobile panel opens under pinned
    bar; no overflow while pinned.
- Contrast checked across all five hue families for text, muted text, active
  tabs, score pp/accuracy, mod chips, status pills, grade text and difficulty
  dots.
- Impeccable detector on `web/prototype`: 0 findings.
- Screenshots: `web/prototype/screenshots/` — desktop and mobile captures
  for every section theme, plus hover, menu and pagination states
  (`themes/*-desktop.png`, `themes/beatmaps-mobile.png`,
  `themes/rankings-mobile.png`, `states/*.png`).
