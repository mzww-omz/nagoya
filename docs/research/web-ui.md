# osu!web frontend research (Phase 0)

Reference inspected locally **outside** the Nagoya repository:

- Repository: `https://github.com/ppy/osu-web`
- Pinned inspection revision: `1fc73b8e857e1dba69c10fbf2648960165dd474d`
  (2026-12-24)
- Licence: GNU AGPL-3.0-or-later (the Nagoya repository is also
  AGPL-3.0-only).

This note records **functional observations and information-architecture
findings** from reading the reference templates, stylesheets and React
components. No upstream source, stylesheet, image, logo, illustration,
font file or other asset is copied into Nagoya. The cloned reference
directory is not part of this repository and is not committed.

## 1. What makes the reference work for a rhythm-game community

The reference is not a dashboard. It is a player-facing community
site built around **competitive identity, content discovery and
activity**. Three structural decisions drive most of its usability:

1. **The player is the primary entity.** Profiles, rankings, score
   rows, room hosts and news authors all link back to a user identity.
   The same compact user representation (name, flag, online state,
   avatar) repeats consistently across contexts.
2. **Density is a feature.** Ranking tables, beatmap panels and score
   lists fit many rows on one screen. Vertical rhythm comes from
   thin dividers and alternating surface values rather than large
   padded cards. Important values (pp, accuracy, grade) use tabular
   figures and visually quiet labels.
3. **Every list has a clear next action.** A ranking row opens a
   profile; a beatmap panel opens the beatmapset; a news preview opens
   the post; a room row opens the room. Navigation is shallow and
   contextual (ruleset tabs, sort toggles, country filter, pagination).

## 2. Global shell and navigation

Files inspected: `resources/views/layout/_nav2.blade.php`,
`resources/views/layout/header_mobile/nav.blade.php`,
`resources/views/layout/_header_user.blade.php`,
`resources/views/layout/_popup_user.blade.php`,
`resources/css/bem/nav2.less`,
`resources/js/quick-search/worker.ts` and related components.

Observations:

- **Primary navigation is grouped by task** (home/gameplay,
  community, rankings/beatmaps, help/other), not by backend resource
  names. Each top-level item has a landing route and an optional
  submenu popup. The current section is indicated by a short bar under
  the label, not by a full pill background.
- **The header shrinks when pinned** (`nav2` transitions from a taller
  brand header to a compact pinned bar). The brand mark is a link home;
  the right side groups search, notifications, locale, support and the
  current-user avatar.
- **Search is a first-class global action** opened from the nav rather
  than buried inside a page. The quick-search UI is a focused overlay
  with debounced results grouped by type (beatmapsets, users, teams,
  other modes), keyboard selection and "show more" per section.
- **Account actions live in a compact popup** attached to the avatar:
  profile, account settings, logout. The guest state shows a login
  affordance in the same place.
- **Mobile navigation is a separate, simplified menu** with
  collapsible section groups and the same account actions. It is not
  a squashed desktop row.

Adopted for Nagoya: compact task-oriented top bar, current-section
marker, global search dialog with grouped live results and a
full-results route, avatar/account menu, separate mobile menu with
collapsible sections and Escape/focus handling.

Not adopted: the reference's tall hero header, transitory/festive
header artwork, notification/chat widgets (Nagoya has no browser chat
API), locale switcher, support/store links, official logos and
font files.

## 3. User profiles

Files inspected: `resources/js/profile-page/main.tsx`,
`header.tsx`, `detail.tsx`, `detail-bar.tsx`, `detail-stats-v2/solo.tsx`,
`stats.tsx`, `play-detail.tsx`, `top-scores.tsx`,
`resources/css/bem/profile-detail.less`,
`profile-detail-stats-card.less`, `beatmapset-panel.less`.

Observations:

- The **profile header is identity-first**: cover/theme, large avatar,
  username, group badges and a ruleset switcher. The header is
  visually distinct from the dense data below it.
- Below the header, **competitive statistics form one grouped block**,
  not a grid of independent cards. Primary values (rank, pp, accuracy)
  are large; secondary values (ranked score, play count, total score)
  are smaller rows. The reference avoids placing every metric in its
  own framed card.
- **Ruleset switching is persistent context** for statistics and
  score listings (`osu!`, `taiko`, `catch`, `mania`). Switching changes
  the whole profile view, not just one number.
- **Score rows are compact plays** with the grade at the leading edge,
  beatmap title/artist and difficulty/time in the middle, and
  accuracy/mods/pp at the trailing edge. Rows are full-width and
  separated by subtle background changes; the whole row is clickable.
