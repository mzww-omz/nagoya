---
name: Nagoya UI — osu!web-informed component system
description: A friendly, theme-inheriting rhythm-game community UI built around one section hue and rounded Quicksand typography.
colors:
  page-ground: "#191d1f"
  surface-panel: "#22272a"
  surface-row: "#2d3439"
  surface-control: "#394247"
  surface-card: "#434f56"
  theme-header: "#293942"
  theme-tabbar: "#314754"
  accent: "#7ec7f1"
  accent-soft: "#bee3f9"
  text-primary: "#f8fafc"
  text-secondary: "#e5ecf0"
  text-light: "#c9dae3"
  text-muted: "#b2c6d2"
  text-faint: "#9bb2bf"
  status-ranked: "#9ee65a"
  status-loved: "#ff8fc4"
  status-qualified: "#66d3ff"
  status-pending: "#ffb45e"
  grade-ss: "#f2c94c"
  grade-s: "#53cfdf"
  grade-a: "#8bd36f"
  grade-b: "#e8c455"
  grade-c: "#ee9862"
  grade-d: "#e7737c"
  grade-f: "#8b96a8"
typography:
  page-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "21px"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "-0.01em"
  brand-wordmark:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "24px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-0.02em"
  section-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 700
    lineHeight: 1.3
  body:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 500
    lineHeight: 1.5
  navigation:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "14.5px"
    fontWeight: 600
    lineHeight: 1.2
  meta:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "11.5px"
    fontWeight: 600
    lineHeight: 1.3
rounded:
  sm: "6px"
  md: "8px"
  lg: "10px"
  pill: "999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "22px"
  xxl: "30px"
components:
  global-navigation:
    backgroundColor: "transparent"
    textColor: "{colors.text-primary}"
    height: "64px"
  page-header:
    backgroundColor: "{colors.theme-header}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.lg}"
  header-tab-active:
    backgroundColor: "transparent"
    textColor: "{colors.text-primary}"
    padding: "11px 0 12px"
  beatmap-card:
    backgroundColor: "{colors.surface-card}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.lg}"
    height: "106px"
  ranking-row:
    backgroundColor: "{colors.surface-row}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.md}"
    padding: "9px 12px"
  score-row:
    backgroundColor: "{colors.surface-control}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.lg}"
    height: "62px"
  pagination-active:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.page-ground}"
    rounded: "{rounded.pill}"
    size: "34px"
---

# Design System: Nagoya UI

> **Status:** seven-component review build, awaiting visual approval. No
> homepage, backend integration or production page migration.

## Overview

**Creative North Star: "The Same Club, Different Room"**

Nagoya's UI follows osu!web's operating model closely because community
members already know it: a global task bar over a full-width atmospheric wash,
a compact theme-tinted page header with integrated section tabs, tinted
content blocks, cover-led beatmap cards, dense rounded ranking rows, compact
played-score bands and soft pagination. Nagoya's own identity comes from its
circular `nagoya` wordmark badge, Quicksand typography, CSS grade circles
with Font Awesome category icons, Font Awesome Free interface icons (the
same icon family osu!web uses) and DiceBear Lorelei player avatars.

The key system decision is **full theme inheritance**. Each section supplies a
single hue; every surface, text tint, header block, hover state, active
indicator and control is derived from that hue using the same HSL roles. The
page is never a neutral near-black shell with one coloured accent. Switching
from beatmaps (202) to rankings (140) or community (328) changes the whole
room while gameplay colours stay fixed and meaningful.

**Key Characteristics:**
- One `--hue` per section drives the complete surface and text family.
- Layered tinted HSL surfaces `b6`–`b1` and stronger header tints `d4`/`d3`.
- Friendly rounded Quicksand typography, 11.5–24px, with no uppercase table
  headers and no monospace decoration.
- Large, crisp authorized cover art with blurred cover bleed behind card text.
- Gameplay colours reserved for status, difficulty, grade and mods.
- Soft 6–10px radii, pill controls, shadow only on floating layers and menus.

## Colors

All neutrals are generated from `--hue`. The default Beatmaps theme (202)
values are shown in the token frontmatter; Home is 262, Rankings 140,
Community 328 and Help 38.

### Primary
- **Section Accent (`h1`)** (`hsl(var(--hue) 80% 72%)`, default `#7ec7f1`):
  active underlines, active page pill, grade-free gameplay accents and focus
  outlines.
- **Soft Accent (`h1-soft`)** (`hsl(var(--hue) 82% 86%)`, default `#bee3f9`):
  pp values and active ruleset icons on dark surfaces, where the stronger
  accent would lose contrast.

### Secondary — section hue family
Each theme derives the same family from its own hue:
`b6 12% 11%` page, `b5 11% 15%` content panel, `b4 11% 20%` rows,
`b3 11% 25%` hover/score band, `b2 12% 30%` card/score right segment,
`b1 12% 38%` quick hover; `d4 24% 21%` page header, `d3 26% 26%` tab bar.
Text also inherits the hue: `c1 35% 98%`, `c2 28% 92%`, `l1 32% 84%`,
`l2 26% 76%`, `l3 22% 68%`, `f1 14% 72%`.

