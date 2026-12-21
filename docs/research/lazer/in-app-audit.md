# Lazer in-app experience audit (v0.5.0)

Comprehensive audit of the server-dependent functionality exposed
through the actual osu!lazer client, with the Nagoya implementation
status of every capability.

**Evidence sources (pinned, docs/references.md):**

- **ppy/osu @ `88a1332`** (MIT) — the lazer client: request classes in
  `osu.Game/Online/API/Requests/`, response models in
  `osu.Game/Online/API/Requests/Responses/`, hub clients.
- **ppy/osu-web @ `110e9d0`** (AGPL-3.0, evidence only) — the official
  REST API v2: `routes/web.php`, controllers, transformers.
- **ppy/osu-server-spectator @ `69129dd`** (MIT) — the official
  realtime server: SignalR hubs.

**Evidence levels (ADR-0006):** NOT INVESTIGATED → INVESTIGATED →
IMPLEMENTED → UNIT TESTED → INTEGRATION TESTED → ACTUAL CLIENT
VERIFIED. "Integration-tested" means a synthetic client against a
running Nagoya server; actual-client verification is recorded
separately in `docs/verification/actual-client-report.md`; the v0.5.0
in-app journeys were **executed with the actual osu!lazer client on
`verify/v0.5.0` (2026-12-21)** — see
`docs/verification/v0.5.0-in-app.md` and section 6 below. Matrix
statuses below retain the implementation/testing detail and note the
actual-client result where exercised.

## 1. Capability matrix

Auth: **public** (no token), **bearer** (any valid session), **owner**
(the caller must be the resource owner).

