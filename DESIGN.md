---
name: Nagoya UI Library
description: Dark, low-saturation rhythm-game community components with section themes and gameplay colors.
colors:
  page-ground: "#0f1218"
  shell: "#12161d"
  surface-1: "#171b22"
  surface-2: "#1e232c"
  surface-3: "#262c37"
  surface-4: "#2f3643"
  border: "#29303b"
  border-strong: "#3a4352"
  text-primary: "#e6eaf0"
  text-secondary: "#aab4c3"
  text-tertiary: "#8b96a8"
  theme-home: "#9488e0"
  theme-beatmaps: "#5b9fe0"
  theme-rankings: "#5cba8a"
  theme-community: "#d9a05b"
  theme-help: "#d98492"
  diff-easy: "#6ba7e8"
  diff-normal: "#62c1c9"
  diff-hard: "#7fca86"
  diff-insane: "#dfc35f"
  diff-expert: "#e38a62"
  diff-expert-plus: "#de7784"
  diff-extreme: "#ad86dd"
  grade-ss: "#e9c46a"
  grade-s: "#5ec8d8"
  grade-a: "#7ac77a"
  grade-f: "#9aa4b5"
  status-ranked: "#7fca86"
  status-loved: "#d98492"
  mod-increase: "#e38a62"
  mod-reduce: "#7fca86"
  mod-auto: "#6ba7e8"
typography:
  page-title:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "24px"
    fontWeight: 650
    lineHeight: 1.2
    letterSpacing: "-0.015em"
  page-header-title:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "20px"
    fontWeight: 650
    lineHeight: 1.2
    letterSpacing: "-0.015em"
  section-title:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "15px"
    fontWeight: 650
    lineHeight: 1.3
  body:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
  ui-control:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "12.5px"
    fontWeight: 500
    lineHeight: 1.2
  data:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "12.5px"
    fontWeight: 600
    lineHeight: 1.2
    fontFeature: "tnum"
  meta:
    fontFamily: "ui-sans-serif, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "11px"
    fontWeight: 500
    lineHeight: 1.3
rounded:
  sm: "4px"
  md: "6px"
  lg: "8px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "18px"
  xl: "24px"
  xxl: "38px"
components:
  global-navigation:
    backgroundColor: "{colors.shell}"
    textColor: "{colors.text-primary}"
    height: "50px"
    padding: "0 18px"
  page-header:
    backgroundColor: "color-mix(in srgb, {colors.theme-beatmaps} 10%, {colors.surface-1})"
    textColor: "{colors.text-primary}"
    padding: "14px 18px"
    size: "34px"
  tabs-active:
    backgroundColor: "transparent"
    textColor: "{colors.text-primary}"
    padding: "6px 0 9px"
  beatmap-card:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.md}"
    padding: "10px 12px"
  tabular-row:
    backgroundColor: "transparent"
    textColor: "{colors.text-primary}"
    padding: "8px 12px"
  pagination-button:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.text-secondary}"
    rounded: "{rounded.sm}"
    size: "30px"
---

# Design System: Nagoya UI Library

> **Status:** review build, awaiting owner approval. Scope is limited to seven
> components in `web/prototype/`. No homepage, backend integration or
> production page migration.

## Overview

**Creative North Star: "The Player's Control Surface"**

The library is a dark, low-saturation interface for competitive rhythm-game
data. It borrows osu!web's operating logic — section hue set at the page
level, layered neutral surfaces, compact type, rules instead of floating cards,
and rows that prioritise comparison — without copying its branding or visual
assets. Nagoya's own system keeps everything compact and content-first: a
small system sans, one cascading section accent, and gameplay colours that
only appear where they carry meaning.

The component gallery is a review instrument, not a product page. It shows the
seven components on a neutral dark ground, with one factual heading and no
campaign concept. Beatmap cards use mode and difficulty-spectrum metadata
instead of invented cover art. Player avatars are small procedural marks, not
illustrations or initials.

**Key Characteristics:**
- Low-saturation slate surfaces from `#0f1218` to `#2f3643`.
- One cascading `--section` accent, recoloured by section theme.
- Compact UI sans typography; tabular numerals for all changing figures.
- Gameplay colours reserved for difficulty, grade, mods, status and ruleset.
- Restrained 1px borders, 4–8px radii and flat surfaces at rest.
- Rows and cards built for scanning, not for decoration.

## Colors

The surface ladder is neutral and cool. Section accents are muted enough to
sit beside gameplay colours without competing; each has at least 5.6:1
contrast on `surface-1`.