- Profile sections are ordered/declared by the API (`profile_order`),
  and unavailable sections are omitted rather than rendered broken.
  This is why Nagoya's profile must present only the sections its API
  actually returns (`top_ranks`, `historical`) without inventing rank
  history, medals or level charts.

Adopted for Nagoya: identity header with a subdued placeholder
avatar fallback (no external avatar service), ruleset switcher, one integrated
statistics block with clear primary/secondary hierarchy, dense
performance rows with grade/pp/accuracy/mod/date, listing tabs with
real counts and "show more" pagination, honest empty/absent states.

Not adopted: covers, hue selectors, badges, medals, rank charts,
level bars, friend/message/follow buttons, activity heatmaps or any
statistic the Nagoya API does not store.

## 4. Rankings

Files inspected: `resources/views/rankings/index.blade.php`,
`global.blade.php`, `country.blade.php`, `_main_column.blade.php`,
`resources/css/bem/ranking-page-table.less`,
`ranking-page-table-main.less`.

Observations:

- Rankings are a **large, compact table**, not cards. The rank column,
  country/avatar/username cluster and numeric columns are aligned
  consistently; headers are quiet uppercase labels.
- **Filters and sort controls sit above the table** (ruleset selector,
  country/user filter, performance vs ranked-score sort) and remain
  visually separate from the rows.
- **The sorted column is emphasized**; secondary columns are dimmed
  so the eye lands on the value that defines the ordering.
- Rows remain readable at high density because numeric columns are
  tabular and right-aligned, while the player column takes the
  flexible width and truncates safely.
- Country ranking pages exist upstream, but Nagoya stores no
  country-vs-country aggregate. Nagoya's honest equivalent is the
  supported `?country=XX` **filter** over player rankings, which
  returns `country_rank` per entry while keeping the global rank.

Adopted for Nagoya: filter row above a compact table, ruleset and
ranking-type tabs, optional country-code filter (using the real API
filter), emphasized active sort and leading rank/player columns,
responsive hiding/reflow of secondary columns at narrow widths, real
counts and page controls.

Not adopted: rank-change arrows, grade-count columns, spotlight/user
filters, non-global ranking types or fabricated totals.

## 5. Score listings and score display

Files inspected: `resources/js/profile-page/play-detail.tsx`,
`top-scores.tsx`, `resources/css/bem/score-rank.less`,
`beatmap-scoreboard-table.less`.

Observations:

- Scores are **dense, scannable rows**. Grade is a typographic/colour
  marker at the start; the beatmap identity (title, artist, difficulty)
  is the primary text; accuracy and pp are the strongest numeric
  signals; mods are compact small tokens; date is secondary.
- Grade colours are meaningful and consistent (SS/S/A/B/C/D). The
  numeric hierarchy is accuracy and pp first, raw score/combo later.
- The same score presentation works in profile listings and beatmap
  leaderboards, with the user/rank column added for leaderboards.
- Failed plays are distinguished; listing tabs carry real totals.

Adopted for Nagoya: shared score row component used on profiles and
beatmap details; grade marker, beatmap title/difficulty, accuracy,
mods, pp, raw score, date; leaderboard adds rank and username; mobile
layout keeps grade/title/pp visible and hides less critical columns.
No fake scores, replay buttons without a replay, or invented pp.

## 6. Beatmap browsing and beatmap details

Files inspected: `resources/js/beatmaps/search-content.tsx`,
`search-panel.tsx`, `beatmapset-panel/index.tsx`,
`resources/views/beatmapsets/show.blade.php`,
`resources/css/bem/beatmapset-panel.less`, `beatmapsets.less`.

Observations:

- Browse is a **list/grid of beatmapset panels** with cover art,
  title/artist, mapper, status and difficulty chips (star rating and
  mode colour). Search, filter and sort controls sit above the list.
- The panel is compact: cover provides recognition, text provides
  identity, and the difficulty dots let a player judge suitability
  without opening the set.
- The detail page keeps the set identity (cover, title, artist,
  mapper, status, tags) at the top, then a **difficulty picker and
  per-difficulty statistics** (stars, length, BPM, CS/AR/OD/HP), then
  leaderboard content. Difficulty selection changes the dependent
  content without navigating away.
- The reference uses real cover images. Nagoya has no cover-image
  contract or authorized image set, so Nagoya must not hotlink
  third-party art. A subdued neutral placeholder tile with a small
  waveform mark is the honest original substitute; it accepts an
  optional `src` for future authorized artwork.

