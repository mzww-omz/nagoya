# osu!web component research (source-level)

Reference repository inspected outside Nagoya:
`/Users/agemizu/osu-web-research` (ppy/osu-web, revision
`1fc73b8e857e1dba69c10fbf2648960165dd474d`, AGPL-3.0-or-later).

This is a source-level study of the reusable component system — file
paths, structure, hierarchy, theme inheritance, typography, spacing,
states, responsive behaviour and cross-page reuse. No upstream code or
assets are copied into Nagoya.

## 1. Component system overview

osu!web is a server-rendered Laravel application with React islands
compiled through webpack; styles are BEM-flavoured Less files under
`resources/css/bem/` named after the component block. Components pull
colour through CSS custom properties (`--hsl-*`, `--bg`, `--colour`,
`--bg-default`) inherited from the page/section, so the same React or
Blade component adapts when placed in a different section (rankings,
beatmaps, profile, news). Page-level section colour comes from
`section_to_hue_map()` in `helpers.php`, which sets `--hue` and derived
`--hsl-*` values on the body; section-specific components then define
local custom properties from those tokens.

Key shared files:

- `resources/css/variables.less` — spacing, radii, header heights,
  avatar/cover sizes, z-indexes and screen breakpoints.
- `resources/css/colors.less` — base hues, semantic palette and
  per-section HSL custom properties (`--hsl-b*`, `--hsl-c*`, `--hsl-h*`).
- `resources/css/bem/` — one block per component, modifiers using
  `&--modifier` and elements using `&__element`.
- `resources/views/layout/` and `resources/views/objects/` — Blade
  layout/UI objects that React components reuse.
- `resources/js/components/` — cross-page React primitives; feature
  folders (`profile-page/`, `beatmaps/`, `beatmapsets-show/`,
  `news-index/`, `news-show/`, `multiplayer/`) compose them.

## 2. Beatmap preview cards

Sources:

- `resources/js/beatmapset-panel/index.tsx` (`BeatmapsetPanel`,
  `BeatmapDot`, `BeatmapDots`, `StatsItem`)
- `resources/js/components/beatmapset-cover.tsx`
- `resources/views/objects/_beatmapset_cover.blade.php`
- `resources/css/bem/beatmapset-panel.less`
- `resources/css/bem/beatmapset-cover.less`

Structure: a cover layer (`BeatmapsetCover` with CSS default cover
`--bg-default` when artwork is unavailable), an info column
(title → artist → source → mapper), a difficulty/stat strip
(`BeatmapDot`s coloured by `getDiffColour(rating)`, play count,
favourites, status/date), a play overlay area and an expandable mobile
action row. Artwork is rendered through `image-set` with a fallback
default image so layout does not collapse while real covers load.

Hierarchy/typography: title is the strongest line; artist and mapper
are single-line ellipsized secondary rows; stats use small numeric
figures; badges are tiny modifiers (`beatmapset-badge`).

Theme: panel background is derived from `--hsl-b*`; difficulty dot
colour comes from the shared difficulty ramp (`utils/beatmap-helper`),
not section hue.

Interaction/responsive: desktop shows the hover/play overlay + stats
inline and a beatmaps popup on hover; mobile collapses into a compact
row with a dedicated expand button and click-outside dismissal.
Reused in beatmap search, home/landing, profile beatmapsets, room
playlists and search results.

## 3. Ranking rows

Sources:

- `resources/views/rankings/global.blade.php`,
  `country.blade.php`, `_main_column.blade.php`
- `resources/css/bem/ranking-page-table.less`,
  `ranking-page-table-main.less`
- `resources/js/components/ranking-country-filter.tsx`,
  `ranking-user-filter.tsx`, `ranking-variant-filter.tsx`

Structure: a `<table class="ranking-page-table">` with per-cell
`ranking-page-table__column`; the main column is assembled by
`_main_column.blade.php` — flag link, optional avatar, username link
(with `js-usercard` tooltip hook). Rank change icons use a colour/icon
map; numeric cells get `--dimmed` unless they are the active sort.

Typography/spacing: table headers are quiet muted labels, cells use
tight `6px 5px` padding, small radii on end cells, row background
varies on hover, tabular numbers, `min-width: 200px` for the player
column and truncation for long names.

Theme: rows use `--hsl-b3/b4`; filtered/active states use section
hover tokens. Responsive: horizontal scroll/compact grids via
`ranking-page-grid*` variants; dense tables stay inside page width.

