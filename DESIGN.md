---
name: Nagoya Web — Beat Sheet
description: A rhythm-club scorebook and gig programme for a community-run osu! server.
colors:
  paper: "#f4eedf"
  paper-2: "#ebe3d1"
  paper-light: "#fbf7ec"
  ink: "#1b1725"
  ink-soft: "#51485e"
  muted: "#655c70"
  rule: "#cdc2ac"
  highlighter: "#d9f24a"
  highlighter-soft: "#edf6c3"
  section-home: "#ff6a3d"
  section-beatmaps: "#3d5ce0"
  section-rankings: "#0d9164"
  section-players: "#e3a008"
  danger: "#c42d24"
  shell: "#1b1725"
  shell-ink: "#f7f0df"
  shell-muted: "#b9afc5"
typography:
  display:
    fontFamily: "Anybody, Arial Narrow, sans-serif"
    fontSize: "clamp(3.2rem, 5.7vw, 5.35rem)"
    fontWeight: 800
    lineHeight: 0.9
    letterSpacing: "-0.035em"
  headline:
    fontFamily: "Anybody, Arial Narrow, sans-serif"
    fontSize: "clamp(1.7rem, 2.7vw, 2.35rem)"
    fontWeight: 800
    lineHeight: 0.95
    letterSpacing: "-0.03em"
  body:
    fontFamily: "Bricolage Grotesque, Helvetica Neue, Arial, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.5
  data:
    fontFamily: "Spline Sans Mono, ui-monospace, SF Mono, Menlo, monospace"
    fontSize: "12.5px"
    fontWeight: 600
    lineHeight: 1.2
  label:
    fontFamily: "Spline Sans Mono, ui-monospace, SF Mono, Menlo, monospace"
    fontSize: "11px"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "0.06em"
rounded:
  xs: "3px"
  sm: "4px"
  md: "6px"
  lg: "8px"
  xl: "12px"
  pill: "999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "16px"
  lg: "24px"
  xl: "32px"
  xxl: "46px"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.md}"
    padding: "11px 16px"
  button-accent:
    backgroundColor: "{colors.highlighter}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
    padding: "11px 16px"
  button-outline:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
    padding: "11px 16px"
  ruleset-tab-active:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.sm}"
    padding: "7px 11px"
  filter-chip-active:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.pill}"
    padding: "6px 10px"
  search-input:
    backgroundColor: "{colors.paper-light}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
    padding: "0 14px 0 40px"
    height: "44px"
  grade-stamp:
    backgroundColor: "{colors.highlighter}"
    textColor: "{colors.ink}"
    rounded: "{rounded.xl}"
    size: "46px"
  beatmap-cover:
    backgroundColor: "{colors.ink}"
    rounded: "{rounded.sm}"
  account-menu:
    backgroundColor: "{colors.paper-light}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
    padding: "8px"
---

# Design System: Nagoya Web — Beat Sheet

> **Status:** proposed prototype visual direction, awaiting owner approval.
> Production page migration has not started. The live SvelteKit routes and
> existing stylesheet remain untouched on this branch.

## Overview

**Creative North Star: "The Rhythm Club Scorebook"**

Beat Sheet treats Nagoya as a community rhythm club's printed scorebook and
gig-night programme: warm paper stock, aubergine ink, highlighter lime for the
active beat, section inks for the four main jobs, rubber-stamp grades, original
cut-paper cover illustrations and non-initial player emblems. It refuses both
the generic SaaS card grid and the dark neon gamer dashboard.

The site is still a working product first. Navigation is a familiar task bar,
filters sit above the lists they scope, ranking and score rows stay dense and
scannable, and every figure is aligned in tabular numerals. The print world
enters through type, palette, density and one signature move — the beat rail
and playhead — not through costumes or decorative chrome.

**Key Characteristics:**
- Warm paper ground with aubergine ink shell and highlighter-lime active state.
- Four section inks: tangerine Home, cobalt Beatmaps, jade Rankings, gold Player.
- Anybody display, Bricolage Grotesque UI and Spline Sans Mono data, all self-hosted.
- Heavy rules, open editorial layouts and stamped grades instead of stacked cards.
- Original SVG cover art and emblem shapes; no official assets or imitations.
- Every prototype figure is a labelled synthetic fixture.