| # | Capability | Upstream contract (files/symbols) | Endpoint | Auth | Nagoya status (v0.5.0) |
|---|---|---|---|---|---|
| 1 | Dashboard (home) | `GetTopUsersRequest` (`rankings/osu/performance`), `GetNewsRequest`, seasonal backgrounds | `GET /api/v2/rankings/osu/performance`, `/api/v2/news`, `/api/v2/seasonal-backgrounds` | public | **Actual-client verified** (v0.5.0): dashboard friends/online/search; top users/ranking data via RankingsOverlay performance/score; news honest empty since v0.4.0 |
| 2 | User profile | `GetUserRequest` (`users/{lookup}/{mode}?key=`), `APIUser`; osu-web `UsersController@show` | `GET /api/v2/users/{user}/{mode?}` | public | **Actual-client verified** (v0.5.0 after fix `443cabe`): trailing-slash no-ruleset coords, identity + real `statistics` + `statistics_rulesets` + `profile_order` (implemented sections) + four score counts; restricted → 404 |
| 3 | Ruleset-specific statistics | `UserStatistics` model; osu-web `UserStatisticsTransformer` | via profile + rankings | public | **Actual-client verified** (v0.5.0): pp, global_rank, ranked/total score, accuracy, play count from stored `PlayerStatistics`; osu↔taiko switch issues `mode=taiko` request/render; hit counts/level/grade counts **not stored — omitted, never fabricated** |
| 4 | Recent scores | `GetUserScoresRequest` (`users/{id}/scores/recent`) | `GET /api/v2/users/{user}/scores/recent` | public | **Actual-client verified** (v0.5.0): newest first rendered + Show More pagination (`offset=5&limit=51`); `include_fails` actual-client **NOT TESTED** (no failed genuine score in lab), server integration-tested |
| 5 | Best scores | `GetUserScoresRequest` (`.../best`) | `GET /api/v2/users/{user}/scores/best` | public | **Actual-client verified** (v0.5.0): best competitive score per beatmap rendered with counts/metadata |
| 6 | First-place scores | `GetUserScoresRequest` (`.../firsts`) | `GET /api/v2/users/{user}/scores/firsts` | public | **Actual-client verified** (v0.5.0): user's best per beatmap currently at leaderboard position 1 rendered |
| 7 | Pinned scores | `GetUserScoresRequest` (`.../pinned`); osu-web `ScorePinsController` | `GET .../scores/pinned`, `PUT/DELETE /api/v2/score-pins/{score}` | public / owner | **Actual-client verified for listing/profile reflection; UI pin/unpin BLOCKED** (v0.5.0): migration 0011 `score_pins`; owner API pins reflected in profile Pinned section/count; pinned ppy/osu `88a1332` has no pin UI/request |
| 8 | Score details | osu-web `ScoresController@show`; `SoloScoreInfo` | `GET /api/v2/scores/{score}` | bearer | **Integration-tested + direct HTTP** (v0.5.0); pinned client uses embedded leaderboard/profile score objects for its actual tooltip/results details (actual-client verified) and does not call this endpoint |
| 9 | Score statistics + mods | `SoloScoreInfo.statistics/mods`; `statistics_response` | via score JSON everywhere | — | **Actual-client verified** (v0.4.x leaderboard path); reused by v0.5.0 listings |
| 10 | Replay availability + download | `DownloadReplayRequest`; osu-web `ScoresController@download` | `GET /api/v2/scores/{id}/download`, `has_replay` | bearer | **Actual-client verified** (v0.4.3; re-verified v0.5.0 score 238: F1 download 200 9,928 B → ReplayPlayer); `has_replay` reflects stored blobs only |
| 11 | Global rankings | `GetRankingsRequest`/`GetUserRankingsRequest` (`rankings/{mode}/performance|score`); osu-web `RankingController@index` | `GET /api/v2/rankings/{mode}/{type}` | public | **Actual-client verified** (v0.5.0): performance + score tabs 200 and render, player link opens profile; pagination API/integration-tested (client has no page control) |
| 12 | Country rankings | `GetCountryRankingsRequest` (`rankings/{mode}/country`), `?country=` filter | same | public | **Not supported — honest 404/400** (v0.5.0): Nagoya stores no country data; fails closed rather than fabricating |
| 13 | User search | `SearchUsersRequest` (`search?mode=user&query=`); osu-web `HomeController@search` → `AllSearch::toJson` | `GET /api/v2/search` | public | **Actual-client verified** (v0.5.0): exact/prefix/partial/unknown/empty rendered; selecting result opens profile; deterministic ordering, restricted excluded, bounded; other modes honest empty |
| 14 | User lookup (bulk) | `LookupUsersRequest`/`GetUsersRequest` (`users/lookup?ids[]=`) | `GET /api/v2/users/lookup`, `GET /api/v2/users` | bearer | **Actual-client verified** (v0.4.3) |
| 15 | Beatmap search + filters | `SearchBeatmapSetsRequest`; osu-web `BeatmapsetsController@search` | `GET /api/v2/beatmapsets/search` | public | **Actual-client verified** (v0.4.0) + **integration-tested** `s=favourites` (v0.5.0); unsupported filters fail closed |
| 16 | Beatmap set details | `GetBeatmapSetRequest`; osu-web `BeatmapsetsController@show` | `GET /api/v2/beatmapsets/{id}` | public | **Actual-client verified** (v0.4.0; v0.5.0 re-verified set page + viewer-aware `has_favourited`/`favourite_count`) |
| 17 | Beatmap difficulty info | `GetBeatmapRequest` (`beatmaps/lookup`); `APIBeatmap` | `GET /api/v2/beatmaps/lookup` | public | **Actual-client verified** (v0.4.0) |
| 18 | Beatmap favourites | `PostBeatmapFavouriteRequest` (`beatmapsets/{id}/favourites`), `GetMyFavouriteBeatmapSetsRequest` (`me/beatmapset-favourites`); osu-web `Beatmapsets\FavouritesController@store`, `Account\BeatmapsetFavouritesController@index` | `POST /api/v2/beatmapsets/{id}/favourites`, `GET /api/v2/me/beatmapset-favourites` | bearer | **Actual-client verified** (v0.5.0): heart toggle favourite/unfavourite, DB/list/search filter `s=favourites`, restart persistence (migration 0011); set existence validated (404 unknown); idempotent; `{favourite_count}` response (client refreshes count on reload/search) |
| 19 | Beatmap downloads (.osz) | `DownloadBeatmapSetRequest`; osu-web `BeatmapsetsController@download` | `GET /api/v2/beatmapsets/{id}/download` | public | **Actual-client verified** (v0.4.0); v0.5.0 serve-time MD5 re-verification + size bound live HTTP verified (`logs/chain-test2.log`); v0.5 client download click not re-run on installed set |
| 20 | Beatmap leaderboards | `GetScoresRequest` (`beatmaps/{id}/scores`); osu-web `BeatmapsController@scores` | `GET /api/v2/beatmaps/{id}/scores` | bearer | **Actual-client verified** (v0.4.0); global scope only, mod filters rejected honestly |
| 21 | Friends | `GetFriendsRequest`/`AddFriendRequest`/`DeleteFriendRequest` | `GET/POST /api/v2/friends`, `DELETE /api/v2/friends/{id}` | bearer | **Integration-tested** (v0.3.0) |
| 22 | Blocks / relationships | `GetBlocksRequest`/`BlockUserRequest`/`UnblockUserRequest` | `GET/POST /api/v2/blocks`, `DELETE …/{id}` | bearer | **Integration-tested** (v0.3.0) |
| 23 | Online presence | SignalR metadata hub `BeginWatchingUserPresence` etc.; `ChatAckRequest` | `/signalr/metadata`, `POST /api/v2/chat/ack` | bearer | **Actual-client verified** (v0.4.0/v0.4.3, incl. cross-client presence bridge) |
| 24 | Notifications | `GetNotificationsRequest`; osu-web `NotificationsController@index` | `GET /api/v2/notifications` + WS `/api/v2/notifications/ws` | bearer | **Actual-client verified** transport (v0.3.1+); notification **store not implemented** — honest empty list (`unread_count: 0`) |
| 25 | Public + private chat | `ListChannelsRequest`…`PostMessageRequest`, `CreateNewPrivateMessageRequest` | `/api/v2/chat/*` | bearer | **Actual-client verified** (v0.3.1, bidirectional) |
| 26 | Chat history + unread state | `GetMessagesRequest`, `MarkChannelAsReadRequest`, `GetUpdatesRequest` | `/api/v2/chat/channels/{id}/messages`, `.../mark-as-read/{msg}`, `/api/v2/chat/updates` | bearer | **Actual-client verified** (v0.3.x/v0.4.3 shared read state) |
| 27 | News | `GetNewsRequest`/`GetNewsResponse` | `GET /api/v2/news` | public | **Actual-client verified** honest empty (v0.4.0); no news publishing system |
| 28 | Multiplayer room discovery | osu-web `Multiplayer\RoomsController@index`; SignalR `/signalr/multiplayer` | `GET /api/v2/rooms` | bearer | **Integration-tested** honest empty list (v0.5.0); SignalR multiplayer hub honest 404 — no multiplayer implementation |
| 29 | Playlists | osu-web `Multiplayer\Rooms\Playlist\ScoresController`; lazer playlist requests | (multiplayer-scoped) | bearer | **Not implemented** — no multiplayer rooms exist; honest 404 via hub |
| 30 | Spectating (live) | SignalR `/signalr/spectator` `StartWatchingUser` etc. | `/signalr/spectator` | bearer | **Replay upload actual-client verified** (v0.4.3); live watching returns an explicit not-implemented error |
| 31 | Spectator replay upload | osu-server-spectator hub methods | `/signalr/spectator` | bearer | **Actual-client verified** (v0.4.3, ADR-0014) |
| 32 | Beatmapset comments | `GetCommentsRequest`/`CommentPostRequest` | `GET/POST /api/v2/comments` | bearer | **Investigated** — not implemented (no comment system) |
| 33 | Beatmapset ratings | `RateBeatmapSetRequest` | `POST /api/v2/beatmapsets/{id}/rating` | bearer | **Investigated** — not implemented |
| 34 | Kudosu | `GetKudosuRankingsRequest`, `GetUserKudosuHistoryRequest` | `GET /api/v2/kudosu`, `users/{id}/kudosu` | public | **Investigated** — not implemented (no kudosu model) |
| 35 | Spotlights | `GetSpotlightsRequest`, `GetSpotlightRankingsRequest` | `GET /api/v2/spotlights`, `rankings/{mode}/charts` | public | **Investigated** — not implemented; `rankings/{mode}/charts` answers honest 404 |
| 36 | Teams | `GetTeamRequest` | `GET /api/v2/teams/{id}` | public | **Investigated** — not implemented (no team model) |
| 37 | Wiki | `GetWikiRequest` | `GET /api/v2/wiki/{page}` | public | **Investigated** — not implemented (operator content could be served later) |
| 38 | Changelog / build check | `GetChangelogRequest`, `GetChangelogBuildRequest` | `GET /api/v2/changelog`, client version check | public | **Investigated** — not implemented |
| 39 | Seasonal backgrounds | `GetSeasonalBackgroundsRequest` | `GET /api/v2/seasonal-backgrounds` | public | **Actual-client verified** honest empty (v0.4.0) |
| 40 | Account options / session verification | `UpdateUserOptionsRequest`, `VerifySessionRequest` | `PUT /api/v2/me`, `POST /api/v2/session/verify` | bearer | **Investigated** — not implemented |
| 41 | User beatmapset listings (mapped/loved/etc.) | `GetUserBeatmapsRequest` (`users/{id}/beatmapsets/{type}`) | `GET /api/v2/users/{user}/beatmapsets/{type}` | public | **Investigated** — not implemented; only `favourite` data exists (via #18), mapper listings need creator-indexed provider queries |
| 42 | Rank history | osu-web `rank_history` include; `APIRankHistory` | via profile `rank_history` | public | **Not supported** — Nagoya stores current statistics only, no time series; field omitted (never fabricated) |
| 43 | Beatmap provider chain | Nagoya architecture (mission §4) | n/a (internal) | n/a | **Unit-tested + live chain HTTP/actual local-provider use** (v0.5.0): priority/fallback/timeout/capabilities/bounds; `mock,local` fallback + checksum/bound verified live; official live timeout needs operator credentials |

## 2. P0 implementation notes (v0.5.0)

### Profiles, scores, rankings

- All listings read the **(ruleset, Vanilla, Lazer)** bucket — the same
  bucket the v0.4.0 leaderboards use. Relax/Autopilot scores stay in
  their own categories (ADR-0007); a future `variant` parameter can
  expose them. This is a documented limitation, not silent behavior.
- `best` = one competitive score per beatmap (osu-web `scoresBest`
  semantics); `firsts` = the user's best score currently at
  leaderboard position 1 (computed with the pinned
  `nagoya_ranking::compare_scores` ordering in memory, `ROW_NUMBER`
  window in PostgreSQL — both verified against each other by the
  storage test suites);
  `recent` = all accepted scores newest first (`include_fails` adds
  failed plays); `pinned` = the user's pin rows in display order.
- Rankings honor osu-web's `rank_score > 0` filter (players with a
  weighted pp total) for both `performance` and `score` sorts.
