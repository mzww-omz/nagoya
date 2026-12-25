---
version: 1
slug: "web"
primary_target: "web"
related_targets: []
---

# Surface brief — Nagoya UI component gallery (reference-driven revision)

- **Scope:** one static page in `web/prototype/` showing seven components:
  global navigation, page header, section tabs, beatmap card, ranking row,
  score row, pagination.
- **Mode:** Operate. Community members scan beatmaps, rankings and scores;
  familiarity and clarity outrank novelty.
- **Pinned direction:** osu!web is the primary design reference. Follow its
  established principles closely: friendly rounded type, hue-derived
  contextual theming, layered tinted surfaces, compact density, soft shapes,
  expressive gameplay indicators, minimal visible borders, natural states.
  Keep original Nagoya branding, assets and styling; no upstream assets.
- **Constraints:** synthetic fixtures only; no homepage, promotional copy,
  brand campaign, backend connectivity or production migration; review and
  approval before further work.
- **Memorable moment:** one theme switch retints every surface, text tint,
  hover, header, card, row and control across five section themes while
  gameplay colours (status, difficulty, grade, mods) remain fixed.
- **Unresolved decisions:** owner visual approval of the seven-component
  gallery; remaining pages and backend work wait.

## Direction contract

THESIS: A familiar rhythm-game community UI, not a novel dashboard: osu!web's
hue-driven theming, compact density, soft rounded components and gameplay
indicators translated into Nagoya's own mark, Quicksand type, original grade
medals, avatars and credited CC0 cover art. OWN-WORLD: one `--hue` per theme
generates page `b6` through raised `b1` surfaces, `d4`/`d3` header blocks,
`c1`/`l1`/`l2` hue-tinted text and `h1`/`h1-soft` accents; Quicksand 500–700;
10px cards and rows, pill controls; cover-led beatmap cards with blurred
cover bleed; bright semantic status/mod/grade/difficulty colours. STORY: a
player recognises the site immediately, reads beatmaps, ranks and scores at a
glance, and feels each section's identity across the whole page. FIRST
VIEWPORT: full-width blurred cover wash behind transparent navigation with
the rounded-square N badge and lowercase `nagoya` wordmark; below it a
compact `d4`/`d3` header block titled `component gallery` with five theme
pills and integrated component tabs, overlapping the wash. FORM: user-pinned
reference-driven direction; no concept roll. FINISH: unreviewed and
undocumented is unfinished; this build ends with the finish review, the
verdict, DESIGN.md, and every shipping raster carrying its provenance.