Reuse: the same main-column partial is included for global and
country rankings; filters are separate composable components.

## 4. Score and best-performance rows

Sources:

- `resources/js/profile-page/play-detail.tsx`,
  `play-detail-list.tsx`, `score-replay-stats-entry.tsx`
- `resources/js/beatmapsets-show/scoreboard/table-row.tsx`,
  `top-card.tsx`
- `resources/css/bem/play-detail.less`, `score-rank.less`

Structure: `PlayDetail` is an anchor-based row: background link,
leading grade badge (`score-rank`), beatmap title/artist and
difficulty/time block, trailing accuracy + weighted pp + mods chips
(`components/mods.tsx`) + pp value + optional action menu. On desktop
it splits into top/bottom visual groups with CSS custom properties for
backgrounds; on mobile it collapses into a compact two-line row.

Hierarchy: grade is the visual anchor; title is most prominent text;
accuracy and pp are weighted numbers; raw metadata (combo, time) is
muted; mods are compact capsules. Reuse: the same rank/grade visual
(`score-rank`) appears in profile plays, beatmap leaderboards, match
history and wrapped summaries; mods are always `Mods`/`mod` pills.

## 5. Page headers

Sources:

- `resources/views/layout/_page_header_v4.blade.php`
- `resources/js/components/header-v4.tsx`
- `resources/css/bem/header-v4.less`, `header-nav-v4.less`

Structure: `HeaderV4` renders a themed header with optional background
image, title row (icon + page title + appended content such as ruleset
tabs) and an optional link bar (`header-v4__row--bar`) using
`header-nav-v4`; mobile renders a `<select>`-equivalent dropdown via
`header-nav-mobile`. Title/section colour is passed in via `theme` and
CSS vars; background image is optional and darkened/blurred for
profile/beatmap pages.

Typography/spacing: title ~1.25rem on desktop, 55px title row,
section tabs as horizontal links with active underline and count
badges; horizontal gutters come from global `gutter-v2` variables.

## 6. Global navigation

Sources:

- `resources/views/layout/_nav2.blade.php`
- `resources/views/layout/_header_user.blade.php`,
  `_popup_user.blade.php`
- `resources/css/bem/nav2.less`
- `resources/js/components/quick-search-button.tsx`,
  `resources/js/quick-search/*`

Structure: `nav2` is a flex row with a logo column, section menu
columns that each open a `simple-menu` popup of sub-links, a quick
search button, right-side icon columns (social/support/locale/
notifications) and an avatar column which opens a user menu popup
(profile, settings, logout). Active section shows a short underline
bar (`nav2__menu-link-bar`). It shrinks when pinned via CSS custom
properties/classes (`js-header-is-pinned`) transitioning height/
avatar size.

Theme: nav uses a dark translucent/section-matched background and
white/pink/grey text; hover reveals white text and a yellow accent bar.
Responsive: `nav2` is desktop-oriented; mobile has a separate
navigation (see below).

## 7. Compact navigation

Sources:

- `resources/views/layout/header_mobile/nav.blade.php`
- `resources/views/layout/_header_mobile.blade.php`
- `resources/views/layout/_sticky_header.blade.php`
- `resources/css/bem/sticky-header.less`, `sticky-header-breadcrumbs.less`
- `resources/js/core/sticky-header.ts`

Structure: mobile navigation renders each primary section as a
collapsible row with chevron icons and a nested submenu list, plus
locale/account sections. On scroll, a separately rendered sticky
header is cloned/synced (`js-sync-height--target`) to show compact
breadcrumbs/content once the main header leaves the viewport.

Interaction: chevrons rotate between closed/open states; menu closes
on link click; sticky header uses absolute→fixed layering with
measured synchronized heights. Spacing is tighter than desktop and
targets full-width touch rows.

## 8. Section tabs

Sources:

- `resources/views/layout/_page_header_v4.blade.php` (`header-nav-v4`)
- `resources/css/bem/header-nav-v4.less`
- profile extra tabs: `resources/js/components/profile-page-extra-tab.tsx`,
  `profile-page-extra-section-title.tsx`
- `resources/views/objects/_ruleset_selector.blade.php`

Structure: `header-nav-v4` is a `<ul>` in the header bar; items are
links (or spans when disabled) with an `--active` modifier, optional
count badges and a subtle fake-bold technique to prevent layout shift.
Breadcrumb variant uses `<ol>`. The profile uses draggable/sortable
extra tabs with sticky positioning and an overflow menu.

