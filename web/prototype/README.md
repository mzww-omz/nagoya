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

No install step or new dependency is required. Quicksand is self-hosted; all
other assets are local.

## Page structure

- The **global navigation** sits transparent on a full-width cover-art wash
  at the top of the page, with the circular `nagoya` wordmark badge and
  Font Awesome Free icons (the same icon family osu!web uses). After 28px of
  scrolling it pins as a compact 50px solid section-coloured bar (48px on
  mobile) with a smaller badge, avatar and buttons, like osu!web's pinned
  `nav2` header.
- The **page header** is a compact `d4`/`d3` theme block directly below,
  with a lowercase `component gallery` title, five-theme switcher and the
  integrated **section tabs** for the seven components.
- The **content panel** (`b5`) contains the remaining demonstrations:
  underline tabs with counts + ruleset tabs, four cover-led beatmap cards,
  the ranking table, four score rows and pagination.
- The theme switcher retints the **entire page**: nav wash, page header, tab
  bar, content panel, cards, ranking rows, score rows and pagination. Five
  themes: home (262), beatmaps (202), rankings (140), community (328) and
  help (38).
- Clicking a link in the global navigation also switches the active section
  and preview theme (links are specimen controls in this build).
- Header tabs scroll to sections; page-header tabs use mouse, ArrowLeft/
  ArrowRight/Home/End; pagination updates both full and compact variants;
  the account menu and mobile navigation open and close with Escape.

## Assets and credits

See [`assets/CREDITS.md`](assets/CREDITS.md).

- Cover art: four **public-domain / CC0** works from the Art Institute of
  Chicago (Monet, Hokusai, Degas), downloaded at 600px and mapped to
  synthetic beatmapsets.
- Flags: `lipis/flag-icons` (MIT).
- Icons: **Font Awesome Free 6.7.2 Solid** (CC BY 4.0), same icon family
  osu!web uses; path data in `assets/js/icons.js`, license in
  `assets/FONT-AWESOME-LICENSE.txt`. No hand-drawn interface icons.
- Player avatars: **DiceBear Lorelei** (CC0 1.0), six generated SVGs.
- Typography: **Quicksand** variable (SIL OFL 1.1), self-hosted Latin WOFF2.
- Original: circular Nagoya wordmark badge + component CSS/JS/fixtures.

No upstream osu!web code, font, icon, logo, image or stylesheet is copied.

## Files

- `index.html` — gallery shell, cover wash, page header, sections
- `assets/css/app.css` — hue-derived theme tokens and component styles
- `assets/js/fixtures.js` — synthetic beatmaps, players, scores, themes
- `assets/js/icons.js` — Font Awesome Free 6.7.2 Solid path data
- `assets/js/components.js` — render functions, icon helper, grade circles
- `assets/js/app.js` — theme switching, nav, tabs, pagination, scroll spy
- `assets/img/covers/` — CC0 cover artwork + credits
- `assets/img/flags/` — MIT flag SVGs + license
- `assets/img/avatars/` — DiceBear Lorelei CC0 avatar SVGs
- `assets/fonts/` — Quicksand WOFF2 + OFL license
- `assets/FONT-AWESOME-LICENSE.txt` — icon license and attribution
- `screenshots/` — real-browser captures

## Screenshots and verification

Captured with Chromium/Playwright at 1440×900 and 390×844:

- `gallery-desktop.png`, `gallery-mobile.png`
- `themes/home-desktop.png`, `beatmaps-desktop.png`,
  `rankings-desktop.png`, `community-desktop.png`, `help-desktop.png`
- `themes/beatmaps-mobile.png`, `rankings-mobile.png`
- `states/user-menu.png`, `mobile-nav.png`, `pagination-page5.png`,
  `beatmap-card-hover.png`, `ranking-row-hover.png`, `score-row-hover.png`,
  `header-pinned.png`, `header-pinned-mobile.png`

Checks run:

- 27 core interaction/layout assertions and 8 pinned-header assertions
  passing: five themes change hue and all sampled surface families; gallery
  tab click + scroll; section tabs click + arrow keys; ruleset tabs; account
  menu/Escape; pagination page/next/compact sync; mobile nav theme switching;
  fixed header pins to a compact 50px solid theme bar after 28px of scroll
  (48px on mobile) and restores on return to top; in-page targets clear the
  pinned bar; no overflow at 1440, 1280, 1024, 768 or 390px; mobile rankings,
  beatmap cards and score rows fit.
- No console, page or request errors; all images loaded; Quicksand loaded.
- Contrast checked across all five hue families.
- Impeccable detector on `web/prototype`: 0 findings.
- Existing SvelteKit check remains untouched and clean (`npm run check`).

## References

- Source-level study and decisions:
  [`docs/research/web-design-direction.md`](../../docs/research/web-design-direction.md)
- Design system: [`DESIGN.md`](../../DESIGN.md)
- Surface brief: `.impeccable/surfaces/web.md`

The previous "Beat Sheet" and neutral-dashboard directions are discarded and
not present in this build.
