# Nagoya component system — osu!web reference study and decisions

- **Status:** approved design system; production frontend implemented on
  the same frozen tokens and component shapes (see `DESIGN.md` §Production
  implementation and `web/README.md`).
- **Prototype:** `web/prototype/` — one static gallery page with synthetic
  fixtures, no backend calls; kept as the visual regression reference.
- **Reference source:** `https://github.com/ppy/osu-web`, local clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754`.
- **Rendered reference:** public pages `https://osu.ppy.sh/`,
  `/rankings/osu/performance` and `/beatmapsets` were inspected locally on
  2026-12-25 for visual comparison. Reference captures were kept outside the
  repository and are not redistributed.
- **Licence:** osu-web is AGPL-3.0-or-later; Nagoya is AGPL-3.0-only. No
  upstream source, stylesheet, image, icon, logo, font or asset is copied.
  Nagoya keeps its owner-supplied circular logo, Quicksand + Nunito
  typography, CSS grade medals with Font Awesome category icons, Font
  Awesome Free interface/mod icons and its own component styling. Font
  Awesome Free is used under its own CC BY 4.0 licence, not copied from
  osu-web.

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
`f1` text. Each theme also sets a saturation pair (`--surf-s`, `--d-s`) and
`--pinned-l` so the room stays distinct but balanced: home 16/30/36,
beatmaps 16/28/36, rankings 13/26/30, community 15/28/33, help 15/26/30
(surface saturation / dark-block saturation / pinned lightness). Because
every component uses these tokens, switching theme retints the nav wash,
page header, tab bar, content panel, beatmap cards, table rows, score rows
and pagination together, while `#f6d98a` accuracy keeps a fixed warm gold.
Screenshot evidence exists for all five themes.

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

**Nagoya implementation:** a full-width `.nav-hero` holds a crisp four-panel
cover collage (2 panels on phones) under layered horizontal/vertical theme
tints that fade into `b6` (with reserved height so the fixed header overlays
it); the heavy blur filter was removed for a sharper, intentional treatment.
The navigation is fixed to the top: at rest it is transparent, 68px tall,
with the owner-supplied `nagoya-logo.svg` (60px), lowercase links, 4px `h1`
active underline, Font Awesome Free magnifying-glass/bell icons, 38px
circular DiceBear Lorelei avatar and account menu. After 28px of scroll,
`initStickyHeader()` adds `.is-pinned`: height shrinks to 50px with 220ms
eased transitions, logo 60→40px, avatar 38→30px, buttons 38→32px, links
13.5px, and the bar becomes a solid theme-coloured strip
(`hsl(var(--hue) 50% var(--pinned-l) / 0.98)`) with a soft shadow and
`h1-soft` bottom edge; mobile shrinks 60→48px with logo 48→38px.
`scroll-padding-top` (68px desktop / 62px mobile) keeps in-page tab targets
below the pinned bar. Clicking a nav link switches the active section and
preview theme.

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
title row with Font Awesome `layer-group` icon, lowercase 21px Quicksand
`component gallery`, and a five-pill theme switch; below it, the integrated
component tab bar (navigation, page header, tabs, beatmap card, ranking row,
score row, pagination). Active tabs are `c1` 700 with a 4px `h1` bar;
inactive tabs are `l1` (theme-tinted); hover previews the bar. The content
panel is a separate `b5` rounded block 6px below. Duplicate section underline
and ruleset tab variants are demonstrated in the tabs section using soft,
borderless states.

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

**Nagoya implementation:** six public-domain cover artworks (four in the
navigation collage) are first-class left-hand 108px images (92px on phones);
a blurred, darkened copy fills the card behind a theme-tinted gradient. Text
uses a two-font hierarchy: 15.5px Quicksand 700 title → 12.5px Nunito 600
`by artist` → 11.5px Nunito 600 `mapped by mapper`. The head row pairs the
single-line-ellipsis title with the bright status pill; the foot row carries
ruleset icon chips on the left and up to eight sorted 6×12px difficulty dots
(with `+N`) on the right. Fixtures cover a long title, four rulesets, nine
difficulties and missing artwork (music-icon fallback panel). Hover/focus
lifts the card 2px, brightens the overlay, scales the cover 1.045 and shows
an `h1-soft` focus outline. No duplicate difficulty labels or metadata
table.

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

**Nagoya implementation:** fixed-layout table with
`border-spacing: 0 3px`, `6px 10px` cells and rounded `b4` rows; `b3` hover
and a click/Enter/Space selected state (`aria-selected`) tinting 12% toward
`h1` with `h1-soft` rank/username. The wrapper has no horizontal scroll —
nested scrolling is removed. Player cell: 21×16px MIT flag SVG, 26px
DiceBear Lorelei CC0 avatar, 13px 700 Quicksand username; columns `#rank`
(46px), player, accuracy (88px), play count (94px), ranked score (114px)
and performance (98px) with exactly aligned header/cell edges. Title-case
11.5px Nunito 700 headers, sorted Performance white with an inset `h1`
underline; top three ranks white 700, secondary numbers `l2`, performance
14px `c1` 700 tabular numerals with small `pp`. At ≤760px only rank, player
and performance remain. No grade-count columns or rank-change arrows because
Nagoya's API does not provide them.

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