Theme: tab links inherit section background; active text is white/ink
with underline created via border/background variables. Responsive:
on mobile the same links render inside a dropdown toggle labelled with
the active tab.

## 9. Pagination

Sources:

- `resources/views/objects/_pagination_v2.blade.php`
- `resources/css/bem/pagination-v2.less`
- `resources/js/beatmaps/paginator.tsx` /
  `resources/js/components/show-more-link.tsx`

Structure: `pagination-v2` is a centred flex `<nav>` with previous
link, numbered page links (first/last plus ellipses around current
±2), active page highlighted as a pill, and next link; disabled state
is a span with reduced opacity. Beatmap search uses `Paginator` with a
`ShowMoreLink` and scroll-triggered auto-load; profile listings use
`ShowMoreLink`.

Theme: active link uses `--active-bg` (section hue in forum modifiers,
`@osu-colour-h1` default); pills use `10000px` radius; spacing is
`4px 10px` per link with 2px gaps. Responsive: numbers wrap; arrows
keep accessible labels.

## 10. Buttons

Sources:

- `resources/css/bem/btn-osu-big.less`
- `resources/views/layout/_popup_login.blade.php`,
  `resources/views/wiki/_actions.blade.php`, `home/download.blade.php`
  and many others for markup (`btn-osu-big__content`, `__left`,
  `__text-top`, `__text-bottom`, `__icon`)
- `resources/css/bem/btn-circle.less` (icon buttons)

Structure: `.btn-osu-big` is both `<a>` and `<button>` with inner
content spans; CSS custom properties define `--bg`, `--colour`,
`--hover-bg`, `--focus-bg`, `--active-bg`, `--disabled-bg`. Modifiers
change radius/padding/wrapping (rounded/pill variants exist); default
radius comes from `@border-radius-base`; 120ms background transition;
disabled uses muted background/colour; focus/hover share the same
raised colour token. Icon-only actions use `btn-circle`.

## 11. Difficulty indicators

Sources:

- `resources/js/components/difficulty-badge.tsx`
- `resources/css/bem/difficulty-badge.less`
- `resources/js/utils/beatmap-helper.ts` (`getDiffColour`,
  `getDiffTextColour`)

Structure: a pill with star icon + formatted rating. Background and
text colour are computed from the rating via shared difficulty ramp
(green→blue→yellow→orange→red/purple), passed as inline custom
properties `--bg`/`color`. The `--beatmapset` modifier makes it more
compact inside beatmap panels; rating reserves min-width so digit
changes do not shift layout.

Interaction: read-only indicator; used inside beatmap panels, cards
and difficulty pickers; not a control by itself.

## 12. Game-mode indicators

Sources:

- `resources/js/components/playmode-tabs.tsx`
- `resources/css/bem/game-mode.less`, `game-mode-link.less`
- `resources/views/objects/_ruleset_selector.blade.php`
- `resources/js/profile-page/game-mode-switcher.tsx`

Structure: `PlaymodeTabs` renders a `<ul class="game-mode">` of
ruleset links; each link contains a mode icon (FontAwesome extra mode
class), link colour, active modifier (bold/white), optional count badge
and optional default-mode star. `_ruleset_selector` renders the same
visual set through Blade. Profile embeds it in the header links slot
and adds a default-mode button.

Theme: mode icons/links derive from section `--hsl-h1` / white hover;
active state is white bold. Responsive: absolute positioning in
header on desktop; `--inline` modifier makes it static on small
screens.

## 13. Grade indicators

Sources:

- `resources/css/bem/score-rank.less`
- `resources/js/profile-page/play-detail.tsx` and
  `beatmapsets-show/scoreboard/table-row.tsx`

Structure: a CSS-background span sized by `font-size` with modifiers
for grade keys (`rank-ss`, `rank-s`, `rank-a`, … and silver variants
`rank-ssh`, `rank-sh`), plus size modifiers (`--tiny`, `--profile-page`,
`--full`). Images are independent grade SVG badges (not text), keeping
the grade consistent in tiny list rows and large result towers.

Theme: grade artwork is fixed semantic; no section hue adaptation.
Responsive: scales with surrounding font size; used across profile,
leaderboards, match history and results.

## 14. Player avatars

Sources:

- `resources/js/components/user-avatar.tsx`
- `resources/js/components/user-link.tsx`, `user-card-tooltip.tsx`
- `resources/css/bem/avatar.less`