Adopted for Nagoya: dense beatmap list with search, ruleset and
status filters backed by real search parameters (`q`, `m`, `s`),
subdued placeholder cover tiles, difficulty chips, detail page with selectable
difficulty, stats grid, tags, and a real leaderboard loaded from
`GET /api/v2/beatmaps/{id}/scores` (web session supported read-only).
Favourites/audio preview/ratings are omitted because the API does not
provide them.

## 7. Multiplayer room discovery

Files inspected: `resources/js/components/room-list.tsx`,
`multiplayer-room.tsx`, `resources/js/stores/room-list-store.ts`,
`resources/views/multiplayer/rooms/show.blade.php`,
`resources/css/bem/multiplayer-room.less`, `room-list.less`.

Observations:

- Rooms are **rows/cards with a strong status signal** (active /
  ending soon / ended), room name, host, participant count, map count
  and difficulty range. The list is a simple vertical stack with
  generous hit targets, not a dense table.
- Room detail is a normal page with metadata, playlist/beatmap context
  and leaderboard/ranking information. The visual language stays
  consistent with rankings.
- Nagoya rooms are ephemeral and the API exposes `name`, `host`,
  `type` (playlists/head-to-head/team-versus), `status`, participant
  counts, queue mode, playlist items and timestamps. There is no cover
  or difficulty-range contract; Nagoya shows what exists.

Adopted for Nagoya: room browser with playlist/realtime and status
filters, compact room rows with status/type/host/participants/map
count, room detail with playlist items resolved through the batch
beatmap endpoint and real room leaderboard. No fabricated covers,
room chat, or join actions that the web contract does not support.

## 8. News

Files inspected: `resources/views/news/index.blade.php`,
`resources/js/news-index/main.tsx`, `post-item.tsx`,
`resources/js/news-sidebar/main.tsx`, `month-listing.tsx`, `years.tsx`.

Observations:

- News index is a **reading list with an archive sidebar**: year
  selector, month-grouped post titles and a main column of post
  previews (title, author, date, excerpt, "read more").
- Post pages use a constrained reading measure, clear title/meta
  block and a rendered markdown body. Sidebar months expand/collapse
  and mark the current post.
- Nagoya's API returns `news_posts`, `news_sidebar` (`years`,
  `current_year`, per-year posts) and a cursor object; the body is
  stored markdown with no HTML pipeline. The frontend must render
  markdown safely on the client without injecting raw HTML.

Adopted for Nagoya: dedicated `/news` index (previously missing),
year filter from the real sidebar years, expandable month groups,
preview list with "load more" cursor pagination, article page with
safe client-side markdown rendering, reading measure and back links.
No images, edit links, or fake reactions.

## 9. Account settings and moderation

Files inspected: `resources/views/accounts/edit.blade.php` and the
`_edit_*` partials, `resources/css/bem/account-edit.less`,
`account-edit-entry.less`.

Observations:

- Settings is **sectioned by task** (profile, avatar, password,
  sessions, etc.), with a left section rail and right-aligned form
  entries. Inputs are labelled and read-only values are visually
  distinct from editable ones.
- Dangerous actions (logout/session revocation) are separated from
  routine settings.
- Nagoya's web contract only supports profile identity read-out,
  country code, password change, session listing/revocation, logout
  and logout-all. The moderation API is moderator-gated.

Adopted for Nagoya: task-grouped settings layout with clear section
labels, descriptor text, inline success/error notices, session table
with current-session emphasis and per-session revoke, danger zone
for global logout, and an unauthenticated gate with a login link.
Administration stays at `/mod` with a distinct, clearly separated
workspace and server-enforced role checks.

## 10. Typography, colour and responsive conventions

- Font stacks are broad with Japanese/system fallbacks; numbers use
  tabular figures so columns do not jitter.
- Dark surfaces are layered neutral grays with one strong accent for
  actions/active state; semantic colours (green/amber/red) are limited
  to statuses and grades.
- Layout uses fluid page gutters and breakpoints; tables become
  scrollable or hide lower-priority columns on small screens; mobile
  nav is a dedicated menu.
- Spacing is systematic and tight; border radii are small for data
  surfaces and larger only for highly interactive pills/cards.
- Focus states and hover feedback are always present; content is
  keyboard reachable.

## 11. Nagoya design translation

Nagoya keeps the **information hierarchy and density** learned above
but uses an original, section-aware identity:

- **Section theme architecture:** each major area inherits a hue token
  and derives canvas, surface, raised surface, interactive surface,
  border, text hierarchy, accent, hover and selected tokens from the
  same HSL family — home violet, beatmaps sky blue, players rose,
  rankings mint, multiplayer indigo, news amber, settings muted
  neutral, status teal. Shared components automatically adapt.
