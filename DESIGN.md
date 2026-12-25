---
name: Nagoya UI — osu!web-informed component system
description: A friendly, theme-inheriting rhythm-game community UI built around one section hue, rounded Quicksand/Nunito typography and external Font Awesome Free icons.
colors:
  page-ground: "#151b1e"
  surface-panel: "#1e2529"
  surface-row: "#293338"
  surface-control: "#36424a"
  surface-card: "#42525c"
  surface-quick: "#566a76"
  theme-header: "#273a45"
  theme-tabbar: "#304755"
  accent: "#85ccf4"
  accent-soft: "#c6e7fb"
  text-primary: "#f8fafc"
  text-secondary: "#e5ecf0"
  text-light: "#c9dae3"
  text-muted: "#b2c6d2"
  text-faint: "#9fb5c1"
  stat-accuracy: "#f6d98a"
  status-ranked: "#a7ec5c"
  status-loved: "#ff86c8"
  status-qualified: "#67d5ff"
  status-pending: "#ffb45e"
  grade-ss: "#f6c84f"
  grade-s: "#4dd4e8"
  grade-a: "#7fdd6a"
  grade-b: "#f2cf52"
  grade-c: "#f79a5e"
  grade-d: "#f2727e"
  grade-f: "#95a1b5"
typography:
  page-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "21px"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "-0.018em"
  section-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "16.5px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.018em"
  beatmap-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "15.5px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.018em"
  score-title:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 700
    lineHeight: 1.28
    letterSpacing: "-0.012em"
  navigation:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "14.5px"
    fontWeight: 600
    lineHeight: 1.2
  body:
    fontFamily: "Nunito, Quicksand, ui-rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 500
    lineHeight: 1.5
  meta:
    fontFamily: "Nunito, Quicksand, ui-rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 600
    lineHeight: 1.35
  table-heading:
    fontFamily: "Nunito, Quicksand, ui-rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "11.5px"
    fontWeight: 700
    lineHeight: 1.3
  numeric:
    fontFamily: "Quicksand, ui-rounded, SF Pro Rounded, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 700
    lineHeight: 1.2
    fontFeature: "tnum"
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
    height: "68px"
    pinnedHeight: "50px"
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
    height: "108px"
  ranking-row:
    backgroundColor: "{colors.surface-row}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.md}"
    padding: "6px 10px"
  score-row:
    backgroundColor: "{colors.surface-control}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.lg}"
    height: "58px"
  pagination-active:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.page-ground}"
    rounded: "{rounded.pill}"
    size: "34px"
---

# Design System: Nagoya UI

> **Status:** Accepted design system. The component gallery remains the
> visual source of truth; the production SvelteKit frontend implements every
> page from the same frozen tokens and component shapes (see Production
> implementation below).

## Overview

**Creative North Star: "The Same Club, Different Room"**

Nagoya's UI follows osu!web's operating model closely because community
members already know it: a global task bar over a full-width artwork wash, a
compact theme-tinted page header with integrated section tabs, tinted
content blocks, cover-led beatmap cards, dense rounded ranking rows, compact
played-score bands and soft pagination. Nagoya's own identity comes from the
owner-supplied circular `nagoya` logo (`assets/img/nagoya-logo.svg`), a
Quicksand + Nunito type pairing, CSS grade circles with Font Awesome
category icons, Font Awesome Free interface icons (the same icon family
osu!web uses) and DiceBear Lorelei player avatars.

The key system decision is **full theme inheritance**. Each section supplies a
single hue; every surface, text tint, header block, hover state, active
indicator and control is derived from that hue using the same HSL roles. The
page is never a neutral near-black shell with one coloured accent. Switching
from beatmaps (202) to rankings (140) or community (328) changes the whole
room while gameplay colours stay fixed and meaningful.

**Key Characteristics:**
- One `--hue` per section drives the complete surface and text family.
- Layered tinted HSL surfaces `b6`–`b1` and stronger header tints `d4`/`d3`,
  with per-theme saturation and pinned-header lightness.
- Intentional rounded pairing: Quicksand for display, titles, navigation,
  interactive labels and tabular figures; Nunito for body, metadata and
  table headings.
- Crisp authorized cover art with a darkened cover bleed behind card text and
  a four-panel collage wash in the navigation hero (no heavy blur).