### Gameplay
- **Beatmap status:** Ranked `#9ee65a`, Loved `#ff8fc4`, Qualified `#66d3ff`,
  Pending `#ffb45e`, WIP `#b79cf2`, Graveyard `#9aa4b5`; dark text sits on a
  bright pill, as in osu!web status/rank tokens.
- **Difficulty spectrum:** `#5a9ff0`, `#56c8e6`, `#7fd873`, `#e7cf62`,
  `#f09a67`, `#e87588`, `#b77dd6`. Used for beatmap dots and score difficulty
  text; text is mixed 50% toward white for contrast on dark surfaces.
- **Grades:** SS gold `#f2c94c`, S cyan `#53cfdf`, A green `#8bd36f`,
  B yellow `#e8c455`, C orange `#ee9862`, D coral `#e7737c`, F gray
  `#8b96a8`.
- **Mods:** increase `#f29a6a`, reduce `#8bd36f`, automation `#66c8ee`,
  other `#b79cf2`; chips use the colour as fill with dark text.

**The Full-Inheritance Rule.** A theme changes surfaces, text tints,
interactive backgrounds and accents together. Never leave components on one
shared neutral grey while only swapping the accent.

**The Gameplay-Only Rule.** Status, difficulty, grade and mod colours never
stand in for section decoration.

## Typography

**Display / Body / Label Font:** **Quicksand** (variable 400–700), self-hosted
from the Latin WOFF2 subset, licensed under SIL OFL 1.1
(`assets/fonts/OFL-Quicksand.txt`). Fallbacks: `ui-rounded`,
`SF Pro Rounded`, `Segoe UI`, system-ui, sans-serif. No second family and no
monospace.

**Character:** rounded geometric terminals and open counters give the
interface the friendly game-community voice of osu!web's Torus stack while
staying independently licensed. Quicksand also appears in osu!web's locale
font stack as its Vietnamese fallback.

### Hierarchy
- **Brand wordmark** (700, 24px, -0.02em): lowercase `nagoya`.
- **Page title** (600, 21px, 1.2): lowercase `component gallery`.
- **Section / card title** (700, 15–16px): lowercase section names, beatmap
  titles.
- **Navigation / tabs** (600–700, 14–14.5px): lowercase task labels.
- **Body** (500–600, 13–14px): artist, mapper, notes and supporting copy.
- **Meta** (600, 11.5px): table headings, counts, dates and tags. Table
  headings use title case (`Accuracy`, `Play count`, `Ranked score`,
  `Performance`), never uppercase.

**The No-Costume Rule.** No monospace, no uppercase table headers, no
letterspaced micro-labels except mandatory compact status pills.

## Layout

The page is one centred 1160px frame with 20px gutters (14px on phones).

- **Top hero:** full-width band with four cover artworks blurred, theme-tinted
  and faded into `b6`; 64px navigation sits transparent over it; the page
  header overlaps the band bottom by 22px.
- **Page header:** two rows — 58px title row (icon, title, theme switch) and
  46px integrated tab bar — sharing a 10px-rounded `d4`/`d3` block.
- **Content panel:** separate 10px-rounded `b5` block 6px below the header;
  five sections separated by 24px of space and a faint hue-tinted hairline.
- **Beatmap cards:** two-column grid on desktop, single column below 960px;
  `106px` cover + flexible text, `10px` radius, `10px` gap.
- **Ranking table:** full-width, separate rows with `4px` vertical spacing,
  no grid borders; three secondary columns drop below 760px.
- **Score list:** `6px` gap; each row is a 62px three-part band (grade/main +
  mods + stats), restacking below 760px.
- **Tabs and pagination:** sit in `b4` rounded specimen panels.

## Elevation & Depth

Flat surfaces at rest; depth comes from the hue-tinted surface ladder,
cover-image bleed behind beatmap text, and soft elliptical shadows only on
true floating layers. Cards lift by 1px on hover; menu uses a soft shadow.

### Shadow Vocabulary
- **Page header** (`0 10px 26px hsl(var(--hue) 30% 4% / 0.24)`): separation
  from the hero wash.
- **Menu** (`0 12px 28px hsl(var(--hue) 30% 4% / 0.38)`): account dropdown.
- **Beatmap card hover** (`0 8px 18px hsl(var(--hue) 30% 4% / 0.28)`): 1px
  lift with cover zoom.

## Shapes

Soft and rounded: 6px for small tokens, 8px for ranking rows and row ends,
10px for cards, score rows, page header/panel and the overlay specimen, and
999px for pills (status, mods, pagination, ruleset tabs). Avatars are full
circles; flags are 2.5px-rounded rectangles. No visible card borders; shape
and tonal contrast do the separation.

