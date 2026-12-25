---
version: 1
slug: "web"
primary_target: "web"
related_targets: []
---

# Surface brief — Nagoya UI (approved gallery + production frontend)

- **Scope:** the approved seven-component gallery (`web/prototype/`) is
  frozen as the visual reference; the production SvelteKit frontend
  (`web/src/`) implements all public, account, moderation and error pages
  from the same frozen tokens and component shapes.
- **Mode:** Operate. Community members scan beatmaps, rankings and scores;
  familiarity and clarity outrank novelty.
- **Pinned direction:** osu!web is the primary design reference. Follow its
  established principles closely: friendly rounded type, hue-derived
  contextual theming, layered tinted surfaces, compact density, soft shapes,
  expressive gameplay indicators, minimal visible borders, natural states.
  Use Font Awesome Free for every icon (the icon family osu!web uses), the
  owner-supplied `nagoya-logo.svg`, Quicksand + Nunito type, DiceBear
  Lorelei CC0 avatars and attributed CC0 cover artwork; no hand-drawn icon
  set and no copied upstream assets.
- **Constraints:** synthetic fixtures only; no homepage, promotional copy,
  brand campaign, backend connectivity or production migration; review and
  approval before further work.
- **Memorable moment:** one theme switch retints every surface, text tint,
  hover, header, card, row and control across five section themes while
  gameplay colours (status, difficulty, grade, mods) remain fixed.
- **Unresolved decisions:** owner visual acceptance of the production page
  captures in `web/screenshots/`; backend API gaps documented in
  `web/README.md` remain honest empty/unavailable states.

## Direction contract

THESIS: A familiar rhythm-game community UI, not a novel dashboard:
osu!web's hue-driven theming, compact density, soft rounded components and
gameplay indicators translated into Nagoya's owner-supplied circular logo,
Quicksand + Nunito type, Font Awesome Free icons, CSS grade medals,
DiceBear CC0 avatars and credited CC0 cover art. OWN-WORLD: one `--hue` plus
per-theme saturation and pinned lightness generates page `b6` through raised
`b1` surfaces, `d4`/`d3` header blocks, `c1`/`l1`/`l2` hue-tinted text and
`h1`/`h1-soft` accents; Quicksand display/numerals + Nunito body/meta; 10px
cards and rows, pill controls; cover-led beatmap cards with darkened cover
bleed; fixed-column score bands and fixed-layout selectable ranking rows;
bright semantic status/mod/grade/difficulty colours; fixed accuracy gold.
STORY: a player recognises the site immediately, reads beatmaps, ranks and
scores at a glance, and feels each section's identity across the whole page.
FIRST VIEWPORT: full-width crisp four-panel cover collage with layered theme
tint behind transparent navigation with the owner-supplied logo; below it a
compact `d4`/`d3` header block titled `component gallery` with five theme
pills and integrated component tabs, overlapping the collage. FORM: user-pinned reference-driven
direction; no concept roll. FINISH: unreviewed and undocumented is
unfinished; this build ends with the finish review, the verdict, DESIGN.md,
and every shipping raster carrying its provenance.
