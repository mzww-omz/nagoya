# Nagoya UI — reference-driven component gallery

A single static gallery for the seven in-scope components, revised to follow
osu!web's established design principles closely while keeping Nagoya's own
brand and assets:

1. Global navigation
2. Page header
3. Section tabs
4. Beatmap card
5. Ranking row
6. Score row
7. Pagination

This is a visual review build only. No homepage, promotional copy, backend
connection or production route migration. All names, scores, beatmaps and
counts are synthetic fixtures.

## Run locally

```sh
cd web/prototype
../node_modules/.bin/vite --port 4173 --host 127.0.0.1
```

Open <http://127.0.0.1:4173/>.

No install step or new dependency is required. Quicksand and Nunito are
self-hosted; all other assets are local.

## Page structure

- The **global navigation** sits transparent on a full-width, crisp
  four-panel cover collage (two panels on phones) with a layered theme tint,
  using the owner-supplied circular `nagoya` logo
  (`assets/img/nagoya-logo.svg`, also the favicon) and Font Awesome Free
  icons. After 28px of scrolling it pins as a compact 50px solid
  section-coloured bar (48px on mobile) with logo 60→40px (mobile 48→38px),
  avatar 38→30px and buttons 38→32px, like osu!web's pinned `nav2` header.
- The **page header** is a compact `d4`/`d3` theme block directly below,
  with a lowercase `component gallery` title, five-theme switcher and the
  integrated **section tabs** for the seven components.
- The **content panel** (`b5`) contains the remaining demonstrations:
  underline tabs with counts + ruleset tabs, six cover-led beatmap cards
  (including long-title, four-ruleset, nine-difficulty and missing-cover
  fixtures), the fixed-layout ranking table, four score rows with 2/1/3/0
  mods and pagination.
- The theme switcher retints the **entire page**: nav wash, page header, tab
  bar, content panel, cards, ranking rows, score rows and pagination — with
  per-theme saturation and pinned-header lightness. Five themes: home (262),
  beatmaps (202), rankings (140), community (328) and help (38). Accuracy
  gold, gameplay colours and status tokens stay fixed.
- Clicking a link in the global navigation also switches the active section
  and preview theme (links are specimen controls in this build).
- Header tabs scroll to sections; page-header tabs use mouse, ArrowLeft/
  ArrowRight/Home/End; ranking rows select on click, Enter or Space
  (`aria-selected`); pagination updates both full and compact variants; the
  account menu and mobile navigation open and close with Escape.

## Assets and credits

See [`assets/CREDITS.md`](assets/CREDITS.md).

- Cover art: six **public-domain / CC0** works from the Art Institute of
  Chicago (Monet, Hokusai, Degas incl. *Yellow Dancers (In the Wings)*),
  downloaded at 600px and mapped to synthetic beatmapsets; four appear in the
  navigation collage.
- Flags: `lipis/flag-icons` (MIT).
- Icons: **Font Awesome Free 6.7.2 Solid** (CC BY 4.0) only — interface,
  ruleset, grade-category and mod glyphs (33 icons); path data in
  `assets/js/icons.js`, license in `assets/FONT-AWESOME-LICENSE.txt`. No
  hand-drawn or custom icon paths.
- Player avatars: **DiceBear Lorelei** (CC0 1.0), six generated SVGs.
- Typography: **Quicksand** (display/numerals) + **Nunito** (body/meta),
  self-hosted variable Latin WOFF2 subsets (SIL OFL 1.1 each).
- Brand: owner-supplied `~/Downloads/nagoya.svg`, committed unchanged as
  `assets/img/nagoya-logo.svg`.
- Code: original component CSS/JS/fixtures, AGPL-3.0-only.

No upstream osu!web code, font, icon, logo, image or stylesheet is copied.

## Files

- `index.html` — gallery shell, hero collage, page header, sections
- `assets/css/app.css` — hue-derived theme tokens and component styles
- `assets/js/fixtures.js` — synthetic beatmaps, players, scores, themes
- `assets/js/icons.js` — Font Awesome Free 6.7.2 Solid path data
- `assets/js/components.js` — render functions, icon helper, grade medals,
  mod tokens
- `assets/js/app.js` — theme switching, pinned header, nav, tabs, ranking
  selection, pagination, scroll spy
- `assets/img/nagoya-logo.svg` — owner-supplied brand logo + favicon
- `assets/img/covers/` — CC0 cover artwork + credits
- `assets/img/flags/` — MIT flag SVGs + license
- `assets/img/avatars/` — DiceBear Lorelei CC0 avatar SVGs
- `assets/fonts/` — Quicksand + Nunito WOFF2 and OFL licenses
- `assets/FONT-AWESOME-LICENSE.txt` — icon license and attribution
- `screenshots/` — real-browser captures

## Screenshots and verification

Captured with Chromium/Playwright at 1440×900 and 390×844:

- `gallery-desktop.png`, `gallery-mobile.png`
- `themes/home-desktop.png`, `beatmaps-desktop.png`,
  `rankings-desktop.png`, `community-desktop.png`, `help-desktop.png`
- `themes/beatmaps-mobile.png`, `rankings-mobile.png`
- `states/user-menu.png`, `mobile-nav.png`, `pagination-page5.png`,
  `beatmap-card-hover.png`, `ranking-row-hover.png`, `ranking-row-selected.png`,
  `score-row-hover.png`, `header-pinned.png`,
  `header-pinned-rankings.png`, `header-pinned-mobile.png`

Checks run:

- 23 craftsmanship assertions and 8 pinned-header assertions passing (31
  total): five themes change hue and all sampled surface families; six
  beatmap cards including long-title truncation, four ruleset chips, eight
  dots + `+1`, missing-cover fallback and no overflow; click + Enter ranking
  selection; fixed-width score mods segment and exact accuracy/pp alignment
  across 2/1/3/0-mod rows; aligned ranking header/cell columns; no nested
  horizontal scroll; fixed header pins to a compact 50px solid theme bar
  after 28px of scroll (48px on mobile) and restores on return to top;
  in-page targets clear the pinned bar; no overflow at 1440, 1280, 1024, 768
  or 390px; mobile rankings, beatmap cards and score rows fit.
- No console, page or request errors; all images loaded (including the
  owner-supplied logo); Quicksand and Nunito loaded.
- Contrast checked across all five hue families.
- Impeccable detector on `web/prototype`: 0 findings.
- Existing SvelteKit check remains untouched and clean (`npm run check`:
  0 errors, 0 warnings).

## References

- Source-level study and decisions:
  [`docs/research/web-design-direction.md`](../../docs/research/web-design-direction.md)
- Design system: [`DESIGN.md`](../../DESIGN.md)
- Surface brief: `.impeccable/surfaces/web.md`

The previous "Beat Sheet" and neutral-dashboard directions are discarded and
not present in this build.