**Nagoya implementation:** 58px row on a fixed grid
(`56px minmax(0,1fr) 132px 184px`) with three tonal sections: `b3` main,
`b2` mods and `b2` stats, so every result column aligns across rows
regardless of mod count. Grade is a 44px CSS colour circle with the letter
and a 19px Font Awesome category icon bubble (SS crown, S medal, A
shield-halved, B star, C certificate, D bolt, F ban). Title is 14px
Quicksand 700 + `[Difficulty]` in a lightened difficulty colour; 12px Nunito
subline carries Font Awesome ruleset icon, artist and date. The 132px mods
segment holds fixed 38×24px semantic tokens with Font Awesome glyph +
acronym (HD eye-slash, HR gem, DT forward-fast, HT hourglass-half, EZ
feather, NF shield-halved, FL lightbulb, AT play, RX face-smile; NM minus);
three fit, more collapse to two plus `+N`, empty shows `NM`. The 184px stats
segment uses a `66px 78px` grid: accuracy is fixed `#f6d98a` 13px and pp is
18px `h1-soft` 700, both right-aligned tabular numerals. No metric labels.
Failed play shows the muted F medal with coloured ring, dimmed title and a
red `Failed` value. At ≤760px mods stack under main; at ≤520px the date is
hidden.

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

**Nagoya implementation:** intentional two-face rounded pairing, both
self-hosted variable Latin subsets under SIL OFL 1.1: **Quicksand**
(400–700) for display, titles, navigation, interactive labels, player
names, score titles and tabular numbers; **Nunito** (400–800) for body copy,
descriptions, artists/mappers and table headings. Body 14px/500; page title
21px Quicksand 600; section title 16.5px Quicksand 700; card title 15.5px
Quicksand 700; score title 14px Quicksand 700; navigation 14.5px Quicksand
600; meta 11.5–12.5px Nunito 600; table headers 11.5px Nunito 700 in title
case; statistics use tabular numerals. No monospace, no uppercase table
headings, nothing below 10px at screen scale (compact status/mod labels).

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

- No osu! logo, pink brand, Torus/Inter font files, official rank SVGs,
  mode icons, cover images, backgrounds, BEM classes or pixel-identical
  layouts.
- No grade-count columns, rank-change arrows, beatmap play buttons or
  profile covers that Nagoya's API does not support.
- Brand mark is the owner-supplied `~/Downloads/nagoya.svg` (committed
  unchanged as `assets/img/nagoya-logo.svg` and used for the favicon too).
  All interface, ruleset, mod and grade-category icons use **Font Awesome
  Free 6.7.2 Solid** (CC BY 4.0), the same icon family osu!web uses,
  attributed in `assets/FONT-AWESOME-LICENSE.txt`. No hand-drawn icon set
  is authored or retained.

## 4. Assets and licensing

- **Cover art:** six public-domain / CC0 works from the Art Institute of
  Chicago (Monet *Water Lilies*, Monet *Arrival of the Normandy Train*,
  Hokusai *Under the Wave off Kanagawa*, Degas *Ballet at the Paris Opéra*,
  Degas *Yellow Dancers (In the Wings)*), with four used in the navigation
  collage and six mapped to synthetic beatmapsets, downloaded at 600px via
  the AIC IIIF endpoint. Object IDs, image IDs and credits are in
  `web/prototype/assets/CREDITS.md`. These are authorized evaluation covers,
  not Nagoya user uploads.
- **Flags:** `lipis/flag-icons` (MIT), credits and license in
  `assets/img/flags/`.
- **Type:** Quicksand and Nunito (SIL OFL 1.1 each), self-hosted Latin
  WOFF2 subsets; licenses in `assets/fonts/OFL-Quicksand.txt` and
  `assets/fonts/OFL-Nunito.txt`, provenance in `assets/CREDITS.md`.
- **Font Awesome Free 6.7.2 Solid** (CC BY 4.0): interface, ruleset,
  account, mod and grade-category icons; path data for 33 icons in
  `assets/js/icons.js`; license and attribution in
  `assets/FONT-AWESOME-LICENSE.txt`.
- **DiceBear Lorelei** avatars (CC0 1.0): six synthetic player avatars in
  `assets/img/avatars/`; each SVG carries embedded license metadata.
- **Brand and code:** owner-supplied `nagoya.svg` logo; all component
  CSS/JS/fixtures are original and AGPL-3.0-only.

## 5. Nagoya theme family

