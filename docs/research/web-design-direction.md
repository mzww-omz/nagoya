# Nagoya component system — osu!web source study and decisions

- **Status:** seven-component review build, awaiting owner approval.
- **Previous direction:** the "Beat Sheet" prototype was rejected in visual
  review and removed from this branch.
- **Prototype:** `web/prototype/` — one static component gallery page with
  synthetic fixtures and no backend connection.
- **Reference:** `https://github.com/ppy/osu-web`, local clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754`. Earlier information-architecture
  notes are in `docs/research/web-ui.md`.
- **Licence:** osu-web is AGPL-3.0-or-later; Nagoya is AGPL-3.0-only. This
  document records observations only. No upstream source, stylesheet, image,
  icon, logo, font or other asset is copied into Nagoya.

## 1. Source-level findings

### 1.1 One hue drives the whole page theme

Relevant source:

- `resources/views/master.blade.php` computes `$defaultHue =
  section_to_hue_map($currentSection)` and writes
  `--base-hue-default` and `--base-hue-override` onto `<body>`.
- `resources/css/layout.less` resolves `--base-hue` from the override/default
  pair and builds an HSL token namespace.
- `resources/css/colors.less` derives an entire surface and text ladder from
  that single hue: `h1`/`h2` highlights, `c1`/`c2` light content, `l1`–`l4`
  secondary accents, `d1`–`d6` dark surfaces and `f1` muted text, plus
  `b1`–`b6` neutral surfaces. Saturation and lightness are fixed; hue is the
  only variable.
- `section_to_hue_map()` in `app/helpers.php` assigns section hues: home 255,
  beatmaps 200, rankings 115, community/user/multiplayer 333, help 45, store
  20, admin 0. `resources/css/sections.less` repeats the mapping for menu
  accents.
- Components then consume semantic tokens instead of raw colours:
  `header-v4.less` uses `d5` for the title row and `d4` for the section bar;
  `osu-page.less` uses `b5` for generic page bodies and `d3` for ranking-info
  panels; `ranking-page-table.less` uses `b4` rows with `b3` hover;
  `beatmapset-panel.less` uses `b2` as the panel base and `b4`/`b3` on hover;
  `play-detail.less` layers `b3` and `b2` inside one score row.

Why it works: the current section is legible before a label is read, while
every surface and text token stays consistent across pages. Theme changes
remain safe because components reference named roles (`b4`, `c1`, `h1`)
rather than ad-hoc colours.

**Nagoya decision:** keep the single cascading token idea, but use our own
dark palette and five section accents (Home violet, Beatmaps azure, Rankings
jade, Community amber, Help rose). `--section` is set on the document root and
drives active nav underline, page-header tint/icon/border, tab underline,
sorted-column underline and active pagination. Gameplay colours are separate
tokens and do not follow the section accent.

### 1.2 Global navigation is task-grouped, with a compact account area

Relevant source:

- `resources/views/layout/_nav2.blade.php` renders the desktop bar: logo,
  task-group links with popups, a dedicated search circle, right-side utility
  actions and the user avatar. The current section adds
  `nav2__menu-link-bar` under the label.
- `resources/css/bem/nav2.less` defines a 90px bar shrinking to 50px when
  pinned, hover bars, 40px circular search button, and a user avatar sized
  70px → 40px via `avatar.less`.
- `resources/css/bem/nav-button.less` keeps utility icons as 10px-padded
  circular buttons with a translucent hover fill.
- `resources/views/layout/_header_user.blade.php` and
  `resources/views/layout/_popup_user.blade.php` attach account actions to
  the avatar.
- `resources/views/layout/header_mobile/nav.blade.php`,
  `resources/views/layout/_header_mobile.blade.php` and
  `resources/css/bem/navbar-mobile*.less` implement a separate mobile bar
  and collapsible menu rather than squeezing the desktop row.

Why it works: labels are grouped by what a player wants to do, the active
section is a thin bar rather than a large filled pill, search is one click,
and account actions stay at the right edge. Mobile uses a dedicated pattern.

**Nagoya decision:** a 50px shell bar with a simple N mark and `NAGOYA`
wordmark; links Home, Beatmaps, Rankings, Community, Help at 13px; active
link has a 2px section-colour underline and no pill fill. Right side holds a
compact search button (`/` hint), notification icon, procedural avatar user
menu, and a separate mobile panel below 960px. Unlike osu-web, review-build
links are explicitly non-navigating.

### 1.3 Page header is a two-part compact structure

Relevant source:

- `resources/views/layout/_page_header_v4.blade.php` and
  `resources/js/components/header-v4.tsx` render a header with a title row
  (icon + page title + optional appended content such as ruleset tabs) and a
  second bar row for section links.
- `resources/css/bem/header-v4.less` gives the title row the `d5` tinted
  surface, `d4` to the bar row, a 55px desktop title height, and a generic
  40px icon slot keyed by section (`home.svg`, `beatmapsets.svg`,
  `rankings.svg`, `profile.svg`, etc.).
- `resources/css/bem/header-nav-v4.less` makes section links 14px on desktop
  with a 5px rounded active/hover bar positioned at the bottom edge.
- `resources/css/bem/header-nav-mobile.less` collapses the same links into a
  select-style toggle with a dropdown menu.

Why it works: page identity, icon, optional controls and section navigation
are one compact block. The title is 24–32px, not a marketing hero, and the
section hue provides context without needing large artwork.

**Nagoya decision:** one 64px-minimum row on a section-tinted surface: 34px
icon tile, 20px title, 12.5px subtitle and right-aligned meta. No large
background image or art header. Theme switching in the gallery proves the
same token retints header, nav, tabs and pagination together.

### 1.4 Section tabs come in two clear densities

Relevant source:

- `resources/views/objects/_ruleset_selector.blade.php` renders four ruleset
  links with mode icons; `resources/js/components/playmode-tabs.tsx` is the
  React variant with counts and a default-mode marker.
- `resources/css/bem/game-mode.less` places these inline at the right of a
  header on desktop; `game-mode-link.less` uses 20px icon links where the
  active one is bold white and the rest are section highlight colour.
- `resources/css/bem/page-tabs.less` is a centred underline tab row with a
  5px active border and a 1px divider; `page-mode.less` / `page-mode-link.less`
  use a 5px stripe that scales in on hover/active.
- `resources/css/bem/sort.less` uses small text buttons with a background
  change for active sort/filter state.

Why it works: ruleset change is global and icon-led; section change is a
text underline; sort/filter is a quieter filled button. Each has a distinct
job and a distinct visual weight.

**Nagoya decision:** one "Section tabs" component family with two variants:
an underline tab row (13px, optional plain count, 2px section-colour
underline, left/right/Home/End keyboard support) and compact ruleset tabs
(12.5px, original line icons, surface-filled active state with section-tinted
icon). No pill tabs and no badge counters.

### 1.5 Beatmap card prioritises cover, title and difficulty at 100px height

Relevant source:

- `resources/js/beatmapset-panel/index.tsx` composes the panel: cover
  column, status badge, title, artist, mapper link, mode icon, difficulty
  dots, stats (hype, nominations, play count, favourites, date), and hover
  play button. Difficulty dots are coloured with `getDiffColour()`.
- `resources/js/utils/beatmap-helper.ts` defines `difficultyColourSpectrum`
  as a d3 linear scale over star ratings from 0.1 to 9, clamped, moving
  blue → cyan → green → yellow → orange → red → purple → dark.
- `resources/css/bem/beatmapset-panel.less` uses a 100px desktop panel
  (`beatmapset-panel-height` 120px for mobile/extra), a `b2` base, a `b4`
  info background that lightens on hover, a 90px play-width, and 10px cover
  radius. A 140px extra size exposes a stats grid.
- `resources/css/bem/beatmapsets.less` lays out two columns from the desktop
  breakpoint with 10px gutters and `b5` page background.
- `resources/css/bem/beatmapset-status.less` tints panel status by real
  status colours (ranked/lime, loved/pink, qualified/blue, pending/orange).

Why it works: the card is a compact machine for recognition — image, name,
mapper — with difficulty dots giving an immediate spread. Status and extra
stats stay secondary until hover/extra size.

**Nagoya decision:** Nagoya has no authorised cover-art contract, so we do
not invent album artwork. The card replaces the cover column with a 114px
metadata preview: mode icon, vertical difficulty dots using the value-based
difficulty spectrum, and star range. The body holds status dot + label,
BPM · length, title, artist/mapper and difficulty badges. It is still a
compact 112px-class card with the same recognition order and hover surface.
Status uses a coloured dot + text rather than a pill badge.

### 1.6 Ranking rows are a single aligned table with a focused sort column

Relevant source:

- `resources/views/rankings/index.blade.php` puts ruleset/type tabs in the
  header, country/sort controls above the table, and table/pagination inside
  an `osu-page--generic` block.
- `resources/views/rankings/global.blade.php` defines the actual columns:
  rank, optional rank change, player, accuracy, play count, ranked score,
  performance, and SS/S/A counts. It adds `--dimmed` to columns that are not
  the current sort and `--focused` to the active ranking metric.
- `resources/views/rankings/_main_column.blade.php` builds the player cell
  from country flag, optional team flag, avatar and username in one grid.
- `resources/css/bem/ranking-page-table.less` uses separate rows with a 3px
  spacing, `b4` row fill, `b3` hover, 6px cell padding, dimmed `f1` columns
  and centered numeric cells. `ranking-page-table-main.less` keeps the player
  cluster compact with a 300px max width.

Why it works: one table, right-aligned numbers, the sorted column at full
contrast and other columns receding. No per-row cards or vertical rules are
needed; hover and subtle row bands carry scan position.

**Nagoya decision:** a full-width table on a flat surface with 1px row rules,
a 2px section-colour underline on the sorted header, and non-sorted numbers
in secondary text. Rank is a quiet 12px tabular number; top three ranks only
brighten slightly (no podium badges). Player cell = 24px procedural avatar +
username + country code. Sorted performance column uses 600 weight while
other metrics use 500. Below 720px, accuracy, play count and ranked score
hide, leaving rank, player and performance.

### 1.7 Score rows layer grade, identity, mods and pp in one compact line

Relevant source:

- `resources/js/profile-page/play-detail.tsx` renders the grade at the left,
  beatmap title with artist inline, difficulty name, time, accuracy and
  weighted pp, mods, pp, and an optional menu. `play-detail-list.tsx` wraps
  lists for best/firsts/pinned/recent sections with counts and "show more".
- `resources/css/bem/play-detail.less` uses `--bg: b3` and `--bg-main: b2`,
  a 10px radius desktop row, 5px vertical padding, grade column 40px, mods
  block with `order: -1` and `bg-main`, accuracy in `yellow`, beatmap
  difficulty in `yellow-dark`, time in `f1`, and pp in `h1` with a
  clip-path arrow joining it to the row.
- `score-rank.less` maps grade strings to official rank SVGs.
- `mod.less` classifies mods into semantic colour groups (Automation blue,
  Conversion purple, DifficultyIncrease red, DifficultyReduction lime,
  Fun pink, System yellow) using `--type-bg-colour`,
  `--type-fg-colour` and `--type-extender-colour`.
- `colors.less` defines rank colours D→SS (`@colour-rank-d` … `@colour-rank-ss`)
  and `functions.less` defines hit-stat colours by judgement.

Why it works: a score row reads left to right as outcome → what was played →
how well → how much pp. Grade colour, mod categories and pp emphasis carry
meaning; the row itself is still a slim band.

**Nagoya decision:** a 32px typographic grade tile (not copied badge art),
beatmap title + `[Difficulty]` in the difficulty colour, a subline with mode
icon, star rating, 18px semantic mod chips and date, then accuracy and pp
metrics. Failed plays use a dashed F tile, dimmed title and a red `Failed`
label in the performance slot instead of a fake pp. Row surface is flat with
a 1px rule; hover uses surface 2.

### 1.8 Pagination is a compact page window with quick buttons

Relevant source:

- `resources/views/objects/_pagination_v2.blade.php` hides pagination for a
  single page. It renders Previous/Next quick controls plus a page window:
  first page when `current > 3`, opening ellipsis when `current > 4`, five
  pages around current (`current - 2` … `current + 2`), closing ellipsis and
  last page. Quick buttons are disabled spans at the edges; the active page
  is a non-link span.
- `resources/css/bem/pagination-v2.less` uses 12px text, 4px × 10px links,
  pill page buttons, active background `h1` with `b5` text, quick buttons on
  `b4`, and 0.5 opacity disabled state.

Why it works: the page-window logic is predictable, edge cases are explicit,
and the quick buttons are visually distinct from numbered pages.

**Nagoya decision:** keep the same window algorithm, but use 4px-radius page
buttons, surface-2 quick buttons with chevrons and Previous/Next labels
(hidden under 520px), and a section-tinted active page border/fill. Compact
variant uses prev/next icon buttons around `Page N of M`. All controls are
real buttons with disabled states and `aria-current="page"`.

### 1.9 Typography, spacing and surfaces

Relevant source:

- `resources/css/variables.less` sets the default font stack (Torus, Inter,
  Helvetica/Japanese fallbacks, sans-serif) and a compact type scale:
  `normal` 12px, `title-small` 14px, `title-small-2` 15px, `title-small-3`
  16px, `title-small-4` 18px, `large` 20px, `title` 24px; only marketing-like
  surfaces use 35px+.
- `resources/css/base.less` resets heading weights and link behaviour;
  `layout.less` sets the body font and page gutters (10px mobile, 50px
  desktop via `gutter-v2`).
- `osu-page.less` uses a fixed page width and `b5` generic body surface;
  `beatmapsets.less` uses `b5` page, `beatmapset-panel.less` `b2` cards,
  `ranking-page-table.less` `b4` rows, `play-detail.less` `b3`/`b2` rows.
  Surface hierarchy is therefore explicit and reusable.

Why it works: the information density comes from a small type scale and
consistent surface ladder, not from shrinking text below legibility or
removing hierarchy. 12–14px UI text is normal; headings stay under 32px on
working screens.

**Nagoya decision:** compact system UI sans stack (no decorative display or
monospace faces), 13px body, 12.5px controls, 11px minimum meta, 20px page
header title, 24px gallery heading. Tabular numerals for data. Four surface
steps with 1px borders and flat depth. All text is 11px or larger.

## 2. What makes the reference coherent

Four mechanisms recur across the files above:

1. **A single theme input with named roles.** `--base-hue` changes one
   value; components use `b*`, `c*`, `f*`, `d*`, `h*` roles. Section identity
   and surface hierarchy never fight because they are resolved in the same
   token layer.
2. **A numeric surface ladder.** Imported components pick a surface by role
   (`b5` page, `b4` row/toolbar, `b3` hover/secondary, `b2` card/panel,
   `b1` inset) instead of inventing one-off greys. This is why pages with
   different hues still read as one site.
3. **One row/card grammar repeated everywhere.** Player cluster (avatar +
   name + country) is shared by rankings, score rows and cards; grade sits
   at the leading edge of score rows; active state is a small bar or filled
   surface, not a new layout.
4. **Density with clear emphasis.** Small type (12–16px), tight padding
   (4–10px), right-aligned tabular numbers, dimmed secondary columns and one
   emphasised metric/sorted column. The user can scan many rows without
   losing hierarchy.

## 3. What Nagoya deliberately does not copy

- No osu! logo, pink brand hue, Torus/Inter font files, mode/grade SVGs,
  beatmap cover images, backgrounds, icon fonts or BEM class names.
- No rank-change arrows, SS/S/A count columns, beatmap play buttons, profile
  covers, medals, followers or chat; Nagoya's current API does not provide
  them.
- No artificial album artwork. The beatmap preview replaces cover art with
  mode, difficulty dots and star range derived from real fields.
- No large art header. The page header is a compact tinted row.
- No unicode glyph icons in the new build; all interface icons are original
  inline line SVGs.

## 4. Nagoya component system (review build)

Tokens live in `web/prototype/assets/css/app.css`; component renderers in
`assets/js/components.js`; fixtures in `assets/js/fixtures.js`.

### Surfaces and type

- Page `#0f1218`; shell `#12161d`; surface 1–4 `#171b22`, `#1e232c`,
  `#262c37`, `#2f3643`; border `#29303b` / `#3a4352`; text `#e6eaf0` /
  `#aab4c3` / `#8b96a8`.