- Gameplay colours reserved for status, difficulty, grade, mods and accuracy.
- Soft 6–10px radii, pill controls, shadow only on floating layers and hover.

## Colors

All neutrals are generated from `--hue`. The default Beatmaps theme (202)
values are shown in the token frontmatter; Home is 262, Rankings 140,
Community 328 and Help 38.

### Primary
- **Section Accent (`h1`)** (`hsl(var(--hue) 84% 74%)`, default `#85ccf4`):
  active underlines, active page pill, focus outlines and themed highlights.
- **Soft Accent (`h1-soft`)** (`hsl(var(--hue) 86% 88%)`, default `#c6e7fb`):
  pp values, selected ranking labels, active ruleset icons and pinned-header
  edge/underline, where the stronger accent would lose contrast.

### Secondary — section hue family
Each theme derives the same ladder from its own hue and saturation:
`b6 10%` page, `b5 14%` content panel, `b4 19%` rows, `b3 25%` hover/score
band, `b2 31%` card/score right segment, `b1 40%` quick hover; `d4 21%`
page header, `d3 26%` tab bar, with `d6`–`d1` at 10/14/21/26/32/39%.
`--surf-s` is 16% for home/beatmaps, 13% rankings, 15% community/help;
`--d-s` is 30% home, 28% beatmaps/community, 26% rankings/help.
Text also inherits the hue: `c1 35% 98%`, `c2 28% 92%`, `l1 32% 84%`,
`l2 26% 76%`, `l3 22% 69%`, `f1 14% 76%`.

### Gameplay
- **Beatmap status:** Ranked `#a7ec5c`, Loved `#ff86c8`, Qualified `#67d5ff`,
  Pending `#ffb45e`, WIP `#b79cf2`, Graveyard `#9aa4b5`; dark text sits on a
  bright pill, as in osu!web status/rank tokens.
- **Difficulty spectrum:** `#4f9cf5`, `#4fd0ee`, `#7edc6b`, `#ecd257`,
  `#f79b5f`, `#ee788d`, `#b97fe0`. Used for beatmap dots and score difficulty
  text; text is mixed 50% toward white for contrast on dark surfaces.
- **Grades:** SS gold `#f6c84f`, S cyan `#4dd4e8`, A green `#7fdd6a`,
  B yellow `#f2cf52`, C orange `#f79a5e`, D coral `#f2727e`, F gray
  `#95a1b5`.
- **Mods:** increase `#f29a6a`, reduce `#8bd36f`, automation `#66c8ee`,
  other `#b79cf2`; tokens use the colour as fill with dark hue-tinted text.
- **Accuracy:** fixed warm gold `#f6d98a` across all themes, distinct from
  the theme-derived pp accent.

**The Full-Inheritance Rule.** A theme changes surfaces, text tints,
interactive backgrounds and accents together. Never leave components on one
shared neutral grey while only swapping the accent.

**The Gameplay-Only Rule.** Status, difficulty, grade, mod and accuracy
colours never stand in for section decoration.

## Typography

**Display:** **Quicksand** (variable 400–700), self-hosted Latin WOFF2
subset, SIL OFL 1.1 (`assets/fonts/OFL-Quicksand.txt`). Carries brand,
page/section/card titles, navigation, tabs, interactive labels, player names,
ranking numbers, score titles and tabular statistics.

**Body / Meta:** **Nunito** (variable 400–800), self-hosted Latin WOFF2
subset, SIL OFL 1.1 (`assets/fonts/OFL-Nunito.txt`). Carries body copy,
descriptions, artist/mapper lines, table headings and secondary metadata.
Its rounded humanist letterforms complement Quicksand's geometric display
voice instead of repeating it everywhere.

Fallbacks: `ui-rounded`, `SF Pro Rounded`, `Segoe UI`, system-ui,
sans-serif. No monospace.

### Hierarchy
- **Logo wordmark** (owner SVG, white badge): circular `nagoya` mark in the
  navigation and favicon.
- **Page title** (Quicksand 600, 21px, -0.018em, 1.2): lowercase
  `component gallery`.
- **Section title** (Quicksand 700, 16.5px, -0.018em, 1.25): lowercase
  section names.
- **Beatmap title** (Quicksand 700, 15.5px, -0.018em): single-line ellipsis
  at the head of the card.