- **Gameplay semantics stay constant:** difficulty, grade, ruleset
  and status colours are semantic tokens independent of section hue,
  so a score row or difficulty badge keeps its meaning everywhere.
- **Restrained typography:** `LINE Seed JP` first for Japanese
  coverage, clean sans fallbacks, DIN-style system stacks for tabular
  numbers; moderate weights and normal sentence-case labels (no
  uppercase letter-spaced eyebrows).
- **Connected composition:** consistent page width and headers,
  connected list/table surfaces with row dividers, and cards only for
  genuinely independent grouped content; no per-section decorative
  gradients or heavy shadows.
- **Honest fallbacks:** because the API exposes no authorized cover or
  avatar URLs through the web contract, subdued consistent placeholder
  tiles/avatars are used; the components accept image `src` for future
  authorized assets. No official artwork or oversized initials.
- **Component-first:** all pages consume `web/src/lib/ui/` components;
  a development-only gallery at `/dev/ui` demonstrates themes, states,
  variants and responsive layouts.
- Every displayed figure comes from a real API response; loading,
  empty, unauthenticated and error states are explicit.

## 12. Follow-up research: warmth, friendliness and community feel

A second inspection pass focused on why osu!web feels approachable
rather than administrative:

- **Shape language:** interactive buttons and panels use generously
  rounded corners and pill-shaped badges/toggles (`btn-osu-big` has
  rounded variants; `multiplayer-room`, covers and cards round to
  10–20px). Data tables sit inside softly rounded row bands rather
  than hard grid boxes.
- **Colour as identity, not decoration:** each ruleset, grade,
  difficulty and beatmap status has a recognisable colour role.
  Difficulty stars and difficulty chips are colourful at a glance;
  grade markers (SS/S/A/B/C/D) are visually distinct; cover tiles add
  splashes of colour to browsing pages.
- **People and content first:** avatars, player names, beatmaps and
  news are the visual anchors. Infrastructure metrics are not part
  of the community home; server/technical information lives on
  status/operations surfaces.
- **Soft layering and motion:** raised panels use subtle contrast
  shifts and gentle shadows; hover transitions are short (about
  100–150 ms) and tactile (slight lift, brighter border, softened
  surface), not abrupt or noisy.
- **Friendly typography:** headings are strong but not oversized
  marketing statements; labels are short and human; Japanese text
  relies on a broad CJK-capable stack with rounded/system fallbacks.
- **Cover-heavy browsing:** beatmap panels pair artwork with a
  compact title/artist/mapper line and difficulty chips; profiles
  use a banner/cover area with an overlapping avatar rather than a
  flat table header.

### Nagoya translation for this direction

- **Palette:** section-hue-derived low-saturation dark surfaces with
  more expressive section accents (violet sky rose mint indigo amber,
  muted neutral settings/status); gameplay data colours stay
  meaningful across every theme.
- **Shape:** modest 6–12px radii, pill status/difficulty indicators,
  flat surface hierarchy, thin dividers, restrained interactive
  transitions; no arbitrary page-specific gradients/shadows.
- **Artwork honesty:** Nagoya's API and local beatmap provider do not
  serve third-party cover art or uploaded avatar URLs through the web
  contract. The frontend uses subdued consistent placeholders with an
  optional `src` hook for authorized artwork, never artificial album
  covers or oversized initials.
- **Homepage:** immediate content-first composition — news, beatmap
  discovery, recent plays, online presence, top players and rooms;
  server version, storage, uptime and probes live only on `/status`.
- **Motion:** short functional hover/focus transitions and reduced
  motion support; no decorative animation.

## 13. Component research and library

See [osu-web-components.md](osu-web-components.md) for the dedicated
source-level component research (beatmap cards, ranking rows, score
rows, page headers, navigation, tabs, pagination, buttons, difficulty/
ruleset/grade indicators, avatars, flags, profile elements, article
layouts, tooltips and dropdowns) and its mapping to
`web/src/lib/ui/`. The development-only gallery at `/dev/ui` proves the
library and theme inheritance before page integration.

## 14. Licence considerations

`ppy/osu-web` is AGPL-3.0-or-later. Nagoya is AGPL-3.0-only. Because
this work only uses independently written Svelte components informed
by functional observations, no upstream code is incorporated and no
upstream licence headers or notices need to be carried into Nagoya
source files. The reference clone remains outside the repository.
All Nagoya-created components remain under the repository's
AGPL-3.0-only licence. No upstream images, icons, logos, fonts,
illustrations, music or other assets are used. The synthetic beatmaps
used for local visual verification are generated by Nagoya's own
`tools/make-test-beatmap` script.