## Colors

A limited riso-print palette on warm stock. Section colour marks identity and
state; it never decorates data at random.

### Primary
- **Highlighter Lime** (`#d9f24a`): active nav, primary call-to-action, the first
  ranking plate, progress playhead and active-state washes. Used sparingly.
- **Aubergine Ink** (`#1b1725`): the global shell, primary buttons, heavy rules,
  stat panels and body text.

### Secondary
- **Home Tangerine** (`#ff6a3d`): Home section rail and Loved status stamps.
- **Beatmap Cobalt** (`#3d5ce0`): Beatmaps section rail, Qualified stamps and
  player identity accents.
- **Rankings Jade** (`#0d9164`): Rankings section rail, online indicators and
  the Grade A stamp.
- **Player Gold** (`#e3a008`): Player section rail and the Grade C stamp.

### Neutral
- **Warm Paper** (`#f4eedf`): page ground.
- **Darker Stock** (`#ebe3d1`): quiet bands, chips, tab trays and hover fills.
- **Light Stock** (`#fbf7ec`): inputs, specimen boxes and search panel.
- **Soft Ink** (`#51485e`): supporting copy and quiet numeric columns.
- **Muted Ink** (`#655c70`): placeholders, disabled text and tertiary meta.
- **Rule** (`#cdc2ac`): hairline dividers and unfilled beat ticks.
- **Shell Muted** (`#b9afc5`): secondary text on the ink shell and dark panels.

**The One Meaningful Colour Rule.** Section inks identify a section or a real
semantic state. They are never used as arbitrary decoration or assigned to
data without meaning.

## Typography

**Display Font:** Anybody (with Arial Narrow, sans-serif)
**Body Font:** Bricolage Grotesque (with Helvetica Neue, Arial, sans-serif)
**Label/Mono Font:** Spline Sans Mono (with ui-monospace fallbacks)

**Character:** Anybody gives headings and big numerals an arcade-scoreboard
width and bounce; Bricolage keeps dense UI copy friendly and readable; Spline
Sans Mono keeps times, BPM, accuracy and table columns from jittering.

### Hierarchy
- **Display** (800, `clamp(3.2rem, 5.7vw, 5.35rem)`, 0.9 line-height, -0.035em):
  page titles such as Beatmaps, Rankings and player names.
- **Headline** (800, `clamp(1.7rem, 2.7vw, 2.35rem)`, 0.95): section headings
  and featured beatmap titles.
- **Title** (750, 17–20px, 1.15): news items, card titles and side-block heads.
- **Body** (400–650, 16px, 1.5): supporting copy, metadata and controls. Keep
  prose measures around 55–70ch.
- **Data** (600–700, 12.5–19px, tabular): ranking numbers, accuracy, pp, score,
  BPM and time. PP values use the display face for extra weight.
- **Label** (600, 11–12px, 0.04–0.08em, uppercase): table headers, section
  rails, stamps and field labels. Never below 11px.

**The Numerals Rule.** Every changing figure uses tabular numerals; pp is the
loudest number in a score row, accuracy the second, raw score the quietest.

## Layout

The page uses a fluid 1240px shell with 32px desktop gutters and 16px mobile
gutters. Pages begin with a shared header block: beat rail, display title,
one-sentence summary and a right-aligned mono meta stack. Content follows in
open editorial bands separated by 2px ink rules.

- **Homepage:** 12-column front spread (8-column featured beatmap, 4-column ink
  server pulse), then a 7/5 split for recent scores and news, then a three-up
  beatmap deck.
- **Beatmaps:** search and ruleset tabs above status chips and sort; results in
  a two-column card grid.
- **Player:** identity header, full-width ink statistics strip, then an 8/4
  split between scorebook tabs and a side rail.
- **Rankings:** ruleset, sort and country controls above one full-width table.
- **Gallery:** 230px sticky-feeling intro rail beside specimen stages, stacking
  at 960px.
- Breakpoints: 1120px, 960px, 820px, 680px and 460px. Tables drop secondary
  columns and keep the sorted metric visible on phones.

Spacing rhythm: 4, 8, 12, 16, 20, 24, 28, 32, 36, 46px; more space above a
heading than below it.

## Elevation & Depth