- **Score title** (Quicksand 700, 14px, -0.012em) with `[Difficulty]` in
  lightened difficulty colour.
- **Navigation / tabs** (Quicksand 600–700, 14–14.5px): lowercase task labels.
- **Player identity / numbers / pp** (Quicksand 600–700): names 13px, pp
  18px, tabular numerals via `font-variant-numeric: tabular-nums`.
- **Body / metadata** (Nunito 500–600, 12–14px): descriptions, artist,
  mapper, dates.
- **Table headings / counts** (Nunito 700, 11.5px): title case (`Accuracy`,
  `Play count`, `Ranked score`, `Performance`), never uppercase.

**The No-Costume Rule.** No monospace, no uppercase table headers, no
letterspaced micro-labels except mandatory compact status pills.

## Layout

The page is one centred 1160px frame with 20px gutters (14px on phones).

- **Top hero:** full-width 122px band with a crisp four-panel cover collage
  (2 panels on phones) under a layered theme tint that fades into `b6`; the
  fixed navigation sits transparent over it; the page header overlaps the
  band bottom by 22px (104px hero / -18px overlap on mobile).
- **Page header:** two rows — 58px title row (icon, title, theme switch) and
  46px integrated tab bar — sharing a 10px-rounded `d4`/`d3` block.
- **Content panel:** separate 10px-rounded `b5` block 6px below the header;
  sections separated by 24px of space and a faint hue-tinted hairline.
- **Beatmap cards:** two-column grid on desktop (>960px), single column at
  ≤960px; `108px` cover + flexible body, `10px` radius, `12px` gap.
- **Ranking table:** full-width fixed-layout table, separate rows with `3px`
  vertical spacing, no grid borders, no horizontal wrapper scroll; three
  secondary columns drop at ≤760px.
- **Score list:** `6px` gap; each row is a fixed-column 58px band
  (`56px minmax(0,1fr) 132px 184px`), restacking to two lines at ≤760px
  (`52px minmax(0,1fr) 152px`) and compacting at ≤520px
  (`46px minmax(0,1fr) 140px`).
- **Tabs and pagination:** sit in `b4` rounded specimen panels.

## Elevation & Depth

Flat surfaces at rest; depth comes from the hue-tinted surface ladder,
cover-image bleed behind beatmap text and a floating-page-header shadow.
Cards lift 2px on hover/focus; the account menu and mobile panel use a soft
shadow. The navigation is transparent at rest and becomes a solid theme bar
when pinned.

### Shadow Vocabulary
- **Page header** (`0 10px 26px hsl(var(--hue) 30% 4% / 0.24)`): separation
  from the cover wash.
- **Menu** (`0 12px 28px hsl(var(--hue) 32% 4% / 0.38)`): dropdown/mobile
  panel.
- **Beatmap card hover** (`0 10px 22px hsl(var(--hue) 35% 4% / 0.32)`): 2px
  lift with cover zoom.
- **Pinned header** (`0 3px 14px hsl(var(--hue) 30% 4% / 0.3)`): compact
  solid bar.

## Shapes

Soft and rounded: 6px for small tokens, 8px for ranking rows, mod tokens and
row ends, 10px for cards, score rows, page header/panel and overlays, and
999px for pills (status, pagination, ruleset tabs). Avatars are full circles;
flags are 2.5px-rounded rectangles. Difficulty dots are 6×12px pills. No
visible card borders; shape and tonal contrast do the separation.

## Components

### Global navigation
Fixed to the top. At rest it is a transparent 68px row over the four-panel
cover collage: owner-supplied circular `nagoya` logo (`nagoya-logo.svg`,
60px desktop / 48px mobile); lowercase links home, beatmaps, rankings,
community, help at 14.5px 600; active link white 700 with a 4px `h1` rounded
underline; Font Awesome Free magnifying-glass and bell icon buttons; 38px
circular DiceBear avatar with dropdown; mobile panel below 960px.
After 28px of scroll it pins as a compact 50px solid section-coloured bar
(theme-specific `--pinned-l`: 36% home/beatmaps, 30% rankings/help, 33%
community; `h1-soft` bottom edge, soft shadow): logo 60→40px, avatar 38→30px,
buttons 38→32px, links 13.5px and active underline 4px from the bottom.
Mobile shrinks 60→48px with logo 48→38px. Transitions use
`cubic-bezier(0.22, 0.7, 0.25, 1)` at 220ms. Clicking a link switches the
active section and preview theme (specimen links). `scroll-padding-top` is
68px (62px mobile) so anchors clear the pinned bar. All icons are Font
Awesome Free; no hand-drawn icon set is used.