### Primary
- **Azure Beatmaps** (`#5b9fe0`): default section theme for the review build.
- **Aubergine Slate** (`#171b22`): primary component surface; `#1e232c` and
  `#262c37` step up for cards, rows on hover and controls.

### Secondary
- **Home Violet** (`#9488e0`): Home section theme.
- **Rankings Jade** (`#5cba8a`): Rankings section theme and Ranked status.
- **Community Amber** (`#d9a05b`): Community section theme and Pending status.
- **Help Rose** (`#d98492`): Help section theme and Loved status.

### Gameplay
- **Difficulty spectrum:** easy blue `#6ba7e8`, normal cyan `#62c1c9`, hard
  green `#7fca86`, insane yellow `#dfc35f`, expert orange `#e38a62`,
  expert+ red `#de7784`, extreme purple `#ad86dd`.
- **Grades:** SS gold `#e9c46a`, S cyan `#5ec8d8`, A green `#7ac77a`, B yellow
  `#e6c15a`, C orange `#e08b5a`, D red `#d96b6b`, F gray `#9aa4b5`.
- **Mods:** difficulty increase `#e38a62`, reduction `#7fca86`, automation
  `#6ba7e8`, other `#ad86dd`.

### Neutral
- **Page ground** (`#0f1218`), **shell** (`#12161d`), **surface 1–4**
  (`#171b22`, `#1e232c`, `#262c37`, `#2f3643`).
- **Borders** (`#29303b`, strong `#3a4352`); **text** (`#e6eaf0`, `#aab4c3`,
  `#8b96a8`).

**The Section-Only Accent Rule.** `--section` may colour section identity,
active states and pagination. It never colours gameplay data.

**The Gameplay Colour Rule.** Difficulty, grade, mod and status colours are
assigned by value or category only. They are never used as decoration.

## Typography

**Display Font:** none; headings use the same system sans at 20–24px.
**Body Font:** `ui-sans-serif, -apple-system, BlinkMacSystemFont, "Segoe UI",
Roboto, "Helvetica Neue", Arial, sans-serif`.
**Label/Mono Font:** no monospace family; tabular data uses the UI sans with
`font-variant-numeric: tabular-nums`.

**Character:** compact, neutral and familiar, like a game utility or community
site rather than an editorial layout. Hierarchy comes from weight (500/600/650)
and small size steps, not from display faces.

### Hierarchy
- **Page title** (650, 24px, 1.2, -0.015em): gallery heading only.
- **Page header title** (650, 20px, 1.2, -0.015em): section title in the page
  header component.
- **Section title** (650, 15px, 1.3): component section headings and card
  titles (13–15px).
- **Body** (400–500, 13px, 1.45): descriptions, metadata and links.
- **Control** (500–600, 12.5px): navigation, tabs and buttons.
- **Meta** (500, 11px): counts, table headings, timestamps and labels. Never
  smaller than 11px.

**The Numerals Rule.** Every changing number uses tabular figures. Rank,
accuracy, pp, score, BPM and time align without jitter.

## Layout

The review page is a single column in a 1180px shell with 20px gutters (14px
on phones). A compact 44px library bar holds anchor links to the seven
sections; each section has a short heading row and a dark stage. Stages are
flush for full-width components (navigation, page header, ranking table,
score list) and padded for grouped specimens.

- **Global navigation:** 50px bar; brand left, task links next, search,
  notification, user menu and mobile toggle right.
- **Page header:** 64px min-height row with 34px section icon, title/subtitle
  and right meta. One `--section` token retints the header, active nav,
  tabs, sorted column and pagination together.
- **Section tabs:** underline row with counts; ruleset tabs are a compact
  segmented alternative.
- **Beatmap card:** two-column grid of cards; each card is 114px preview plus
  flexible body.
- **Ranking row:** table with rank, player, accuracy, play count, ranked
  score, performance. Secondary and ranked-score columns hide on phones.
- **Score row:** 34px grade tile, flexible identity block, metrics group.
- **Pagination:** centred page buttons with Previous/Next; compact variant
  shows `Page N of M`.

## Elevation & Depth

Flat at rest. Depth comes from the four-step surface ladder and 1px borders.
No shadows on cards, rows, navigation or buttons. The only shadow is on the
account dropdown menu, where layering needs separation from content beneath.

### Shadow Vocabulary
- **User menu** (`0 10px 24px rgba(0, 0, 0, 0.35)`): floating account menu.

