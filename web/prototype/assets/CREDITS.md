# Asset credits and licenses

## Beatmap cover artwork (public domain / CC0)

The prototype has no Nagoya-uploaded beatmap covers. To evaluate cover-led
beatmap cards with real, authorized artwork, six public-domain works from
the Art Institute of Chicago were downloaded as 600px-wide IIIF JPEGs. The
Art Institute of Chicago releases these public-domain images under CC0 1.0.
Each is mapped to an invented synthetic beatmapset for this review build;
the mapping is fictional and is not an official beatmap cover.

| Local file | Artwork | Artist | Date | Art Institute object | Image ID |
|---|---|---|---|---|---|
| `img/covers/water-lilies.jpg` | *Water Lilies* | Claude Monet | 1906 | [16568](https://www.artic.edu/artworks/16568) | `3c27b499-af56-f0d5-93b5-a7f2f1ad5813` |
| `img/covers/normandy-train.jpg` | *Arrival of the Normandy Train, Gare Saint-Lazare* | Claude Monet | 1877 | [16571](https://www.artic.edu/artworks/16571) | `0f1cc0e0-e42e-be16-3f71-2022da38cb93` |
| `img/covers/great-wave.jpg` | *Under the Wave off Kanagawa* | Katsushika Hokusai | 1830/33 | [24645](https://www.artic.edu/artworks/24645) | `b3974542-b9b4-7568-fc4b-966738f61d78` |
| `img/covers/ballet.jpg` | *Ballet at the Paris Opéra* | Hilaire Germain Edgar Degas | 1877 | [61603](https://www.artic.edu/artworks/61603) | `cb34b0a8-bc51-d063-aab1-47c7debf3a7b` |
| `img/covers/yellow-dancers.jpg` | *Yellow Dancers (In the Wings)* | Hilaire Germain Edgar Degas | 1874–76 | [18951](https://www.artic.edu/artworks/18951) | `8fe022ba-e358-5cda-aa70-d96edd0b4f20` |

Source API: `https://api.artic.edu/api/v1/artworks/{id}` and image endpoint
`https://www.artic.edu/iiif/2/{image_id}/full/600,/0/default.jpg`.
Downloaded 2026-12-25. Replace these fixtures with Nagoya's own authorized
covers before production use.

## Country flags

`img/flags/{jp,kr,de,us,br}.svg` are from
[`lipis/flag-icons`](https://github.com/lipis/flag-icons) (MIT License).
The license text is in `img/flags/LICENSE-flag-icons.txt`.

## Typography

- `fonts/quicksand-latin.woff2` is the Latin variable subset of **Quicksand**
  (weights 400–700), fetched from Google Fonts on 2026-12-25. Licensed under
  the SIL Open Font License 1.1 (`fonts/OFL-Quicksand.txt`). Quicksand is the
  display face for brand, titles, navigation, interactive labels and
  statistics; it also appears in osu!web's locale font stack (Vietnamese
  fallback).
- `fonts/nunito-latin.woff2` is the Latin variable subset of **Nunito**
  (weights 400–800), fetched from Google Fonts on 2026-12-25. Licensed under
  the SIL Open Font License 1.1 (`fonts/OFL-Nunito.txt`). Nunito carries body
  copy, descriptions, metadata, mapper lines and table headings, giving a
  rounded humanist counterpoint to Quicksand's geometric display voice.

## Interface icons

`js/icons.js` embeds the path data of **Font Awesome Free 6.7.2 Solid**
icons (Fonticons, Inc.), the same icon family osu!web uses. Icons are
licensed CC BY 4.0. The full Font Awesome Free license and attribution are
in `FONT-AWESOME-LICENSE.txt` and the header of `js/icons.js`.

Used icons: magnifying-glass, bell, bars, xmark, chevron-down, chevron-left,
chevron-right, user, gear, right-from-bracket, layer-group, music,
circle-dot, drum, apple-whole, keyboard, crown, medal, shield-halved, star,
certificate, bolt, ban, eye-slash, gem, forward-fast, hourglass-half, feather,
lightbulb, play, face-smile, minus, ellipsis.

## Player avatars

`img/avatars/{sora,kuro,hana,tidal,nori,mizu}.svg` are generated with the
**DiceBear Lorelei** avatar style (`https://api.dicebear.com/9.x/lorelei/svg`),
licensed **CC0 1.0 Universal** (public domain dedication). Seeds and
background colours are synthetic fixture choices; each SVG carries DiceBear's
embedded license metadata.

## Nagoya logo

The circular `nagoya` wordmark logo is the owner-supplied
`~/Downloads/nagoya.svg`, committed unchanged as `img/nagoya-logo.svg` and
used in both the global navigation and the favicon. It is original Nagoya
branding, AGPL-3.0-only with the rest of Nagoya. No hand-drawn interface icon
set is used; all interface icons come from Font Awesome Free above.
