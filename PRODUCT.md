# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Production application: existing SvelteKit 2 + Svelte 5 + TypeScript
static SPA in `web/`, talking to the Rust backend through
`web/src/lib/api.ts`. Current milestone: the approved component gallery
(`web/prototype/`) is frozen as the visual reference and implemented as the
production frontend (typed Svelte components + real API pages, cookie
sessions, CSRF protection, same-origin deployment). Static gallery and
production app share one token source (`web/src/lib/styles/tokens.css`).

## Users

osu!stable and osu!lazer players and community members using Nagoya's
website in a desktop or mobile browser. They already know rhythm-game
community conventions and expect to scan beatmaps, rankings, scores and
profiles densely and quickly.

## Product Purpose

Nagoya is an independent, fully open-source (AGPL-3.0-only)
interoperability server for osu!stable and osu!lazer. The website is the
server's first-party community and account surface. Its interface should
feel immediately familiar to rhythm-game community members while carrying
its own recognizable Nagoya identity.

## Positioning

One Rust backend serves both game clients and the web platform. The
website is community-run and independent: not osu!, not ppy, no official
branding, no copied official interface or protected assets.

## Operating Context

- Existing routes, data contracts and constraints are documented in
  `web/README.md`, `web/src/lib/api.ts`, `docs/adr/0020-web-platform-foundation.md`
  and `docs/research/web-ui.md`.
- Source-level reference: local `ppy/osu-web` clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754`, plus public pages of
  `https://osu.ppy.sh` inspected locally for rendered design language.
  Used for functional and visual study only; no upstream code,
  stylesheet, image, icon, logo, font or asset is copied into Nagoya.
- Two earlier prototypes were rejected in visual review: "Beat Sheet"
  (editorial/gig-poster) and a neutral dark component gallery that read
  as a developer dashboard. Both directions were discarded.
- The owner's current direction: osu!web is the primary design
  reference. Nagoya should feel familiar and coherent, not visually
  novel for its own sake.

## Capabilities and Constraints

- **Current scope:** production pages built from the approved seven
  components: home, player profile, beatmap browser/details, rankings,
  multiplayer rooms, news listing/article, login/registration, account
  settings + sessions, moderation, server status and error pages. The
  component gallery stays available for development/regression.
- **Out of scope:** promotional copy, brand campaigns, new design
  directions, unrelated backend changes.
- **Required design principles:** friendly rounded typography;
  contextual section colours that inherit through the entire component;
  layered tinted surfaces; compact density; soft shapes; expressive
  gameplay indicators; minimal visible borders; natural hover and
  selection states.
- **Required component corrections:** navigation integrated with the
  page background using the owner-supplied Nagoya logo; compact theme-aware
  page header without redundant descriptions; confident tabs with softly
  themed inactive labels; cover-led beatmap cards with edge-case coverage;
  individually rounded, selectable ranking rows with flags and avatars;
  expressive grade medals and fixed-column score rows; soft pagination.
- **Craftsmanship pass (provisional direction accepted):** intentional
  Quicksand (display/numerals) + Nunito (body/meta) pairing; fixed-width
  score stats and mods; table-layout ranking columns with no nested scroll;
  crisp four-panel hero collage with pinned solid theme header; per-theme
  surface saturation; readable contrast across all five themes.
- **Explicitly prohibited:** inventing unrelated visual philosophies,
  neutral grey-only theming, uppercase enterprise table headers,
  decorative monospace, excessive outlined controls, decorative
  waveforms, artificial album artwork, generic dashboard look.
- **Assets:** cover artwork uses six public-domain / CC0 works from the
  Art Institute of Chicago (four also appear in the hero collage); flags use
  MIT-licensed `lipis/flag-icons`; interface, ruleset, mod and
  grade-category icons use Font Awesome Free 6.7.2 Solid (CC BY 4.0) only;
  player avatars use DiceBear Lorelei (CC0 1.0); type is self-hosted
  Quicksand + Nunito (SIL OFL 1.1 each). The circular `nagoya` logo is the
  owner-supplied `~/Downloads/nagoya.svg`, committed unchanged as
  `assets/img/nagoya-logo.svg` and used for nav + favicon. Full credits in
  `web/prototype/assets/CREDITS.md`. No hand-drawn interface icon set is
  authored.
- **Fixtures:** all players, scores, beatmaps, counts and metadata are
  synthetic and labelled. Beatmap fixtures include a long title, four
  rulesets, nine difficulties and missing artwork; score fixtures include
  2/1/3/0 mods across S/SS/A/F grades.
- **Decision gate:** owner approved the component gallery; production
  implementation proceeds from it without redesigning the language.

## Brand Commitments

- Name: Nagoya. Independent, community-minded, friendly and practical.
- Owner-supplied Nagoya mark and wordmark; no osu! logo, pink brand, Torus
  font, official mode/grade artwork or replica of the official layout.
- Gameplay colours carry real meaning: status, difficulty, grade, mods.

## Evidence on Hand

- `docs/research/web-design-direction.md`: source-level study and
  component mapping.
- `web/prototype/assets/CREDITS.md`: cover, flag, font, icon, avatar and
  brand-logo provenance.
- `web/prototype/`: review build, screenshots for five themes and mobile.
- `web/src/lib/api.ts`: authoritative typed API surface for future
  production work.

## Product Principles

1. **Familiar before original.** Use the conventions rhythm-game players
   already know, then carry Nagoya identity through mark, type and
   details.
2. **One hue, one room.** A section theme changes every component's
   surfaces, text tints, interactive states and accents together.
3. **Gameplay colours mean gameplay.** Status, difficulty, grades and
   mods are semantic; section colours never decorate data.
4. **Dense but soft.** Compact type and rows with rounded, tinted
   surfaces and minimal borders.
5. **Review before rollout.** No homepage or production migration until
   the owner approves the component direction.

## Accessibility & Inclusion

No formal project standard is recorded. The review build targets
contrast-checked UI text and controls, keyboard-operable tabs, ranking-row
selection, menus and pagination, visible focus, semantic table/grid
structure and layouts down to 390px with no horizontal overflow or nested
scrollbars.