Structure: `UserAvatar` is a background-image `span` with size/
modifier classes and `--guest` fallback image; `UserLink` wraps
username text with user-card tooltip data attributes. Sizes vary:
nav (60→40px on pinned transition), profile (120px), beatmapset (50px),
forum, dynamic inline `1em`, full-width circles. Nav avatar has a
hover/active ring (inset box-shadow). Theme: avatar frames/rings use
current text/background tokens; fallback guest image avoids empty
circles. Responsive: size modifiers + `--full`/`--dynamic-size` adapt
to containers.

## 15. Country flags

Sources:

- `resources/views/objects/_flag_country.blade.php`
- `resources/js/components/flag-country.tsx`
- `resources/css/bem/flag-country.less`

Structure: `<span class="flag-country">` with a background image URL
for the country acronym, title with country name, fixed aspect ratio
from `--height`/`--width-height-ratio`, tiny radius and filter; size
modifiers (`--small`, `--medium`, `--large`, `--wiki`, `--flat`).
Theme: flag colours are intrinsic; sizing/radius/filter are shared.
Reuse: rankings, profiles, user cards, scores/chat and headers.

## 16. Profile elements

Sources:

- `resources/js/profile-page/header.tsx`, `detail.tsx`, `stats.tsx`,
  `rank.tsx`, `pp.tsx`, `detail-stats.tsx`, `play-detail.tsx`,
  `cover.tsx`, `badges.tsx`
- `resources/views/home/_user_header_default.blade.php`
- `resources/css/bem/profile-info.less`, `profile-detail.less`,
  `profile-detail-stats*.less`, `profile-stats.less`

Structure: profile is a composition of `HeaderV4` (cover photo as
background, header links, game-mode switcher) → `ProfileInfo`
(overlapping avatar over a cover/banner area, username, flag, group
badges) → detail stats (rank/pp/playtime/metrics blocks, optional
rank chart from real `rank_history`) → action bar → extra section tabs
over lazy-loaded content (`TopScores`, `RecentActivity`, etc.).
`Stats` maps ordered metric keys to `<dl>` key/value rows; `ValueDisplay`
provides label-over-value primitives; `Rank`/`Pp` add tier colour and
tooltips for real variant data.

Theme/typography: cover area uses user cover/background and blurred
image; cards use section hsl tokens; numeric values use tabular font
helpers; headings are moderate (not oversized marketing type).
Responsive: avatar sizes and cover height change at desktop
breakpoints; extra tabs scroll/sticky on mobile; lower-priority detail
stats rearrange grid.

## 17. Article and wiki layouts

Sources:

- `resources/views/wiki/show.blade.php`, `wiki/layout.blade.php`
- `resources/js/news-show/main.tsx`, `news-index/main.tsx`
- `resources/js/components/news-header.tsx`
- `resources/css/bem/wiki-page.less`, `news-show.less`,
  `news-index.less`, `news-post-preview.less`, `news-card.less`

Structure: `wiki-page` is a CSS-grid two-column layout: a sticky table
of contents / archive sidebar (`wiki-page__toc`, `sidebar`) and a
content column (`wiki-page__content`) with constrained reading width
and gutters. News show reuses the same wiki grid + sidebar; article
body is rendered markdown/HTML inside a content block preceded by a
post preview/cover and `news-show__info` (title/author), with previous/
next navigation cards. News index uses a left sidebar archive (years
and collapsible months) and a list of `news-card` preview items with
optional cover image, date, title, preview and author.

Responsive: wiki grid collapses to a single column on mobile; sidebar
turns into a toggle and content uses reduced gutters. Typography is
body-readable (normal line height, content font), not heading-heavy.

## 18. Tooltips

Sources:

- `resources/js/core-legacy/tooltip-default.coffee`
- `resources/css/bem/tooltip-default.less`
- `resources/js/tooltip-context.ts`, `components/time-with-tooltip.tsx`

Structure: tooltip is appended to a qtip overlay node using
`tooltip-default` styling; content can be plain text or small HTML
fragments; triggers are elements with `data-*` tooltip metadata or a
tooltip context wrapper. It is non-interactive (`pointer-events:none`)
unless `--interactable`, positioned by the tooltip engine; hover and
focus trigger it; content uses dark panel background, small text,
compact padding (`2px 10px`), and a radius matching buttons.

## 19. Dropdowns and menus

Sources:

- `resources/js/components/popup-menu.tsx`, `popup-menu-state.ts`,
  `popup-menu-persistent.tsx`