### Page header
`d4` title row with a 26px Font Awesome `layer-group` icon, lowercase 21px
title and a theme switch of five hue pills (labels hide on small screens,
dots remain with accessible names). `d3` tab bar integrates the seven
component anchors: navigation, page header, tabs, beatmap card, ranking row,
score row, pagination. Active tab is white 700 with a 4px `h1` bar; inactive
tabs are `l1`; hover previews the underline.

### Section tabs
- **Header tabs:** integrated navigation above.
- **Underline tabs:** 13px labels with Nunito numeric counts, 4px rounded
  `h1` underline, b4 panel.
- **Ruleset tabs:** borderless soft pills; active uses a translucent light
  wash and `h1-soft` icon, inactive `l2`; hover soft wash. No outlined
  segmented control.

### Beatmap card
108px-tall rounded card with six fixtures, including long title, four
rulesets, nine difficulties and missing artwork. Crisp 108px cover on the
left (92px on phones); blurred, darkened copy of the same cover behind the
body with a theme-tinted gradient. Head row pairs a 15.5px 700 title
(single-line ellipsis, tooltip) with the status pill so long titles cannot
crowd the badge. Below: 12.5px Nunito `by artist` and 11.5px Nunito
`mapped by mapper`, both single-line ellipsis with title attributes. Foot row
has 22px circular ruleset icon chips on the left (up to four rulesets) and up
to eight sorted 6×12px difficulty dots on the right with `+N` when more
remain. Missing artwork shows a theme-tinted fallback panel with a Font
Awesome music icon. Hover/focus lifts 2px, brightens the overlay, scales the
cover 1.045 and brightens mode chips; keyboard focus shows an `h1-soft`
outline.

### Ranking row
Full-width fixed-layout table (`table-layout: fixed`) with `overflow:
visible` on the wrapper — no nested horizontal scroll. Separate `b4` rows
with 8px radius and 3px gaps; `6px 10px` cells; hover `b3`. Columns:
`#rank` (46px), player (flex), accuracy (88px), play count (94px), ranked
score (114px), performance (98px); header and cell edges align exactly.
Player cell: 21×16 flag, 26px round avatar, 13px 700 Quicksand username.
Headers are 11.5px Nunito 700 title case in `l2`; sorted Performance header
is white with an inset `h1` underline. Top three ranks are white 700;
secondary numbers `l2`; performance 14px `c1` 700 with small `pp` unit.
Rows are selectable by click, Enter or Space (`is-selected` +
`aria-selected`): selected rows tint toward `h1` 12%, show `h1-soft` rank
and username, and keep a visible keyboard focus inset marker. ≤760px hides
secondary columns, leaving rank, player and performance.

### Score row
58px rounded segmented band with fixed grid columns
`56px minmax(0,1fr) 132px 184px` so results stay aligned regardless of mod
count. 44px circular grade medal in the grade colour with the grade letter
(SS 14px, others 20–21px) and a 19px dark bubble carrying a Font Awesome
category icon (crown, medal, shield-halved, star, certificate, bolt, ban);
failed rows use the muted hue surface with a coloured inset ring. Main:
14px Quicksand title + `[Difficulty]` in lightened difficulty colour, 12px
Nunito subline with Font Awesome ruleset icon, artist and date. Mods occupy
a fixed 132px `b2` segment: 38×24px rounded-8 tokens with a 10px Font
Awesome glyph + acronym (HD eye-slash, HR gem, DT forward-fast, HT
hourglass-half, EZ feather, NF shield-halved, FL lightbulb, AT play, RX
face-smile); three tokens fit, more collapse to two plus `+N`; empty mods
show a quiet `NM` token. Stats occupy a fixed 184px `b2` segment on a
`66px 78px` grid, right-aligned: accuracy `#f6d98a` 13px and pp `h1-soft`
18px 700, tabular numerals. Hover lifts both segments to `b3`. Failed row
shows muted medal, dimmed title and a red `Failed` value. Mobile stacks
mods under main and compacts paddings/tokens; ≤520px hides the date.

