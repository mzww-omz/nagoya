# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Production application: existing SvelteKit 2 + Svelte 5 + TypeScript
static SPA in `web/`, talking to the Rust backend through
`web/src/lib/api.ts`. Current milestone: a standalone static component
review build in `web/prototype/` served by the already-installed Vite.
No backend connection, no new dependencies, no production SvelteKit
changes.

## Users

osu!stable and osu!lazer players and community members using Nagoya's
website in a desktop or mobile browser. They scan standings, scores,
beatmap metadata, profiles, news and account tools quickly, often while
comparing many numeric values at once.

## Product Purpose

Nagoya is an independent, fully open-source (AGPL-3.0-only)
interoperability server for osu!stable and osu!lazer. The website is the
server's first-party community and account surface. Its interface must
feel like a rhythm-game community site and remain dense, readable and
practical to use.

## Positioning

One Rust backend serves both game clients and the web platform. The
website is community-run and independent: not osu!, not ppy, no official
branding, no copied official interface or protected assets.

## Operating Context

- Existing routes, data contracts and constraints are documented in
  `web/README.md`, `web/src/lib/api.ts`, `docs/adr/0020-web-platform-foundation.md`
  and `docs/research/web-ui.md`.
- Source-level reference: local `ppy/osu-web` clone at
  `110e9d0f66cfa0ae685b3674d9d152dd7174e754` (earlier research note pins
  `1fc73b8e857e1dba69c10fbf2648960165dd474d`). Used for functional and
  visual study only; no upstream code, stylesheet, image, icon, logo,
  font or asset is copied into Nagoya.
- The previous "Beat Sheet" prototype direction was rejected in visual
  review and discarded. The current milestone starts the component
  system again from the user's pinned direction.

## Capabilities and Constraints

- **Approved current scope:** build only seven shared components and
  display them together in a single component gallery page:
  1. Global navigation
  2. Page header
  3. Section tabs
  4. Beatmap card
  5. Ranking row
  6. Score row
  7. Pagination
- **Explicitly out of scope:** homepage, marketing or promotional copy,
  brand campaigns, full-site redesign, backend integration, production
  page migration, new decorative artwork or game assets.
- **Pinned visual direction:** dark, low-saturation surfaces;
  section-specific color themes; compact typography; familiar community
  navigation; consistent reusable components; content-oriented layouts;
  restrained borders and decoration; meaningful gameplay-specific colors.
- **Explicitly prohibited:** cream or beige backgrounds, neon editorial
  aesthetics, brutalism, oversized headlines, marketing heroes,
  decorative waveforms, decorative numbering, artificial album artwork,
  monospace typography as decoration, slogans, excessive badges, generic
  SaaS dashboards and invented visual gimmicks.
- **Fixtures:** every player, beatmap, score and count in the review
  build is a clearly labelled synthetic development fixture.
- **Decision gate:** stop after the seven-component gallery and request
  visual review. Do not proceed to other pages or backend integration
  until the owner approves.

## Brand Commitments

- Name: Nagoya. Independent, community-minded, practical.
- No osu! pink, official logos, official mode or grade artwork, official
  fonts, or a replica of the official osu!web interface.
- Gameplay-specific colors must mean something: difficulty rating, grade,
  mod category, beatmap status, ruleset.

## Evidence on Hand

- `references/osu-web/` source-level reference clone (not committed).
- `docs/research/web-design-direction.md`: current source-file study and
  component decisions.
- `web/src/lib/api.ts`: authoritative typed API surface; real capabilities
  and fields the future components must respect.
- `web/prototype/`: seven-component review build and screenshots.
- No authorized beatmap cover art or player avatar assets are required
  for this milestone; beatmap cards use metadata and difficulty spectrum
  instead of artwork.

## Product Principles

1. **Community site, not a showcase.** Components serve players scanning
   real competitive and catalogue information.
2. **Compact and scannable.** Dense rows, clear numeric alignment and a
   small type scale beat decorative hierarchy.
3. **Theme by section, colour by meaning.** Section hues change context;
   gameplay colours stay reserved for gameplay semantics.
4. **Reusable and honest.** One vocabulary across navigation, tabs, rows
   and cards; synthetic fixtures and unsupported features are labelled.
5. **Restraint over gimmicks.** Borders, spacing, typography and states
   carry the design; no campaign concepts or invented ornaments.

## Accessibility & Inclusion

No formal standard is recorded for the project. This review build targets
semantic landmarks, keyboard-operable tabs/menus/pagination, visible
focus, contrast-checked text and controls, and responsive layouts down to
a 390px phone viewport.