- `resources/css/bem/simple-menu.less`, `select-options.less`
- `resources/views/layout/_popup_user.blade.php`

Structure: `PopupMenu` exposes a render-prop with `active/toggle/hide`
state; when open it closes on document click outside, Escape/keydown
hiding, and renders a `simple-menu` panel (`min-width: 150px`,
rounded, shadow, small vertical item padding) anchored to its trigger.
`SelectOptions` wraps a custom select control with an options list,
checkmark/decoration slots, hover/selected backgrounds and scroll
bounds; `popup-menu-persistent` supports click-menu dropdowns anchored
to header/popup containers. Theme: menus use `--hsl-b5/b6` surfaces and
`--item-hover-bg` custom properties; borders/shadows are shared.

Responsive: menus use viewport-bound max-height with scroll; overlays
close on click-outside; mobile variants re-anchor full width.

## 20. Relationships and patterns to carry into Nagoya

1. **Components are theme consumers, not colour owners.** Upstream
   components read semantic CSS variables and local modifiers; section
   hues are inherited. Nagoya should implement `ThemeProvider` +
   section theme tokens so shared Svelte components automatically
   adapt in every theme.
2. **One visual object per concept.** Difficulty, grades, mods, flags,
   avatars, score rows and ranking rows each have one shared
   component used across pages; pages only compose them.
3. **Content-first hierarchy.** Player/beatmap title and artwork or
   grade carry the strongest weight; metadata uses muted small text;
   numbers are tabular and reserved space to avoid shifting.
4. **Restrained surfaces.** Upstream uses tight padding, thin rows,
   small radii on data surfaces, consistent button pills and only
   shadows on overlays/menus; avoid turning every section into a
   floating card.
5. **Stateful primitives have explicit states.** Buttons define
   default/hover/focus/active/disabled variables; tabs/link controls
   have active and count variants; menu/dropdown primitives handle
   click-outside and Escape; tooltip handles hover/focus.
6. **Responsive simplification, not shrinking.** Mobile nav is a
   distinct compact menu; tables either scroll or swap to compact
   grids; profile/cover artwork resizes at breakpoints; wikis collapse
   sidebars into toggles.
7. **Honest fallbacks.** Covers have default backgrounds when image
   URLs are absent; avatars have a guest fallback; Nagoya extends
   this with subdued semantic placeholders because its API does not
   expose official artwork/avatar URLs.

## 21. Nagoya component library mapping

The above observations are implemented independently in
`web/src/lib/ui/`:

| Upstream concept | Nagoya component(s) |
|---|---|
| Section hue variables / body theme | `foundation/ThemeProvider.svelte`, section tokens in `app.css` |
| Surface/typography primitives | `foundation/Surface.svelte`, global tokens |
| nav2 + mobile nav + popup user | `navigation/GlobalNav.svelte`, `CompactNav.svelte`, `controls/Dropdown.svelte` |
| HeaderV4 / section links | `navigation/PageHeader.svelte`, `SectionTabs.svelte`, `Breadcrumbs.svelte` |
| pagination-v2 / show-more | `navigation/Pagination.svelte` |
| btn-osu-big / btn-circle | `controls/Button.svelte`, `IconButton.svelte` |
| select-options / inputs / switch | `controls/Select.svelte`, `SearchInput.svelte`, `Toggle.svelte` |
| qtip tooltip | `controls/Tooltip.svelte` |
| avatar / flag / user link | `community/Avatar.svelte`, `CountryFlag.svelte`, `PlayerIdentity.svelte` |
| ranking row / play detail / score-row | `community/RankingRow.svelte`, `gameplay/ScoreRow.svelte`, `ScoreTable.svelte` |
| beatmapset-panel / cover | `gameplay/BeatmapCard.svelte`, `BeatmapCover.svelte` |
| difficulty badge / game mode / grade / mods | `gameplay/DifficultyIndicator.svelte`, `DifficultySelector.svelte`, `RulesetIndicator.svelte`, `GradeIndicator.svelte`, `ModIndicator.svelte` |
| profile header / info / stats | `community/ProfileHeader.svelte`, `layouts/ProfileLayout.svelte` |
| news card / wiki article | `community/NewsPreview.svelte`, `layouts/ArticleLayout.svelte`, `community/Markdown.svelte` |

Nagoya does not copy upstream images, fonts, icons or code; fallbacks
are subdued geometric placeholders and all component implementations
are original Svelte 5 components.
