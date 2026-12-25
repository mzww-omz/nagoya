# Production asset credits and licenses

The production web frontend (`web/src`, `web/static`) ships only the
following third-party resources. Prototype-only fixture covers, DiceBear
avatars and fictional player data remain in `web/prototype/` for component
review and visual regression reference and are **not** imported by the
production app.

## Brand

- `img/nagoya-logo.svg` — owner-supplied `nagoya.svg` logo, committed
  unchanged. Original Nagoya branding, AGPL-3.0-only. Used in the global
  navigation and as the favicon.

## Typography

- `fonts/quicksand-latin.woff2` — **Quicksand** variable (400–700), Latin
  WOFF2 subset, SIL Open Font License 1.1 (`fonts/OFL-Quicksand.txt`).
- `fonts/nunito-latin.woff2` — **Nunito** variable (400–800), Latin WOFF2
  subset, SIL Open Font License 1.1 (`fonts/OFL-Nunito.txt`).

## Icons

- `src/lib/icons.ts` embeds path data of **Font Awesome Free 6.7.2 Solid**
  icons (Fonticons, Inc.), licensed CC BY 4.0. Full license and attribution
  in `FONT-AWESOME-LICENSE.txt`. All interface, ruleset, mod and
  grade-category icons come from this set; no hand-authored icon paths are
  used.

## Flags

- `img/flags/*.svg` — `lipis/flag-icons` (MIT License), license text in
  `img/flags/LICENSE-flag-icons.txt`. Rendered by `CountryFlag.svelte`;
  countries without a local flag fall back to a two-letter chip.

## Global navigation collage artwork (public domain / CC0)

Four public-domain / CC0 works from the Art Institute of Chicago are used
as the atmospheric four-panel collage behind the transparent navigation
(same approved shell treatment as the component gallery). They are
authorized public-domain artwork credited below; they are not beatmap
covers or claims of user uploads.

| Local file | Artwork | Artist | Date | Art Institute object | Image ID |
|---|---|---|---|---|---|
| `img/hero/water-lilies.jpg` | *Water Lilies* | Claude Monet | 1906 | [16568](https://www.artic.edu/artworks/16568) | `3c27b499-af56-f0d5-93b5-a7f2f1ad5813` |
| `img/hero/normandy-train.jpg` | *Arrival of the Normandy Train, Gare Saint-Lazare* | Claude Monet | 1877 | [16571](https://www.artic.edu/artworks/16571) | `0f1cc0e0-e42e-be16-3f71-2022da38cb93` |
| `img/hero/great-wave.jpg` | *Under the Wave off Kanagawa* | Katsushika Hokusai | 1830/33 | [24645](https://www.artic.edu/artworks/24645) | `b3974542-b9b4-7568-fc4b-966738f61d78` |
| `img/hero/ballet.jpg` | *Ballet at the Paris Opéra* | Hilaire Germain Edgar Degas | 1877 | [61603](https://www.artic.edu/artworks/61603) | `cb34b0a8-bc51-d063-aab1-47c7debf3a7b` |

Downloaded 2026-12-25 at 600px via the Art Institute of Chicago IIIF
endpoint (`https://www.artic.edu/iiif/2/{id}/full/600,/0/default.jpg`),
which releases these public-domain images under CC0 1.0.

## User imagery

Production pages load player avatars and profile covers only when the API
provides same-origin imagery. Neither is currently emitted by the Nagoya
API (the client-contract avatar URL is an external placeholder host), so
the production UI renders consistent initials avatars and gradient cover
fallbacks instead of fabricating imagery or loading unrelated external
pictures.
