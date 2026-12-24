---
version: 1
slug: "web"
primary_target: "web"
related_targets: []
---

# Surface brief — Nagoya component library review build

- **Scope:** one static page in `web/prototype/` displaying seven shared
  components together: global navigation, page header, section tabs, beatmap
  card, ranking row, score row, pagination.
- **Mode:** Operate. This is a working UI library for players scanning
  standings, scores and beatmap metadata; component clarity outranks
  expression.
- **Out of scope:** homepage, marketing copy, brand campaigns, additional
  pages, backend integration, production SvelteKit migration.
- **Audience and job:** Nagoya players and community members using the site
  on desktop or phone. They compare dense numbers, switch sections and
  rulesets, scan beatmap metadata and move through result pages.
- **Pinned direction:** the owner rejected the previous Beat Sheet prototype
  and specified a return to osu!web source-level research: dark,
  low-saturation surfaces, section-specific color themes, compact typography,
  familiar community navigation, reusable components, content-oriented
  layouts, restrained borders and meaningful gameplay colors.
- **Constraints:** synthetic fixtures only; original code, icons and avatar
  marks; no copied upstream assets; no artificial cover artwork; no
  decorative waveforms, numbering, monospace decoration, oversized headlines,
  cream backgrounds, neon editorial styling or SaaS dashboards.
- **Memorable moment:** switching the section theme retints the page header,
  navigation underline, tabs, sorted column and pagination together while
  gameplay colors (difficulty, grade, mods, status) stay fixed.
- **Unresolved decisions:** owner visual review of the seven-component
  gallery; remaining pages and backend wiring wait for approval.

## Direction contract

THESIS: A practical dark rhythm-game UI library: low-saturation layered
slate surfaces, compact system sans type, content-first rows and cards, and
section accent colors driven from one cascading theme variable. OWN-WORLD:
`#0f1218` page, `#171b22`/`#1e232c`/`#262c37` layered surfaces, `#29303b`
rules, `#e6eaf0`/`#aab4c3`/`#8691a3` text, muted section accents (violet
home, azure beatmaps, jade rankings, amber community, rose help), gameplay
semantics for difficulty, grade, mods and status, no shadows except menus.
STORY: the visitor can identify navigation, the current section, the active
tab, a beatmap's difficulty range, where a player ranks, how a score
performed and where they are in a list without reading instructions. FIRST
VIEWPORT: compact gallery bar, short factual library heading, then the global
navigation specimen in its stage, followed by the page header with a section
theme switch. FORM: user-pinned direction; no concept roll. FINISH:
unreviewed and undocumented is unfinished; this build ends with the finish
review, the verdict, DESIGN.md, and every shipping raster carrying its
provenance.