Flat by default. Depth comes from tonal surfaces (paper, darker stock, ink
shell) and 2px ink rules, not from shadows. Soft ambient shadows appear only on
floating layers: the account menu and search dialog. Cards are not used as the
default container; lists and editorial bands carry content directly.

### Shadow Vocabulary
- **Floating menu** (`0 14px 30px rgba(27, 23, 37, 0.22)`): account popup.
- **Search dialog** (`0 22px 60px rgba(0, 0, 0, 0.28)`): focused overlay panel.

## Shapes

A small-radius print vocabulary: 3–4px for stamps, tags and covers; 6–8px for
buttons, inputs and tab trays; 12px for grade plates; 999px only for filter
chips and difficulty chips. Borders are 1.5–2.5px ink. Avatars are rounded
squares carrying an original emblem, not circles with initials. The signature
geometry is the four-bar beat motif and the ruled score table.

## Components

### Buttons
- **Shape:** 6px radius, 2px ink border, 11px × 16px padding (small 8px × 12px, large 13px × 20px).
- **Primary:** ink fill with paper text.
- **Accent:** highlighter-lime fill with ink text; at most one primary call per page.
- **Outline / Ghost:** transparent with ink border or no border; hover fills darker stock.
- **Danger:** `#c42d24` fill with white text; reserved for destructive account actions.
- **Hover / Focus:** 1px lift on hover, 3px ink focus outline with a 6px lime halo.

### Chips and stamps
- **Difficulty chip:** pill with a five-band semantic colour, spark icon, name and star value.
- **Status stamp:** 3px-radius, 1.5px border, slightly rotated mono uppercase label.
- **Filter chip:** pill; selected state fills ink with paper text.
- **Country chip:** compact mono code with ink border; never a flag emoji.

### Beatmap cards
- **Corner Style:** 4px cover radius, 2px ink border; no outer card fill.
- **Structure:** cover art left (190px) or stacked; status stamp and mode badge, display title, artist/mapper, BPM/length/difficulty meta, difficulty chips.
- **Hover:** cover image scales to 1.035; title underlines.

### Ranking and score rows
- **Ranking row:** rank plate, player identity with country chip, right-aligned tabular accuracy/plays/ranked score/pp; sorted column gets a highlighter-soft wash.
- **Score row:** 46px grade stamp, beatmap title and difficulty, mode/stars/mods/date, then accuracy and pp; raw score is the quietest column and hides on phones.
- **Failed score:** dashed F stamp and a clear "Failed" label instead of a pp number.

### Grade indicators
- **Style:** 46px rounded-square plate (64px in the gallery), 2px ink border, Anybody 800 letter.
- **Mapping:** X → SS (ink/gold), XH → silver SS, S → highlighter lime, SH → silver S, A jade, B cobalt, C gold, D tangerine, F dashed red.

### Navigation
- **Desktop:** 68px ink bar with custom N beat mark, task-oriented links, active link on a rotated highlighter swipe, search trigger with `/` hint and account emblem.
- **Mobile:** dedicated menu below 960px; full-width display links, account footer and separate search overlay.
- **Search:** focused overlay with grouped synthetic results, Escape to close and `/` to open.

### Page header (signature)
A beat rail of 20 ticks with the section ink on the first active beats, a large Anybody title, one-sentence summary and right-aligned mono meta. No eyebrow label sits above the heading.

## Do's and Don'ts

### Do:
- **Do** keep the page ground warm paper, the shell aubergine ink and active state highlighter lime.
- **Do** use section inks only for their section identity and semantic states.
- **Do** keep functional text at 11px or larger and body copy at 16px.
- **Do** use tabular numerals for every score, rank, time and count.
- **Do** label every synthetic fixture and keep unsupported actions absent or disabled.
- **Do** preserve the original SVG cover art and non-initial player emblems.

### Don't:
- **Don't** turn lists into grids of floating cards or nest cards inside cards.
- **Don't** add gradients, glass blur, neon glows, hard offset shadows or gradient text.
- **Don't** use osu! pink, official logos, official grade artwork, official fonts or a replica of the official interface.
- **Don't** add eyebrow/kicker labels above headings or oversized marketing heroes.
- **Don't** use emoji as icons or system display faces.
- **Don't** show favourites, audio previews, chat, medals, rank history or other capabilities Nagoya's API does not expose.