## Components

### Global navigation
Fixed to the top. At rest it is a transparent 68px row on the cover wash:
circular `nagoya` wordmark badge (58px); lowercase links home, beatmaps,
rankings, community, help at 14.5px 600; active link white with a 4px `h1`
rounded underline; Font Awesome Free magnifying-glass and bell icon buttons;
38px circular DiceBear avatar with a dropdown menu; mobile panel below 960px.
After 28px of scroll it pins as a simplified 50px solid section-coloured bar
(theme-specific `--pinned-l` for contrast, `h1-soft` bottom edge, soft
shadow): badge 58→38px, avatar 38→30px, buttons 38→32px, links 13.5px and
active underline 4px from the bottom. Mobile shrinks 60→48px with a 34px
badge. Clicking a link switches the active section and theme (specimen
links). No hand-drawn icon set is used.

### Page header
`d4` title row with a 26px Font Awesome `layer-group` icon, lowercase 21px
title and a theme switch of five hue pills (labels hide on small screens,
dots remain with accessible names). `d3` tab bar integrates the seven
component anchors: navigation, page header, tabs, beatmap card, ranking row,
score row, pagination. Active tab is white 700 with a 4px `h1` bar; inactive
tabs are `l1` (theme-tinted); hover previews the underline.

### Section tabs
- **Header tabs:** integrated navigation above.
- **Underline tabs:** 13px labels with plain numeric counts, 4px rounded
  `h1` underline, b4 panel.
- **Ruleset tabs:** borderless soft pills; active uses a translucent light
  wash and `h1-soft` icon, inactive `l2`; hover soft wash. No outlined
  segmented control.

### Beatmap card
106px-tall rounded card: crisp 106px cover artwork on the left; blurred,
darkened copy of the same cover behind the text with a theme-tinted gradient
overlay. Body: 16px 700 title, 13px 600 `by artist`, 12px 500
`mapped by mapper`; bottom row has bright status pill, mode icon and 6×12px
difficulty dots coloured by star rating. No duplicate star labels or extra
metadata. Hover brightens overlay and scales cover.

### Ranking row
Separate `b4` rows with 8px radius and 4px gaps; hover `b3`. Player cell:
21×16 flag, 26px round avatar, 13px 700 username. Columns: `#rank`, player,
accuracy, play count, ranked score, performance. Headers are 11.5px title
case in `l2`; the sorted Performance header is white 700. Secondary numbers
`l2`; performance `c1` 700 with small `pp`. Mobile keeps rank, player and
performance only.

### Score row
62px rounded segmented band: 44px CSS grade circle using the grade colour
and letter, with a small Font Awesome category icon bubble (SS crown,
S medal, A shield-halved, B star, C certificate, D bolt, F ban); 14px title
+ `[Difficulty]` in lightened difficulty colour, 12px subline with Font
Awesome mode icon, artist and date; mods as bright semantic chips with dark
text; right `b2` block with 13px accuracy (`l1`) and 17px `h1-soft` pp. No
metric labels. Failed row uses a dashed muted F, dimmed title and a red
`Failed` result.

### Pagination
Pill page buttons; active page filled with `h1` and dark `d6` text; quick
prev/next pills on `b2`; disabled at 40% opacity with a faint neutral fill;
hover adds a soft light wash. Compact variant shows `page N of M` between
round icon buttons.

## Do's and Don'ts

### Do:
- **Do** use Font Awesome Free (CC BY 4.0) for interface, mode and category
  icons, with recorded attribution.
- **Do** derive every surface, text tint and interactive background from the
  section hue.
- **Do** use Quicksand consistently at 500–700 weights and 11.5px or larger.
- **Do** lead beatmap cards with authorized cover artwork and keep metadata
  hierarchy title → artist → mapper.
- **Do** use flags, avatars, status pills, difficulty dots and CSS grade
  circles with Font Awesome icons as meaningful gameplay indicators.
- **Do** keep rows soft, individually spaced and free of visible grid borders.
- **Do** credit every external asset and keep synthetic fixtures labelled.

### Don't:
- **Don't** leave components on a shared near-black neutral grey across
  section themes.
- **Don't** add decorative waveforms, numbering, artificial album artwork,
  invented mascots or unrelated visual philosophies.
- **Don't** use uppercase table headers, monospace decoration, enterprise
  outlined controls or excessive labels.
- **Don't** duplicate difficulty information in beatmap cards or show raw
  stat labels inside every score row.
- **Don't** imitate osu!web's logo, pink brand, fonts, rank SVGs, cover
  images or exact interface; Nagoya keeps its own circular wordmark,
  Quicksand, grade indicators and layout details.
- **Don't** draw custom interface or mode icons by hand; use Font Awesome
  Free (CC BY 4.0) and established asset libraries with recorded licenses.
- **Don't** proceed to homepage or full-site implementation before approval.