- Section accents: Home `#9488e0`, Beatmaps `#5b9fe0`, Rankings `#5cba8a`,
  Community `#d9a05b`, Help `#d98492`.
- Gameplay: difficulty spectrum `#6ba7e8`, `#62c1c9`, `#7fca86`, `#dfc35f`,
  `#e38a62`, `#de7784`, `#ad86dd`; grades SS gold `#e9c46a`, S cyan
  `#5ec8d8`, A green `#7ac77a`, B yellow `#e6c15a`, C orange `#e08b5a`, D red
  `#d96b6b`, F gray `#9aa4b5`; mods increase `#e38a62`, reduce `#7fca86`,
  auto `#6ba7e8`, other `#ad86dd`; status Ranked green `#7fca86`, Loved rose
  `#d98492`, Qualified blue `#6ba7e8`, Pending amber `#d9a05b`, WIP violet
  `#ad86dd`.
- Radii: 4px tags/chips/pagination, 6px cards/menus/grade tiles, 8px stages.
  Only the account dropdown has a shadow. No gradients, waveforms, decorative
  numbering, monospace fonts, oversized headlines or marketing copy.

### Seven components implemented

| Component | Source-informed decision | Implementation |
|---|---|---|
| Global navigation | Task links + active bar + search + account + separate mobile menu (`_nav2.blade.php`, `nav2.less`, `navbar-mobile.less`) | `navHtml()` in `components.js`; desktop 50px bar, mobile panel below 960px; user menu |
| Page header | Two-row header reduced to one compact row with section icon/title/subtitle/meta (`_page_header_v4.blade.php`, `header-v4.less`) | `pageHeaderHtml()` + theme switch; five section themes update the whole page token |
| Section tabs | Underline page tabs + compact icon-led ruleset links (`page-tabs.less`, `_ruleset_selector.blade.php`, `playmode-tabs.tsx`) | `sectionTabsHtml()` / `modeTabsHtml()`; click + arrow-key roving focus |
| Beatmap card | Cover-led 100px panel and colored difficulty dots (`beatmapset-panel/index.tsx`, `beatmapset-panel.less`, `beatmap-helper.ts`) | `beatmapCard()`; metadata preview + difficulty dots/badges, status dot, BPM/length, two synthetic cards |
| Ranking row | Dense table with dimmed non-sorted columns and player cluster (`rankings/global.blade.php`, `ranking-page-table.less`, `_main_column.blade.php`) | `rankingRows()`; six rows, sorted performance column, responsive column hiding |
| Score row | Grade → beatmap/difficulty/mods → accuracy/pp (`play-detail.tsx`, `play-detail.less`, `mod.less`) | `scoreRow()`; four rows including failed play; semantic grade/mod/difficulty colors |
| Pagination | Previous/next quick controls + ±2 page window + ellipses (`_pagination_v2.blade.php`, `pagination-v2.less`) | `paginationHtml()`; full and compact variants, interactive, disabled edges |

## 5. Verification

- Chromium/Playwright at 1440×900, 1280, 1024, 768 and 390×844: no console or
  page errors, no page-level horizontal overflow.
- 25 interaction/layout assertions pass: theme switch updates root token,
  page header and active nav item; tab click/arrow keys; ruleset tabs; account
  menu open/Escape; pagination page/next/compact sync; mobile nav; mobile
  ranking table fits without horizontal scrolling.
- Contrast checked for text, section accents, difficulty, grade, mod and
  status colors on the actual dark surfaces (all functional text ≥4.5:1).
- Impeccable detector on `web/prototype`: only the intentional
  `cramped-padding` warning on flush table/list stages remains (edge-to-edge
  rows inside a bordered panel are deliberate); no typography, color or
  anti-pattern findings remain.
- Screenshots: `web/prototype/screenshots/` (desktop, mobile, and interaction
  states).
