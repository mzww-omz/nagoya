# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Existing application: SvelteKit 2 + Svelte 5 + TypeScript, static
adapter, talking to the Rust backend through `web/src/lib/api.ts`.
Approved for this milestone: an isolated static HTML/CSS/JS prototype in
`web/prototype/`, served locally by the already-installed Vite, with no
backend connection and no new dependencies. Production page migration is
out of scope until the visual direction is approved.

## Users

osu!stable and osu!lazer players and community members visiting the
Nagoya server's website in a desktop or mobile browser. They come to
check their standing, look up other players, browse beatmaps, read
server news and announcements, sign in or register, manage their
account, or check server status. Moderators and administrators use a
separate, role-gated workspace.

## Product Purpose

Nagoya is an independent, fully open-source (AGPL-3.0-only)
interoperability server for osu!stable and osu!lazer. The website is the
server's first-party community and account surface: player profiles,
global rankings, beatmap discovery, news, authentication, settings,
status and moderation. Success means a player can read the competitive
and community information they came for quickly, and trust that every
number shown comes from the real server.

## Positioning

One Rust backend serves both game-client protocol traffic and the web
platform through the same shared domain services. The site is
community-run and independent: it is not osu! or ppy, carries no
official branding, and must never imitate the official interface or
borrow protected assets.

## Operating Context

- Existing routes and contracts are documented in `web/README.md`,
  `web/src/lib/api.ts`, `docs/adr/0020-web-platform-foundation.md` and
  `docs/research/web-ui.md`.
- The reference study of `ppy/osu-web` is functional and visual
  research only; no upstream source, stylesheet, image, logo, font or
  other asset is copied into Nagoya.
- This milestone is a design prototype. It uses clearly labelled
  synthetic development fixtures, does not call the backend, and does
  not migrate production pages.
- Real data contracts already support: server status, news, rankings
  (ruleset, performance/score, page, optional country filter), user
  profiles and per-user score listings (best, recent, firsts, pinned),
  beatmapset search and details, registration, cookie sessions,
  password and country settings, session management, and
  moderator-gated moderation.
- The API has no contract for favourites, audio previews, chat,
  medals, rank history, level bars, teams, beatmap packs, comments,
  followers, replays without a replay, or arbitrary cover images.
  These must not be presented as working features.

## Capabilities and Constraints

- **Approved prototype scope:** global navigation, homepage, beatmap
  browser, player profile, rankings, and a component gallery covering
  page headers, tabs, buttons, pagination, beatmap cards, ranking rows,
  score rows, difficulty indicators, grade indicators and player
  identities.
- **Feature honesty:** stay strictly within features Nagoya actually
  exposes today. Unsupported actions are absent or clearly disabled.
- **Fixtures:** all names, players, scores, beatmaps, counts, news and
  server figures in the prototype are synthetic development fixtures
  and are visibly identified as such. They are not real player data or
  compatibility claims.
- **Artwork:** synthetic beatmap covers and player emblems are original
  authored artwork derived from fixture identities. No official assets,
  hotlinked art, or generic initial-only avatars.
- **Preservation:** existing API client, authentication logic,
  TypeScript models, routes and the existing frontend branch remain
  intact. The prototype starts a new visual foundation rather than
  restyling the rejected UI.
- **Decision gate:** implementation stops after the prototype. Backend
  integration and production page migration wait for explicit owner
  approval of the visual direction.

## Brand Commitments

- Name: **Nagoya**. The tone is independent, community-minded, playful
  where rhythm-game culture invites it, and never corporate or
  infrastructure-flavoured.
- No osu! pink, official logos, official rank badges, official fonts,
  or a replica of the official osu!web interface.
- The design must be original to Nagoya, cohesive across data-dense
  screens and community-facing pages, and visibly crafted rather than
  assembled from generic SaaS patterns.

## Evidence on Hand

- `docs/research/web-ui.md`: functional observations from
  `ppy/osu-web` at commit `1fc73b8e857e1dba69c10fbf2648960165dd474d`
  (local clone revision `110e9d0f66cfa0ae685b3674d9d152dd7174e754`).
- `web/src/lib/api.ts`: the authoritative typed API surface and models.
- `web/src/lib/auth.ts`, `web/src/lib/format.ts`: session and formatting
  helpers to retain.
- `docs/adr/0020-web-platform-foundation.md`: backend and frontend
  architecture decision.
- Existing frontend routes and `web/src/app.css`: evidence of required
  functions and an explicit anti-reference for the rejected visual
  direction.
- No authorized beatmap cover art, player avatars, or real public
  dataset exists for this prototype; fixtures and original artwork must
  fill that gap.

## Product Principles

1. **Player and community first.** Profiles, rankings, beatmaps and
   news read as one connected community site, not as an admin console.
2. **Dense but breathable.** Show many rows and real comparisons without
   drowning them in cards or decorative chrome.
3. **Every figure is honest.** Never invent capabilities, ranks, scores
   or imagery; label synthetic prototype material clearly.
4. **Craft over trend.** Build a recognisable Nagoya language from
   rhythm-game culture and editorial data design, not from a SaaS
   component kit.
5. **One shared system.** The same identity, row, chip, button and
   surface vocabulary appears everywhere so the five pages feel like
   one product.

## Accessibility & Inclusion

No formal accessibility standard has been agreed for Nagoya's web
platform. The prototype must still provide semantic landmarks, visible
keyboard focus, labelled controls, sufficient text contrast, reduced
motion support and responsive layouts down to a phone viewport.