| Theme | Hue | Page `b6` | Panel `b5` | Row `b4` | Header `d4` | Tab bar `d3` | Accent `h1` |
|---|---:|---|---|---|---|---|---|
| home | 262 | `#18151e` | `#221e29` | `#2e2938` | `#312546` | `#3d2e56` | `#ae85f4` |
| beatmaps | 202 | `#151b1e` | `#1e2529` | `#293338` | `#273a45` | `#304755` | `#85ccf4` |
| rankings | 140 | `#161d18` | `#1f2822` | `#2a372e` | `#284331` | `#31543d` | `#85f4aa` |
| community | 328 | `#1d161a` | `#291e24` | `#382931` | `#452737` | `#553044` | `#f485c0` |
| help | 38 | `#1d1b16` | `#29251e` | `#383229` | `#433928` | `#544731` | `#f4cc85` |

Each theme sets its own `--surf-s`/`--d-s` saturation and pinned-header
lightness; the table shows the resulting default tokens. Text tokens inherit
the same hue (`c1 35% 98%`, `c2 28% 92%`, `l1 32% 84%`, `l2 26% 76%`,
`l3 22% 69%`, `f1 14% 76%`). Gameplay colours and accuracy gold do not
inherit; they stay fixed across themes.

## 6. Implementation map

| Component | Files | Review build behaviour |
|---|---|---|
| Global navigation | `components.js` `navHtml()`, `icons.js` Font Awesome, `.nav-hero` | Crisp four-panel cover collage + theme tint, owner-supplied logo image, pinned compact solid bar, theme-switching links, account menu, mobile panel |
| Page header | `index.html` `.page-header`, `app.js` `renderThemeSwitch()`, CSS tokens | `d4`/`d3` compact block, lowercase title, Font Awesome layer icon, five-theme switcher, integrated component tabs |
| Section tabs | `components.js` `galleryTabsHtml()`, `sectionTabsHtml()`, `modeTabsHtml()` | Integrated header tabs + underline tabs with Nunito counts + borderless ruleset pills with Font Awesome ruleset icons; arrow-key roving focus |
| Beatmap card | `components.js` `beatmapCard()`, `.beatmap-card` | Six CC0 covers incl. edge-case fixtures, cover bleed backdrop, title/status head, artist/mapper, ruleset chips, difficulty dots, focus state |
| Ranking row | `components.js` `rankingRows()`, `.ranking-table`, `.ranking-row` | Fixed layout, flags, DiceBear avatars, rounded `b4` rows, click/Enter/Space selection, sorted Performance emphasis, responsive column hiding, no nested scroll |
| Score row | `components.js` `scoreRow()`, `gradeMedal()`, `modChips()`, `.score-row` | CSS grade medals with Font Awesome category icons, fixed-column band, Font Awesome mod tokens, fixed accuracy/pp alignment, failed state |
| Pagination | `components.js` `paginationHtml()`, `app.js` `renderPagination()` | Pill controls, Font Awesome chevrons, accent active page, disabled states, full + compact sync |
| Shared tokens | `assets/css/app.css` `:root` / `[data-theme]` | Hue-derived surface, text and accent family; Quicksand + Nunito `@font-face`; per-theme saturation and pinned lightness |

## 7. Verification

- Chromium/Playwright at 1440×900 and 390×844: no console, page or request
  errors; all images (including the owner-supplied logo) loaded; Quicksand
  and Nunito loaded.
- 31 assertions passing:
  - 23 craftsmanship assertions: five-theme hue/surface switching; six
    beatmap cards incl. long-title truncation, four ruleset chips, eight dots
    + `+1`, missing-cover fallback and no row overflow; six ranking rows with
    click + Enter selection; four score rows with 2/1/3/0 mods; exact
    accuracy/pp alignment and fixed 132px mods segment; aligned ranking
    header/cell columns; no nested ranking scroll; mobile fit at 390px and no
    overflow at 1440, 1280, 1024, 768 or 390px.
  - 8 pinned-header assertions: fixed transparent 68px desktop header at
    rest with 60px logo; pins to 50px solid theme bar after 28px scroll with
    40px logo and 30px avatar; unpins to 68px on return to top; in-page
    targets clear the pinned bar (`scroll-padding-top: 68px`); mobile fixed
    60px header with 48px logo pins to 48px with 38px logo; mobile panel opens
    under pinned bar; no overflow while pinned.
- Contrast checked across all five hue families for text, muted text, active
  tabs, score pp/accuracy, mod tokens, status pills, grade text and
  difficulty dots.
- Impeccable detector on `web/prototype`: 0 findings.
- `npm run check` in `web/`: 0 errors, 0 warnings.
- Screenshots: `web/prototype/screenshots/` — desktop and mobile captures
  for every section theme, plus hover, selected-row, menu, pinned-header and
  pagination states (`themes/*-desktop.png`, `themes/beatmaps-mobile.png`,
  `themes/rankings-mobile.png`, `states/*.png`).