### Pagination
Pill page buttons; active page filled with `h1` and dark `d6` text; quick
prev/next pills on `b2`; disabled at 40% opacity with a faint neutral fill;
hover adds a soft light wash. Compact variant shows `page N of M` between
round Font Awesome chevron buttons. All controls are real buttons; page
changes keep full and compact variants in sync.

## Production implementation

The accepted gallery is preserved unchanged in `web/prototype/` for
development and visual-regression reference. The production frontend uses
the same language through one token source and typed Svelte 5 components:

- **Token source:** `web/src/lib/styles/tokens.css` centralizes color,
  typography, spacing, radius, elevation, motion, layering and layout
  tokens. `web/src/app.css` holds shared surface/component/page styles;
  component-scoped CSS only consumes variables.
- **Themes:** `themeForPath()` in `web/src/lib/navigation.ts` assigns each
  route to one of the five section hues (home 262, beatmaps 202, rankings
  140, community 328, help 38). Components never select their own theme.
- **Approved components (`web/src/lib/components/`):** `GlobalNav`,
  `CompactNav`, `PageHeader`, `SectionTabs`, `Pagination`, `BeatmapCard`,
  `RankingRow`, `ScoreRow`, `GradeIndicator`, `ModIndicator`,
  `DifficultyIndicator`, `RulesetIndicator`, `PlayerIdentity`, `Avatar`,
  `CountryFlag`; supporting primitives are `Icon`, `RulesetTabs`,
  `StatePanel`, `NewsCard` and `RoomCard`. v0.10.0 adds
  `ImageUploadField`, `NotificationBell`, `NotificationRow` and
  `RankHistoryChart`, all composed from the same tokens/surfaces and
  existing primitives (no new palette, shape or type scale).
- **Production page grammar:** settings/account/session, moderation, news
  article and server-status pages reuse the same `b4`/`b3` panels, pill
  controls, Nunito body metadata, Quicksand headings/numerals and
  Font Awesome Free icons. No alternate visual direction or custom icon set
  is introduced.
- **Visual regression:** `web/e2e/visual.spec.ts` asserts frozen token values,
  Quicksand + Nunito loading, five-theme surface retinting, fixed gameplay
  colors, 108px beatmap cards, fixed-layout ranking rows with 3px gaps and no
  nested scroll, fixed-column score bands, 44px grade medals, pinned
  navigation geometry and responsive no-overflow widths. Reference captures
  live in `web/prototype/screenshots/` (approved gallery) and
  `web/screenshots/` (production pages, desktop and mobile).
- **Media and honest asset fallbacks (v0.10.0):** uploaded avatars,
  profile covers, beatmap covers and news artwork are served from the
  same-origin `/api/v2/media/...` endpoints and render through the existing
  card/hero/profile/news layouts without redesigning those components.
  When no media exists, the approved fallbacks remain: initials avatars,
  gradient profile covers, music-icon beatmap panels and typographic news
  cards. No fabricated imagery is generated in production. Authorized CC0
  hero artwork is credited in `web/static/assets/CREDITS.md`.

## Do's and Don'ts

### Do:
- **Do** use Font Awesome Free (CC BY 4.0) for every interface, ruleset,
  grade-category and mod icon, with recorded attribution.
- **Do** derive every surface, text tint and interactive background from the
  section hue.
- **Do** pair Quicksand (display/numbers) with Nunito (body/meta) at 11.5px
  or larger, using tabular numerals for statistics.
- **Do** use the owner-supplied `nagoya.svg` logo unchanged as the brand and
  favicon asset.
- **Do** lead beatmap cards with authorized cover artwork and keep metadata
  hierarchy title → artist → mapper.
- **Do** use flags, avatars, status pills, difficulty dots and CSS grade
  circles with Font Awesome icons as meaningful gameplay indicators.
- **Do** keep rows soft, individually spaced and free of visible grid borders
  or nested scrollbars.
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
  images or exact interface; Nagoya keeps its owner-supplied logo, rounded
  pairing, grade medals and layout details.
- **Don't** draw custom interface, ruleset, grade or mod icons by hand; use
  Font Awesome Free (CC BY 4.0) and established asset libraries with recorded
  licenses.
- **Don't** proceed to homepage or full-site implementation before approval.