## Shapes

Small radii only: 4px for badges, chips and pagination buttons; 6px for
cards, grade tiles, avatar tiles and menus; 8px for stages. Borders are 1px
`#29303b`, strengthening to `#3a4352` on hover or active controls. No pill
overuse: difficulty and mod chips use 4px corners, not rounded capsules.
Difficulty dots are 6×12px capsules, borrowed from osu!web's compact
beatmap-dot convention.

## Components

### Global navigation
- **Shape:** 50px full-width shell bar, 1px bottom rule.
- **Brand:** 24px rounded-square mark with a simple N stroke, plus `NAGOYA`
  wordmark.
- **Links:** Home, Beatmaps, Rankings, Community, Help at 13px; active item
  gets a 2px bottom bar in the current section colour; hover fills surface 2.
- **Search:** compact 30px field-like button with icon and `/` hint.
- **Account:** 24px procedural avatar, username, chevron, dropdown menu;
  notification icon; mobile menu below 960px.

### Page header
- **Shape:** full-width section-tinted row, 1px section-tinted bottom rule.
- **Content:** 34px icon tile, 20px title, 12.5px subtitle, right-aligned
  12px meta.
- **Theming:** section theme is set on `<html data-theme="…">`; the five
  themes are Home, Beatmaps, Rankings, Community and Help.

### Section tabs
- **Underline tabs:** 13px text, muted inactive, text-primary active, 2px
  section-colour underline, optional plain numeric count.
- **Ruleset tabs:** 12.5px compact buttons with original line icons for osu!,
  taiko, catch and mania; active state fills surface 2 and tints the icon with
  the section colour.
- **Keyboard:** left/right/Home/End roving focus.

### Beatmap card
- **Structure:** 114px metadata preview (mode icon, vertical difficulty dots,
  star range) plus body (status, BPM · length, title, artist · mapper,
  difficulty badges).
- **Status:** coloured dot + uppercase 11px label, not a pill badge.
- **Difficulty badges:** 11px text, star value in difficulty colour, name in
  text-secondary, tinted border/background from the difficulty colour.
- **States:** surface 2 → surface 3 on hover; 2px section-colour focus ring.

### Ranking row
- **Columns:** rank (12px tabular), player (24px avatar, 13px name, 11px
  country code), accuracy, play count, ranked score, performance.
- **Sorted column:** header text brightens and gets a 2px section-colour
  underline; performance values are 600 weight while other numbers are 500.
- **Density:** 8px vertical cell padding; hover surface 2; 1px row rules.
- **Responsive:** below 720px only rank, player and sorted performance stay
  visible.

### Score row
- **Structure:** 32px grade tile, title + `[Difficulty]` in difficulty colour,
  subline with mode icon, star rating, mod chips and date, then accuracy and
  pp metrics.
- **Grade tile:** tinted background and border from the grade colour; dashed
  border for failed F.
- **Mods:** 18px-tall chips in semantics-based category colours.
- **Failed plays:** dimmed title and a red `Failed` result label in the
  performance slot instead of a pp number.

### Pagination
- **Full:** Previous/Next quick buttons (surface 2) plus numbered page buttons;
  active page uses a section-tinted fill and border.
- **Compact:** prev/next icon buttons around `Page N of M`.
- **Algorithm:** mirrors osu!web's window: first page when useful, ±2 around
  current, ellipses, last page. Disabled arrows drop to 38% opacity.

## Do's and Don'ts

### Do:
- **Do** keep surfaces low-saturation and layered from `#0f1218` to `#2f3643`.
- **Do** set section identity through the single `--section` token.
- **Do** reserve gameplay colours for difficulty, grade, mods, status and mode.
- **Do** use tabular numerals for every changing figure and keep text ≥11px.
- **Do** keep rows compact, aligned and easy to scan.
- **Do** label synthetic fixtures and keep non-navigating review links clear.

### Don't:
- **Don't** use cream/beige backgrounds, neon editorial styling, brutalism or
  oversized headlines.
- **Don't** add marketing heroes, promotional copy, slogans or brand campaigns.
- **Don't** add decorative waveforms, decorative numbering, artificial album
  artwork, monospace decoration or invented gimmicks.
- **Don't** overuse badges, nested cards, gradients, glows or heavy shadows.
- **Don't** imitate osu!web's exact interface or copy its assets, colours or
  fonts.
- **Don't** show favourites, audio previews, chat, medals, rank history or
  other features Nagoya's API does not expose.