- Statistics JSON omits every field Nagoya does not store (hit counts,
  level, play time, grade counts, maximum combo) — omission defaults
  client-side; zeros would be fabrication (mission §8).

### Score details and pins

- `GET /api/v2/scores/{id}` requires a bearer token (osu-web scopes to
  visible users); restricted owners answer 404. `rank_global` is the
  score's real position on its own beatmap leaderboard
  (`ScoreRepository::score_position`).
- Pins: `PUT` → 204 (idempotent), 422 unknown score, 403 foreign score
  (osu-web `priv_check('ScorePin', …)`); `DELETE` → 204 scoped to the
  caller's own pins. Migration 0011 `score_pins(user_id, score_id,
  display_order, created_at)`; new pins append after the user's
  maximum display order; ties break by score ID (deterministic under
  concurrency).

### Favourites

- `POST /api/v2/beatmapsets/{id}/favourites` with
  `action=favourite|unfavourite` (any honored content type — the
  pinned client sends multipart). The service validates the set exists
  against the configured provider (osu-web `Beatmapset::findOrFail` →
  404) and enforces the restricted-user policy. Response
  `{favourite_count}` from real rows.
- The `s=favourites` search filter passes the caller's favourite set
  IDs through `BeatmapSearchQuery::set_ids` (honored by every
  provider); without an authenticated viewer it fails closed with an
  empty result. `has_favourited`/`favourite_count` in set JSON reflect
  real marks for authenticated viewers; anonymous callers see honest
  defaults.

## 3. Beatmap provider architecture (v0.5.0)

- Ports (unchanged): `BeatmapProvider` (metadata), `BeatmapFileProvider`
  (.osu content), `BeatmapSetProvider` (search/details/download).
- `ProviderChain` (new): priority-ordered members, each declaring any
  subset of the ports. First `Ok` wins; `Unknown` falls through; any
  `Unavailable` (including per-attempt timeout) wins over `Unknown`
  when no member succeeds — answering "unknown" when a provider merely
  failed would be dishonest. Downloads are bounded
  (`max_archive_bytes`); the local provider additionally re-verifies
  every difficulty MD5 at serve time.
- Capability discovery: `ChainMember::capabilities()` (derived from
  implemented ports), `ProviderChain::capabilities()` (per member) and
  `aggregate_capabilities()`.
- Operator configuration (`docs/self-hosting.md`):
  `NAGOYA_BEATMAP_PROVIDERS=local,official` (priority order),
  `NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS`,
  `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES`. Members: `local` (operator's own
  authorized content), `official` (operator's own osu! OAuth client,
  `official-api` feature), `mock` (development). No third-party mirror
  is hardcoded; content redistribution rights remain the operator's
  responsibility (AGENTS.md §12).
- Existing wrappers unchanged and composable per member:
  `CachingProvider` (TTL + stale-if-error), `RateLimitedProvider`,
  `RetryingProvider`.

## 4. Data and persistence (migration 0011)

- `score_pins(user_id, score_id, display_order, created_at)` — PK
  (user_id, score_id); FK to users/scores with cascade.
- `beatmapset_favourites(user_id, beatmapset_id, created_at)` — PK
  (user_id, beatmapset_id); the set content itself stays with the
  providers.
- New port methods: `UserRepository::search_users`,
  `ScoreRepository::user_scores` / `set_score_pinned` / `score_pinned`
  / `score_position` / `global_ranking_sorted`,
  `FavouriteRepository` (new port) + `nagoya-core::FavouriteService`.
- Both adapters (in-memory, PostgreSQL) implement every new method;
  the PostgreSQL implementations are verified against a live database
  (`NAGOYA_TEST_DATABASE_URL`, `in_app_listings.rs`).

## 5. Testing evidence (v0.5.0)

- `crates/nagoya-lazer-gateway/tests/in_app.rs` — 8 HTTP integration
  scenarios over a live server: profiles (id/username/@/ruleset/
  restricted/unknown), search (ordering, restricted exclusion, empty
  query, unsupported modes), all four score listings (+ pagination,
  include_fails, includes), rankings (both sorts, pagination, 404/400
  fail-closed paths), score details + pins (401/404/422/403/204,
  idempotency, pin state in JSON), favourites (full flow incl. search
  filter and anonymous fail-closed), rooms (401 + honest empty).
- `crates/nagoya-storage/tests/in_app_listings.rs` — 6 in-memory
  adapter tests + 1 live-PostgreSQL test covering search ordering,
  all listing kinds, pin ownership/ordering/idempotency, positions,
  both ranking sorts, favourite round-trips.
- `crates/nagoya-beatmaps/src/chain.rs` — 6 unit tests: priority
  order, Unknown fall-through, Unavailable-wins-over-Unknown,
  timeout continuation, capability discovery, download bounds.

## 6. Actual-client verification status

**Executed with the actual osu!lazer client on `verify/v0.5.0`
(2026-12-21).** Detailed observations, requests, rendered results and
honest gaps are in `docs/verification/v0.5.0-in-app.md` and the
summary in `docs/verification/actual-client-report.md`.

- **Actual-client verified**: dashboard/online presence, own/other
  profiles (after compatibility fix `443cabe`: trailing-slash profile
  route, `profile_order`, real score counts), ruleset switch
  (osu→taiko), user search exact/prefix/partial/unknown/empty + profile
  open, Best/Firsts/Recent/Pinned listings rendering, Recent Show More
  pagination, global performance + ranked-score rankings and
  rankings→profile navigation, score tooltip/results details + replay
  download/playback (score 238), favourite/unfavourite + `s=favourites`
  search + restart persistence, local-provider discovery/search/details
  and provider-chain fallback/bounds/checksum live HTTP checks.
- **BLOCKED / NOT TESTED**: score pin/unpin click-level UI (no pin
  affordance in pinned ppy/osu `88a1332`; API + profile reflection
  verified), `include_fails` actual rendering (no failed genuine lab
  score), rankings page 2 in UI (client hardcodes page 1; server
  pagination integration-tested), non-empty mods rendering, official
  provider live timeout (no operator OAuth credentials; unit-tested).

## 7. macOS laboratory checklist (new journeys — executed on `verify/v0.5.0`)

1. [PASS] Login → open user profile (`GetUserRequest`) → profile
   renders username, statistics (pp/rank/accuracy),
   statistics_rulesets, counts and score sections.
2. [PASS] Profile → Pinned/Best/Firsts listings render with beatmap
   metadata; Recent Plays render and Show More paginates.
   `include_fails` actual-client toggle NOT TESTED (no failed score).
3. [PASS] Rankings overlay → performance/score rankings list players
   with pp/ranked score; score sort switches; client has no page
   control (page/cursor API integration-tested); player opens profile.
4. [PASS] Search overlay (user mode) → exact/prefix/partial/unknown/
   empty; selecting a result opens the profile.
5. [PASS] Beatmap set page → heart favourite/unfavourite → DB,
   `has_favourited`/count on reload, `s=favourites` search, restart
   persistence.
6. [PASS details/list; UI pin BLOCKED] Score tooltip/results details
   and replay download/playback work; client lacks pin button —
   owner API pin reflected in profile Pinned section, unpin removes.
7. [NOT EXERCISED IN UI] Multiplayer rooms listing honest empty
   (integration); SignalR multiplayer negotiate 404 observed in trace.
8. [DONE] Observations classified PASS / FAIL / BLOCKED / NOT TESTED
   in `docs/verification/v0.5.0-in-app.md`.

## 8. Remaining gaps (honest list)

- Country rankings, rank history, kudosu, spotlights, teams, comments,
  ratings, wiki, changelog: investigated, not implemented (no data
  model); country/variant ranking filters fail closed with 400/404.
- Notifications store: transport verified, list honestly empty.
- News: honest empty (no publishing system).
- Multiplayer/playlists/live spectating: not implemented; honest 404 /
  explicit errors / empty rooms list.
- Profile listings are Vanilla-category only (no `variant` parameter
  yet); mapper beatmapset listings not implemented.
- Actual-client pin/unpin UI is BLOCKED by the pinned client lacking
  any pin affordance; `include_fails` actual-client rendering is NOT
  TESTED; rankings pagination UI is absent upstream (API verified).
- `GET /api/v2/scores/{id}` is not requested by the pinned client
  (inline score details are used and verified); endpoint is integration
  and direct-HTTP tested.
- Unimplemented profile sections (`recent_activity`, `beatmaps`,
  `kudosu`, `medals`, `me`) are omitted from `profile_order` rather than
  rendered broken; `beatmapsets/most_played` 404 is handled by the
  client as an empty section.
