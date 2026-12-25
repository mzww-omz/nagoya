# Compatibility matrix

Evidence levels (ADR-0006) — a feature is exactly one of:

1. **Not investigated**
2. **Investigated** (evidence gathered and cited)
3. **Implemented**
4. **Unit-tested**
5. **Integration-tested** (synthetic client against a running server)
6. **Verified with an actual client** (osu!stable / osu!lazer binary)

Evidence sources: **primary** (ppy repositories), **community-verified**
(independent community implementations, cross-checked), **assumed**
(not allowed for implemented behavior).

> **Honest status (v0.5.0 in-app verification, `verify/v0.5.0`, 2026-12-21):**
> the actual osu!lazer client (pinned ppy/osu `88a1332` + existing
> lab-test-only endpoint/CA patches) exercised the v0.5.0 in-app journeys
> against the macOS laboratory: dashboard/presence (`labstable Online` +
> `lablazer Online`), own/empty/ruleset profiles (after fixing the
> trailing-slash profile route, `profile_order` and real score counts),
> exact/prefix/partial/unknown/empty user search + open profile,
> Best/Firsts/Recent/Pinned listings + Show More pagination, global
> performance and ranked-score rankings + open profile, score
> tooltip/results details + F1 replay download → `ReplayPlayer` (score
> 238), favourite/unfavourite + `s=favourites` search + client/server
> restart persistence, and local-provider listing/search/details/import
> plus live provider-chain fallback/bounds/checksum checks. Regression:
> actual Stable social suite, Stable score **245** (server-computed,
> replay), Lazer score **242** + SignalR replay upload, cross-client
> chat/presence/shared auto-read state and restart recovery are
> actual-client verified. **Disclosed gaps:** client score pin/unpin UI
> is absent in pinned ppy/osu `88a1332` (API + profile Pinned reflection
> verified; UI **BLOCKED**); `include_fails` actual rendering **NOT
> TESTED** (integration-tested; no failed genuine lab score); rankings
> page-2 control absent upstream (API cursor tested);
> `GET /api/v2/scores/{id}` not called by the client (inline details
> verified); non-empty mods UI and official-provider live timeout not
> re-exercised; Stable keyboard gameplay lab automation failed this run
> (mouse gameplay + submission passed) and Stable-triggered
> `osu-markasread.php` remains **NOT TESTED**. Details:
> [verification/v0.5.0-in-app.md](verification/v0.5.0-in-app.md) and
> [verification/actual-client-report.md](verification/actual-client-report.md).
>
> **Earlier status (v0.4.3 final verification, `verify/v0.4.3`, 2026-12-20/21):**
> the **actual osu!stable** client (Stable40 `b20261118.1`, macOS 27.2.1
> Apple M5, Whisky 4.8.11 = Wine 11.19) completed live gameplay →
> `/web/osu-submit-modular-selector.php` → Rijndael-256 provider →
> PostgreSQL persistence → personal best/leaderboard rendering (scores
> 235/236/239), replay retrieval via `/web/osu-getreplay.php` (200,
> actual client replay mode), and Stable presence/chat coexistence with
> the actual Lazer client. The **actual osu!lazer** client (lab build
> from pinned ppy/osu @ `88a1332` + lab-test-only endpoint/CA commits)
> completed live gameplay → SignalR `/signalr/spectator` replay upload →
> PostgreSQL/`.osr` storage (scores 237/238), fresh-home leaderboard →
> F1 `DownloadReplayRequest` → ReplayPlayer playback, and presence/chat
> against Stable. Two actual clients simultaneously online, shared
> read-state (`last_read_message_id`), server restart recovery,
> Stable-replay download, shared presence bridge into the Lazer metadata
> hub + authenticated user lookup (`/api/v2/users/lookup`), and live
> legacy-provider failure/recovery (503 → restored/restarted helper 200)
> are **actual-client verified**.
> Remaining disclosed gaps: audible audio **NOT TESTED** (manual
> listening required); Stable-triggered `osu-markasread.php` **NOT
> TESTED** (endpoint integration-tested; shared read marker observed
> from Lazer); `lastfm.php`/`osu-rate.php` honest 404s; live spectating
> out of scope; `lzma-rs` literal-only; multi-hour/VPS soak follow-up.
> Earlier v0.4.2/v0.4.0/v0.4.1 actual-client evidence remains below as
> history. Details and full evidence:
> [verification/actual-client-report.md](verification/actual-client-report.md)
> and [verification/macos-stable-environment.md](verification/macos-stable-environment.md).

> **Honest status (v0.8.0, `feat/v0.8.0`, 2026-12-24):** the web
> platform foundation added Nagoya-defined endpoints (`GET
> /api/v2/status`, `POST /api/v2/users` registration, `GET
> /api/v2/openapi.json`), server-level `GET /health` + `GET /ready`
> probes, a real news system behind `GET /api/v2/news` (listing shape
> unchanged; populated listings integration-tested, actual-client
> NOT TESTED), and `POST /api/v2/reports` (osu-web contract,
> integration-tested; actual-client NOT TESTED). The OAuth password
> grant now rate-limits by real client IP. A SvelteKit web frontend
> (`web/`, ADR-0020) was added and verified in a real headless
> Chromium against the live backend. **No game-client-facing contract
> changed**; all previous actual-client evidence levels below remain
> valid. Country rankings are supported since v0.9.0 (optional
> user-controlled country codes; storage-level filter pushdown in
> v0.9.1); IP geolocation remains unimplemented.

## v0.10.0 — Media & Community (2026-12-25, `feat/v0.10.0`)

**Scope:** media storage and upload safety, avatars/profile covers, beatmap
and news artwork, accurate all-score statistics, persistent ranking
history, web notifications, friends/blocks/mutes and multiplayer web
completeness, moderator news management. No existing game-client protocol
contract was weakened or replaced.

| Capability | Evidence | Level | Notes |
|---|---|---|---|
| Media storage + delivery (`POST/DELETE /api/v2/auth/avatar`, `/profile-cover`, `GET /api/v2/media/{id}/{variant}`) | Nagoya-defined (v0.10.0) | Integration-tested (real HTTP + real PostgreSQL + filesystem) | Decoded image validation, 8 MiB/pixel bounds, JPEG/PNG normalized output with metadata stripped, thumbnails, immutable cache + ETag/304, reference-checked replace/delete, orphan cleanup. Memory + PostgreSQL (migration 0019) adapters. Web E2E upload/replace/remove/crop UI verified. |
| Beatmap artwork (`POST/DELETE /api/v2/mod/beatmapsets/{set_id}/cover`, local `cover.*` import) | Nagoya-defined (v0.10.0) | Integration-tested + web E2E | Moderator-only, bounded image/`.osz` archive extraction with traversal rejection; `covers` added to existing client JSON without breaking fields; authorized local import only, no scraping. Actual lazer rendering of new cover fields NOT TESTED (additive fields; existing client fields unchanged). |
| All-score statistics (`grade_counts`, `maximum_combo`, `country_rank`) | Nagoya-defined extension (v0.10.0) | Integration-tested (memory + PostgreSQL SQL aggregation) + web E2E | Computed from all stored scores in the bucket, never best/latest sampling; restricted/country semantics match rankings; unsupported play time omitted, not zero-filled. Actual-client JSON tolerance of extra fields NOT TESTED. |
| Rank history (`GET /api/v2/users/{user}/rank-history/{mode}`, snapshots migration 0020) | Nagoya-defined (v0.10.0) | Integration-tested (memory + PostgreSQL) + web E2E | Periodic snapshots from deployment forward, restricted excluded before ranking, idempotent composite key, retention pruning, 404 for restricted profiles; no backfill/fabrication. Actual-client not applicable (profile rank history remains omitted rather than fabricated). |
| Web notifications (`GET /api/v2/notifications`, `POST …/mark-read` with cookie auth) | Client contract unchanged; web auth extension | Integration-tested + web E2E | Existing persistent notification service reused; cookie writes CSRF-protected; bell popover + `/notifications` read/unread/mark-all verified. Lazer notifications WebSocket unchanged. Browser real-time refresh is open/focus/30 s poll. |
| Friends/blocks/mutes web controls (`GET/POST /api/v2/friends`, `/blocks`, `/mutes`, `DELETE …/{id}`) | Client contract for friends/blocks + Nagoya-defined mutes | Integration-tested + web E2E | Cookie auth + CSRF on mutations; server-side social rules and privacy boundaries preserved; `/friends` search/add/remove/block/mute tested. Actual lazer uses bearer flow unchanged. |
| Multiplayer room roster + durable matches (`GET /api/v2/rooms/{id}`, `/matches`) | Client contract room details + Nagoya-defined matches | Integration-tested (HTTP with privacy cases) + web E2E | Full participant roster on details; private rooms return 404 to non-participants/anonymous; `/matches` reads existing durable match results and returns honest empty list when none recorded. Playlist cover thumbnails added. Actual lazer does not call the web matches route (NOT TESTED there). |
| News management + artwork (`/api/v2/mod/news*`, public `artwork_url`/`artwork_thumb_url`) | Nagoya-defined moderation contract + additive public fields | Integration-tested + web E2E | Draft/published lifecycle, moderator-only + CSRF, safe Markdown escaping verified; existing `publish-news` CLI/`NewNewsPost` still supported. Actual lazer ignores unknown public artwork fields (additive); populated listings pinned-client NOT re-run in v0.10.0. |
| Design system preservation | Owner-approved gallery (`web/prototype/`) | Automated visual assertions + screenshots | Frozen tokens/themes/geometry assertions pass; new components use existing tokens only; 27/27 desktop/mobile E2E pass; owner visual review of new captures recommended. |

**Limitations:** S3-compatible storage adapter not implemented (filesystem
is the self-hosting default; optional port remains); per-user notification
preferences/profile privacy toggles have no schema/API yet; lifetime play
time is unsupported and omitted; optional external beatmap artwork scraping
is explicitly prohibited; actual-client re-verification of additive fields
in v0.10.0 was not performed (existing v0.9.1 actual-client evidence remains
valid for unchanged contracts).

## osu!stable (Bancho)

All stable-protocol evidence is **community-verified** (bancho.py @
`f10c03a3`; the stable client and official Bancho are closed-source).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| Packet framing, primitives, strings | community | Unit-tested | Golden fixtures hand-derived; proptest; fuzz harness |
| HTTP transport (POST /, cho-token, osu-token) | community | **Actual-client verified** (macOS v0.4.2) | ADR-0004; login + polling over TLS 1.2 through isolated lab proxy; raw TCP transport **not implemented** |
| Login request parsing | community | **Actual-client verified** (macOS v0.4.2) | real `b20261118.1` login success + wrong-password failure; body shape metadata audited without exposing digest |
| Login success sequence | community | **Actual-client verified** (macOS v0.4.2) | packets 75/5/71/24/65/89/76/72/92/83/11 observed for `USER_ID=3`; welcome notification |
| Login failure codes (-1, -2) | community | **Actual-client verified (-1)** (macOS v0.4.2) | wrong password → USER_ID -1 + `Nagoya: Incorrect credentials`; -2 old-client path integration-tested only |
| Session polling, multi-packet bodies | community | **Actual-client verified** (macOS v0.4.2) | 47 poll PING/PONG cycles over 15 s; restart recovery 24 responses |
| Unknown token → notification + restart | community | Integration-tested | Reference behavior |
| Ping/Pong | community | **Actual-client verified** (macOS v0.4.2) | byte-exact PING (4) → PONG (8) over live HTTPS proxy |
| Status updates (CHANGE_ACTION) | community | Integration-tested | Incl. Relax/Autopilot mode-byte semantics |
| Presence broadcast to other users | community | **Actual-client verified** (macOS v0.4.2) | USER_PRESENCE/USER_STATS login packets verified; social suite: peer observed actual client logout (`USER_LOGOUT`) and re-login presence; actual client polling received peer `USER_STATS action=2` for `labpeer` |
| User stats/presence requests (85/97/98) | community | Integration-tested | |
| Logout (client 2, server 12) | community | **Actual-client verified** (macOS v0.4.2) | explicit client Sign Out (packet 2) → session revoked in PostgreSQL, signed-out UI rendered, peer saw `USER_LOGOUT`, re-login succeeded; peer logout also exercised in lab |
| Channel join/part (63/78) | community | **Actual-client verified** (macOS v0.4.2) | macOS actual client sent `CHANNEL_JOIN #osu` → `CHANNEL_JOIN_SUCCESS` + `CHANNEL_INFO`; social suite `/join #japanese` (packet 63 + DB membership) and `/part` (packet 78 + DB removal) |
| Channel info/auto-join at login (65/67/89) | community | **Actual-client verified** (macOS v0.4.2) | `#osu` and `#japanese` CHANNEL_INFO + CHANNEL_INFO_END in login reply |
| Chat messages (1/25, server 7) | community | **Actual-client verified** (macOS v0.4.2) | server→client peer message delivered as SEND_MESSAGE in actual client polling; social suite client-authored public `#osu` (packet 1, DB, OCR rendered) and private PM to labpeer (packet 25, DB, OCR rendered) each delivered to peer via SEND_MESSAGE; error packets 100/101 integration-tested |
| Friends list (72, 73/74) | community | **Actual-client verified** (macOS v0.4.2) | FRIENDS_LIST at login; social suite actual-client `/addfriend labpeer` (packet 73 + DB row), `/delfriend labpeer` (packet 74 + DB removal), persisted friend survives logout/re-login and `osu-getfriends.php` returns id `4` |
| User blocking / muting | community (block) + Nagoya policy (mute) | Integration-tested | v0.3.0: block = one-directional delivery filter + PM rejection (bancho.py semantics); mute = channel-message filter for the muter only, PMs unaffected; **no stable wire operation for mute** (service-level only) |
| Privileges packet (71) | community | Integration-tested | Nagoya sends actual privileges; reference ORs SUPPORTER (documented difference) |
| Multiplayer packets (26–61, 70–91, 106; lobby 29/30) | community | **Implemented + integration-tested** (v0.6.0, 16 defects fixed v0.7.0); actual-client NOT TESTED | `nagoya-multiplayer` shared service + Bancho gateway translation: lobby join/part with NEW_MATCH listings, create/join/part match, slots/ready/lock, settings/password, start (immediate play), raw-forwarded score frames, complete/failed/skip, host transfer/migration, invites (osump:// embed), `#multiplayer` match chat; match struct + scoreframe codec with independently derived golden bytes; 4 wire-level HTTP tests. Documented deviations in docs/protocol/multiplayer.md §3.3 (empty map metadata, u16 match ids, immediate start, all-ready policy, accuracy approximation). Tournament (93/108/109) and spectator packets remain unsupported |
| Spectator packets (13–18, 42/43) | community | Investigated | Not implemented |
| Stable web endpoints (`bancho_connect.php`, `osu-getfriends.php`, `osu-getbeatmapinfo.php`, `osu-osz2-getscores.php`, `osu-getreplay.php`, `osu-markasread.php`) | community | **Actual-client verified** (macOS v0.4.2; replay download v0.4.3) | `b832fb6` + `411538c` + `38b8b82` + `4ab8f45`: shared Beatmap/BeatmapSet/Ranking/Social services; actual client received 200s (`getfriends` body `4`; beatmapinfo line for 91011; getscores seeded Stable rows rendered; connect empty 200). v0.4.3: actual results-screen `Watch Replay` issued `GET /web/osu-getreplay.php?c=239&m=0…` → 200 1453 B and entered replay mode; `osu-markasread.php` implemented/integration-tested (Stable-triggered call not observed — NOT TESTED); unknown/unranked/unsupported scopes honest markers/empty |
| Avatar host (`a.localhost/{id}`) | community | **Actual-client verified (404)** / Integration-tested (file serving) | Optional operator `NAGOYA_AVATARS_DIR`; bound numeric id/default.jpg; actual client requested ids and received honest 404 with no operator files; integration tests cover serving |
| Stable score submission (`/web/osu-submit-modular-selector.php`) | community | **Actual-client verified** (macOS v0.4.3) | v0.4.3: multipart/decryption via isolated Bouncy Castle C# 2.6.2 helper (`nagoya-legacy-crypto`), authentication, bounded parsing, 18-field decoding, beatmap identity/statistics validation via shared ScoreService, server accuracy+pp, idempotency, transactional persistence, ranking, `.osr` replay association, charts/error responses (docs/protocol/score-submission.md, ADR-0013). Integration tests pass; live actual Stable gameplay submitted scores **235/236** on 91011 and **239** on 92011 (HTTP 200 charts, PostgreSQL `server_computed`/`competitive`, replays `235/236/239.osr`); actual client rendered Global Ranking + Personal Best. Provider failure/recovery verified live (503 → 200). |
| Stable-format submissions via core ScoreService | community | Integration-tested | v0.2.0: legacy bitmasks, online-checksum idempotency keys, full lifecycle verified at service level |
| Raw TCP transport (port 13381-style) | — | Not investigated | Future milestone; necessity not established by protocol evidence |
| Tournament client | community | Not investigated | |

## osu!lazer

Evidence is **primary** (ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
ppy/osu-server-spectator @ `69129dd`).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| OAuth2 password grant | primary | **Actual-client verified** | actual lazer client logged in 2026-12-19 (password grant, client_id 5) and auto-logins thereafter; form params + JSON shape per OAuth.cs |
| OAuth2 refresh token grant | primary | Integration-tested | Rotation; old tokens revoked |
| OAuth error shape | primary | Integration-tested | error/message/hint |
| `GET /api/v2/me/{ruleset?}` | primary | **Actual-client verified** | client profile panel renders; APIMe field subset; gaps documented |
| Bearer auth + 401 shape | primary | Integration-tested | |
| `GET /api/v2/users/lookup/` and `/api/v2/users/?ids[]=…` | primary | **Actual-client verified** (v0.4.3) | `1a4b44b`: authenticated, ≤50 IDs, deduplicated, invalid/unknown/restricted handled honestly; actual Lazer dashboard resolved `labstable Online`; integration test `notifications_ws::users_lookup_reports_profile_and_online_presence` |
| Credential kind enforcement | primary+community | Integration-tested | Stable-MD5 accounts cannot use password grant |
| OAuth client validation (registry, secrets, grant allowlists) | primary (OAuth2) | Integration-tested | v0.2.0: operator-issued clients; open development mode without a registry (warned) |
| Refresh-token rotation + concurrent-reuse detection | primary (OAuth2 BCP) | Integration-tested | v0.2.0: compare-and-swap rotation; reuse revokes the session |
| Solo score token creation (`POST …/solo/scores`) | primary | **Actual-client verified** | v0.4.0: actual client requested a token after gameplay (multipart/form-data — fixed in `f481b14`); exact checksum + ruleset match (stricter than osu-web converts); token ids kept in Int64 range (`e5ebf4c`). v0.4.1 (`0b9f1cd`, migration 0009, ADR-0010): tokens persisted in PostgreSQL with explicit pending/consumed/expired states, atomic compare-and-swap consumption, idempotent retry; restart-during-pending-submission recovery verified live |
| Solo score submission (`PUT …/solo/scores/{token}`) | primary | **Actual-client verified** | v0.4.0: actual client's SS/100% run submitted → 200 → PostgreSQL row → PB + global leaderboard rendered in the client (report rows 8–11); JSON subset, server-derived identity, idempotent replays, server pp. v0.4.1: accuracy recomputed server-side from submitted statistics + maximum_statistics with pinned judgement weights; actual-client submission verified `server_computed` + competitive; tokens now PostgreSQL-backed (restart recovery verified live) |
| Score validation states (competitive / unranked / rejected) | primary+community | Unit-tested + actual-client verified (v0.4.1) | v0.2.0: nagoya-scoring; unverified accuracy is never competitive. v0.4.1 (`9eac507`, migration 0008): judgement-weight accuracy recomputation (ppy/osu @ `88a1332` ScoreProcessor weights) with conservation/accuracy/combo/grade cross-checks; incomplete maximum_statistics → client-reported, non-competitive |
| Performance calculation (rosu-pp 4.0.1, pinned) | primary (rosu-pp) | Unit-tested | v0.2.0: all four rulesets; pinned regression values on synthetic maps; differential any-mode vs mode-specific paths |
| Beatmap metadata provider (official API v2) | primary | Unit-tested | v0.2.0: checksum lookup, status sync, caching, rate limit/retry; live use requires operator credentials |
| Beatmap lookup (`GET /api/v2/beatmaps/lookup`) | primary | **Actual-client verified** | v0.4.0 (`d1d517c`): issued by the actual client during .osz import (`APIBeatmapMetadataSource.TryLookup`); without it no online ID and no score token |
| Batch beatmap lookup (`GET /api/v2/beatmaps?ids[]=…`) | primary | Integration-tested (v0.7.0 follow-up) | `GetBeatmapsRequest` (≤50 IDs, `beatmaps/?ids[]=…`) → osu-web `BeatmapsController@index`: `{beatmaps: [APIBeatmap…]}` ordered by ID with nested `beatmapset`, unknown IDs omitted, unavailable provider 503; addresses the actual-client 404 observed in the 2026-12-21 lab run |
| Beatmap discovery / search / set details / .osz download | primary | **Actual-client verified** | v0.4.0 (`aa85d57`): actual client browsed, selected and played a served set; search filters honored honestly (`7316156`); tags space-joined (`fc92354`); non-nullable fields omitted not nulled (`4d912b7`) |
| Beatmap difficulty attributes + dates in API JSON | primary | **Actual-client verified** | v0.4.0 (`1213b80`): drain/cs/accuracy/ar + submitted/ranked dates; set panel previously rendered 0s / "vor 2027 Jahren", now correct |
| Beatmap content statistics in API JSON | primary | **Actual-client verified** | v0.4.0 (`15b0478`): bpm/hit_length/total_length/object counts derived from the .osu body; set page previously rendered 00:00/0 |
| `GET /api/v2/news` | primary | **Actual-client verified (empty listing, v0.4.0); populated listings integration-tested (v0.8.0), actual-client NOT TESTED** | v0.4.0 (`ad43383`): honest empty listing. v0.8.0: real operator-published posts (migration 0017, `nagoya publish-news`) in the same `GetNewsResponse` shape; documented deviations (Nagoya-defined cursor object, markdown `content_markdown`, omitted `edit_url`/`first_image`, derived preview) in `docs/protocol/lazer.md` §8 |
| Leaderboards / personal bests / global ranking / statistics | community (bancho.py formulas) | **Actual-client verified** (lazer solo) | v0.4.0: actual client retrieved its PB panel and the global leaderboard after submitting; per (ruleset, category, partition); deterministic ordering; paginated |
| Relax/Autopilot categories | community | Integration-tested | v0.2.0: separate partitions, score-ordered (no pp model exists); actual-client finding 2026-12-20: the client's Autopilot (ReplayPlayer) never submits scores |
| Stable/Lazer ranking partitions | — (policy, ADR-0007) | Integration-tested | v0.2.0: separate until semantics are demonstrably comparable |
| Chat channels list/show (`GET /api/v2/chat/channels[/{id}]`) | primary | Integration-tested | v0.3.0: ListChannelsRequest/GetChannelRequest; ChannelTransformer field subset; current_user_attributes include |
| Channel join/part (`PUT/DELETE …/channels/{id}/users/{user}`) | primary | Integration-tested | v0.3.0: JoinChannelRequest/LeaveChannelRequest; path user must be the caller (osu-web) |
| Message history (`GET …/channels/{id}/messages`) | primary | Integration-tested | v0.3.0: GetMessagesRequest; limit clamped 1..=50; since/until pagination (osu-web semantics); block/mute sender filter (Message::filter) |
| Message submission (`POST …/channels/{id}/messages`) | primary | Integration-tested | v0.3.0: PostMessageRequest (message/is_action/uuid); client-UUID idempotency; 429 on rate limit |
| Private conversations (`POST /api/v2/chat/new`) | primary | Integration-tested | v0.3.0: CreateNewPrivateMessageRequest/Response; friend-only DM default; 422 unknown target |
| Chat updates (`GET /api/v2/chat/updates`) | primary | Integration-tested | v0.3.0: GetUpdatesRequest; **returns immediately (no long-poll hold)**; history-since merged with the shared realtime outbox, deduped by message ID; presence lists the user's channels |
| Friends (`GET/POST /api/v2/friends`, `DELETE …/{id}`) | primary | Integration-tested | v0.3.0: GetFriendsRequest/AddFriendRequest (`target` query param)/DeleteFriendRequest; APIRelation + AddFriendResponse shapes |
| Blocks (`GET/POST /api/v2/blocks`, `DELETE …/{id}`) | primary | Integration-tested | v0.3.0: GetBlocksRequest/BlockUserRequest/UnblockUserRequest; enforced across both gateways |
| Chat realtime transport | primary | **Actual-client verified** | v0.3.1: notifications WebSocket at `/api/v2/notifications/ws` (URL advertised via `GET /api/v2/notifications` → `notification_endpoint`); client sends `chat.start`/`chat.end`, receives `chat.message.new` (with mandatory `users` sender array), `chat.channel.join`/`chat.channel.part`; verified bidirectionally with the actual lazer client 2026-12-19 (docs/verification/actual-client-report.md). REST remains the history/catch-up path |
| Channel show (`GET …/channels/{id}`) | primary | **Actual-client verified** | v0.3.1 fix: response is `GetChannelResponse` `{"channel":…,"users":[…]}`, 404 for non-members (osu-web `ChannelsController@show`); bare-object shape crashed the actual client (NRE) before the fix |
| Chat ack heartbeat (`POST /api/v2/chat/ack`) | primary | **Actual-client verified** | v0.3.1: `ChatAckRequest`/`ChatAckResponse` (`{silences:[]}`); re-affirms shared presence; multipart params accepted; silences not implemented (client default: none) |
| Reports (`POST /api/v2/reports`) | primary | Integration-tested (v0.8.0); actual-client NOT TESTED | osu-web `ReportsController@store` + ppy/osu `ChatReportRequest`/`UserReportRequest`: `user` and `message` reportable types, 204/404/422/403 semantics, per-reporter rate limit; message authors resolved via the `find_message_by_id` port; deviation: comments appended to the reason text (docs/protocol/lazer.md §8) |
| Mark-as-read (`PUT …/channels/{id}/mark-as-read/{msg}`) + shared read state | primary | Implemented + live-verified via REST (v0.4.1); shared state **actual-client verified** (v0.4.3) | `37df6bc`, migration 0010: persists `channel_members.last_read_message_id`; 204; path user must be caller. v0.4.3 `4ab8f45`: chat JSON exposes top-level `last_read_id`/`last_message_id` and `current_user_attributes.last_read_id`; sending marks sender read; live Lazer message 15 auto-marked user 5 `last_read_message_id=15`; Stable `/web/osu-markasread.php` writes shared state (integration-tested). Actual-client-triggered Lazer `PUT mark-as-read` not separately observed (sender auto-read covers) |
| Remaining API v2 surface | primary | Investigated | Not implemented |
| SignalR metadata hub (`/signalr/metadata`) + stable-presence bridge | primary | **Actual-client verified** (connection v0.4.0; cross-client presence display v0.4.3) | v0.4.0 (`b351675`/`0ae9b3f`/`38f92fc`): `nagoya-signalr` crate (MessagePack hub protocol, JSON handshake, VarInt framing, WebSocket transport, negotiate tokens). v0.4.3 `1a4b44b`: shared `PresenceService` events bridge into the metadata hub with lag resync; actual Lazer dashboard resolved `labstable Online` via `GET /api/v2/users/lookup/?ids[]=3&ruleset_id=0`; Stable polling received Lazer `USER_PRESENCE`/`USER_STATS`; both clients reconnected after server restart |
| SignalR spectator hub (`/signalr/spectator`) | primary | **Replay upload actual-client verified; live spectating not implemented** | v0.4.3 (`cf70b46`): negotiate + WebSocket + MessagePack positional decoding for `BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`; `StartWatchingUser` returns an explicit not-implemented error; multiplayer/referee remain honest 404; timestamp extension support in `nagoya-signalr`. Actual lab Lazer uploaded scores 237/238 (`bytes=13317 frames=1208`, `bytes=9928 frames=1112`); blobs attached as `.osr`; client reconnected after server restart |
| Replay upload (SignalR spectator) | primary | **Actual-client verified** (v0.4.3) | v0.4.3 (`cf70b46`, ADR-0014): bounded frame accumulation, `.osr` + Lazer extension JSON + LZMA (`lzma-rs = 0.3.0`), token→score association, atomic `ReplayService` attach, `GET /api/v2/scores/{id}/download`, `has_replay` true after attachment; portable soak PASS. Actual Lazer scores 237 (91011) and 238 (92011) uploaded and persisted (`stable_osr`); actual client download/playback verified from a fresh home |
| SignalR multiplayer hub (`/signalr/multiplayer`) | primary | **Actual-client verified for negotiate/connect/lounge/room-create (v0.7.0, 2026-12-21); full match journey NOT TESTED** | negotiate + WebSocket + MessagePack on the shared `MultiplayerService`; room methods (create/join/leave/invite/transfer/kick/settings/state/availability/mods/match requests/start/abort/playlist ops), snapshot completions, researched callbacks via router forwarder, reconnect with idempotent rejoin; 11 codec golden tests byte-exact vs independent fixtures + 8 real-WebSocket integration tests. Actual lazer (2026-12-21 lab): negotiate 200 + WebSocket + `OnlineMultiplayerClient connected!`; lounge `GET /api/v2/rooms?category=realtime` 200 rendered; room created via hub and full room UI rendered without crash (after fixing the creation-time `PlaylistItemAdded` duplicate-push defect found in that run). Ready-up BLOCKED by lab content (beatmap .osz not downloaded client-side); batch beatmap lookup `GET /api/v2/beatmaps/?ids[]=` was unimplemented at that run (honest 404, degraded room metadata display) and is now implemented (v0.7.0 follow-up, integration-tested). Unsupported methods (matchmaking, ranked play, style, skip-intro, spectating) error explicitly; `/signalr/referee` remains an honest 404; spectator live-watching methods error honestly |
| Replay download (`GET /api/v2/scores/{id}/download`) | primary | **Actual-client verified** (v0.4.3) | `f209219` (ADR-0011): honest 404 when no replay exists; 200 with MD5 re-verification at serve time; blob re-checked for `has_replay`. Actual Lazer in fresh home: F1 issued `DownloadReplayRequest GET /api/v2/scores/238/download` → 200, imported replay and entered `ReplayPlayer` (`Watching lablazer play …`) |
| Client version checks | primary | Investigated | osu-server-spectator `CLIENT_CHECK_VERSION`; not implemented |
| User profiles (`GET /api/v2/users/{user}/{mode?}`) | primary | **Actual-client verified** (v0.5.0) | after fix `443cabe`: trailing-slash `users/{id}/?key=id`, real `statistics` + `statistics_rulesets`, `profile_order` with implemented sections, real `scores_best/first/recent/pinned_count`; own/empty/taiko-switch profiles render; restricted → 404; unstored fields omitted, never fabricated |
| User search (`GET /api/v2/search?mode=user`) | primary | **Actual-client verified** (v0.5.0) | exact/prefix/partial/unknown/empty rendered in dashboard user search; selecting result opens profile; deterministic ordering; restricted excluded; empty query no request; other modes honest empty |
| Per-user score listings (`GET /api/v2/users/{user}/scores/{best,recent,firsts,pinned}`) | primary | **Actual-client verified** (v0.5.0; include_fails actual NOT TESTED) | real stored scores in (ruleset, Vanilla, Lazer) bucket; Best/Firsts/Recent/Pinned rendered with beatmap metadata + counts; Recent Show More `offset=5&limit=51` works; `include_fails` integration-tested only (no failed genuine score); Vanilla-only (no `variant`) |
| Global rankings (`GET /api/v2/rankings/{mode}/{performance,score}`) | primary | **Actual-client verified** (v0.5.0; pagination API-level; country filter v0.9.1 integration + web-E2E verified) | performance + ranked-score tabs 200 and render matching DB; player link opens profile; page + cursor integration-tested (client has no page control); `?country=XX` filter supported since v0.9.0, pushed into storage queries in v0.9.1 (correct pagination/positions, `country_rank` per entry); filters → 400 |
| Country rankings (`?country=XX` on global rankings) | primary | Integration-tested + web-E2E verified (v0.9.1); actual-client NOT TESTED | optional user-controlled ISO 3166-1 alpha-2 `country_code` (migration 0018, validated, never IP-inferred); storage-level filter (`ScoreRepository::global_ranking_sorted_in_country`, memory + PostgreSQL adapters, restricted users excluded); correct pagination after filtering, accurate positions, `country_rank` field, total = filtered count; global path unchanged; memory/PostgreSQL parity test; no mandatory IP geolocation |
| Score details (`GET /api/v2/scores/{id}`) | primary | Integration-tested + direct HTTP (v0.5.0); client uses inline details (actual verified) | bearer; user/beatmap/beatmapset includes; real `rank_global`; restricted owner → 404; pinned client renders tooltip/SoloResultsScreen details from embedded score objects and never calls this endpoint |
| Score pins (`PUT/DELETE /api/v2/score-pins/{id}`) | primary | Integration-tested + owner-API/profile actual verified (v0.5.0); UI pin/unpin **BLOCKED** | migration 0011 `score_pins`; owner-enforced (204 idempotent / 422 unknown / 403 foreign); `current_user_attributes.pin` honored; actual client lacks any pin UI/request in ppy/osu `88a1332`; profile Pinned section/count reflected HTTP pin state and cleared on unpin |
| Beatmapset favourites (`POST /api/v2/beatmapsets/{id}/favourites`, `GET /api/v2/me/beatmapset-favourites`, `s=favourites` search) | primary | **Actual-client verified** (v0.5.0) | heart favourite/unfavourite toggles DB + list + search filter; count refreshes on reload/search (client ignores POST count); restart persistence verified; migration 0011; unknown set 404; filter fails closed without viewer |
| Realtime room events (`GET /api/v2/rooms/{id}/events`) | primary | Integration-tested (v0.7.0 follow-up) | osu-web `RoomsController@events` / `RealtimeRoomEvent` / `PlaylistItemTransformer` (osu-web @ 110e9d0) + spectator `MultiplayerEventDispatcher` (osu-server-spectator @ 69129dd): typed event types (`room_created`, `room_disbanded`, `player_joined`, `player_left`, `player_kicked`, `host_changed`, `game_started` with detail, `game_aborted`, `game_completed`), durable memory/PostgreSQL repository (migration 0016), ascending ordering, `limit` 1..101, `after`/`before` precedence, visibility matching room details, 422 for playlist rooms; details/scores/beatmaps/users includes. Deviation: closed/restarted ephemeral rooms keep durable event rows but REST returns 404 (consistent with room details). PostgreSQL persistence/pagination test verified against real PostgreSQL 18 (v0.7.0 follow-up) |
| Persistent notifications live push + verified generation | primary | Integration-tested (v0.7.0 follow-up); actual-client NOT TESTED | osu-web `NotificationTransformer`, `NewPrivateNotificationEvent`, `Message::dispatchNotification` / `ChannelMessage` / `ChannelMention` (osu-web @ 110e9d0); ppy/osu `NewPrivateNotificationEvent`/`SocketMessage` (88a1332): `channel_message` (PM) and `channel_mention` (public) generation with idempotent per-message keys, recipient/source/block filters; notifications WebSocket sends `{event:"new", data}` regardless of `chat.start` with per-session dedup; REST bundle remains reconnect catch-up; mark-read verified. Unsupported `room_invite`/`report_resolved` persistent rows not invented |
| Multiplayer rooms REST (`GET/POST /api/v2/rooms`, `GET/DELETE /api/v2/rooms/{id}`, `PUT/DELETE …/users/{user}`) | primary | Integration-tested (v0.6.0 discovery; v0.7.0 creation/membership); discovery actual-client verified (v0.7.0 lab: lounge list rendered) | backed by the shared `nagoya-multiplayer` service. v0.7.0: public discovery/details with optional viewer; researched `mode`/`status`/`category`/`type_group`/`limit` filters; `POST` creation (playlist rooms per the REST contract, realtime types mapped, matchmaking/ranked rejected 422); join/part self-only with password query param; owner close with realtime rooms rejected 422 per the researched contract; playlist include in room JSON. v0.7.0 follow-up: room aggregate leaderboard and playlist score token/submission/index/detail/user-best routes with attempt limits, mod validation, idempotent submission and durable high scores (migration 0015; memory + PostgreSQL adapters, synthetic HTTP integration-tested and real PostgreSQL 18 persistence/concurrency tests verified). Documented deviations: 64-char name bound (research: 100), `channel_id` omitted, 16 fixed slots (`max_participants` validated but not applied), no beatmap-provider validation of playlist items, room events route not implemented (honest 404). 13 + 3 HTTP integration scenarios |
| Rank history | primary + Nagoya-defined API | v0.10.0: persistent snapshots + `GET /api/v2/users/{user}/rank-history/{mode}` integration-tested + web E2E; actual-client NOT TESTED | `rank_history` migration 0020, restricted excluded, bounded retention, no backfill; the pinned client's old profile rank-history include remains omitted rather than fabricated |
| Notifications store + acknowledgment (`GET /api/v2/notifications`, `POST …/mark-read`) | primary | Integration-tested (v0.6.0, hardened v0.7); actual-client NOT TESTED | persistent per-recipient notifications (migration 0013; documented deviation from osu-web's shared-row + user_notifications split — API shape unchanged); bundle with `unread_count`, no-store, honest `has_more` (v0.7); mark-read by IDs or all (204, recipient-scoped, idempotent), malformed JSON → 400 acknowledging nothing (v0.7); storage failures → honest 404/500, never fake success (v0.7); restricted readers/sources treated as nonexistent per ADR-0008 (v0.7); `details` validated as a JSON object at creation (v0.7); optional creation idempotency key (migration 0014, v0.7); `object_id` serialized as string per client model; live PostgreSQL tests |
| Beatmap provider chain (`NAGOYA_BEATMAP_PROVIDERS`) | — (Nagoya architecture) | Unit-tested + live chain/actual local use (v0.5.0) | priority-ordered `ProviderChain`; Unknown fall-through, Unavailable-wins, per-attempt timeout, bounded downloads, capability discovery; live `mock,local` fallback + download checksum/bound + corrupt-file 503 verified; actual client discovery/search/details/import uses local provider; official live timeout unit-tested only |

## Shared / crossplay

| Feature | Level | Notes |
|---|---|---|
| Shared accounts | Integration-tested | One storage, two credential kinds (ADR-0005) |
| Shared sessions | Integration-tested | Same session service for both gateways |
| Shared presence | **Actual-client verified** (v0.4.3) | Shared `PresenceService` broadcasts bridged into Lazer metadata hub (`1a4b44b`); actual Stable and Lazer simultaneously online, Lazer dashboard showed `labstable Online`; Stable received Lazer presence/stats; both reconnected after restart |
| Unified competitive leaderboards | Not implemented (policy) | v0.2.0: separate Stable/Lazer partitions (ADR-0007) until scoring semantics are demonstrably comparable |
| Shared score lifecycle (both gateways → one ScoreService) | — | Integration-tested | v0.2.0: gateways normalize to one submission domain |
| Shared social graph (friends, blocks, mutes) | — | Integration-tested | v0.3.0: one SocialService + SocialRepository for both gateways; cross-client tests verify stable↔lazer visibility |
| Shared chat delivery (both gateways → one router) | — | Integration-tested | v0.3.0: stable consumes push outboxes; lazer consumes the same SocialEvent stream merged with history; 10-scenario cross-client suite |
| Shared moderation (reports, silences, kicks, restriction) | — | Integration-tested | v0.3.0: moderator privilege enforced server-side in the service; append-only audit log; admin CLI verified against live PostgreSQL |

## Known limitations (v0.4.1 + v0.4.3)

1. **osu!stable actual-client verification is substantial but has
   disclosed gaps (v0.4.2).** On macOS (Apple M5, Whisky Wine 11.19)
   login success/failure, session, polling/ping-pong, stats/presence
   packets, channel discovery/auto-join/join/part, friends list/add/
   remove, client-authored public and private chat, peer→client chat,
   peer status updates, explicit logout/re-login with peer-observed
   presence, server-restart recovery, stable web endpoints, synthetic
   beatmap import/metadata/leaderboard retrieval (lab-seeded rows),
   gameplay rendering, mouse + keyboard gameplay and results screens
   are actual-client verified (as of v0.4.2). Remaining: audible audio is
   NOT TESTED (manual listening required); stable score submission is
   live actual-client verified on the v0.4.3 verification branch with
   the isolated Rijndael-256 provider (scores 235/236/239) and replay
   retrieval (`osu-getreplay.php`); `osu-markasread.php` is
   integration-tested and shares read state with Lazer (Stable-triggered
   call not observed — NOT TESTED); `lastfm.php`/`osu-rate.php` remain
   honest 404s. Startup can
   intermittently exit with Wine-side access violations (opener retries),
   an `Unsupported operating system` modal must be acknowledged via
   normal GUI interaction (never disabled/bypassed), and official
   updater/asset HTTPS traffic is un-intercepted and distinct from lab
   Bancho traffic. Summary here:
   [verification/actual-client-report.md](verification/actual-client-report.md)
   and [verification/macos-stable-environment.md](verification/macos-stable-environment.md).
2. Stable evidence is community-sourced; packet layouts could differ from
   current official Bancho behavior in unverified ways.
3. ~~Stable score submission endpoint is not implemented~~ **Resolved on
   the v0.4.3 branch and actual-client verified** (ADR-0013):
   Rijndael-256-CBC decryption uses the isolated pinned Bouncy Castle C#
   2.6.2 helper; `NAGOYA_RIJNDAEL_PROVIDER` enables the endpoint (unset =
   honest 404). Integration-tested and live actual Stable gameplay
   submissions 235/236/239 persisted with charts/PB/leaderboard and
   provider failure/recovery (503 → 200) verified
   (docs/verification/actual-client-report.md).
4. ~~Lazer slider-tick accuracy~~ **Resolved in v0.4.1** (`9eac507`):
   accuracy is recomputed server-side from submitted `statistics` +
   `maximum_statistics` with pinned ruleset-specific judgement weights.
   Plays lacking complete maximum statistics still fall back to
   client-reported accuracy and are **not competitive** (ADR-0007
   policy preserved).
5. Relax/Autopilot rankings are score-ordered (no performance model
   exists); they never receive pp. Actual-client finding 2026-12-20: the
   client's Autopilot mode never submits scores at all (ReplayPlayer).
6. Stable and lazer rankings are separate partitions (ADR-0007).
7. ~~Pending lazer score tokens are in-memory~~ **Resolved in
   v0.4.1** (`0b9f1cd`, ADR-0010): PostgreSQL-backed tokens with
   explicit lifecycle states; restart recovery and idempotent retry
   verified live. The in-memory adapter remains for deterministic
   development/tests.
8. ~~Replay upload transport not implemented~~ **Resolved and
   actual-client verified in v0.4.3** for lazer (SignalR spectator upload
   subset) and stable (submission-attached `.osr`): bounded spectator
   frames serialize to `.osr`/LZMA and attach via `ReplayService`;
   download and `has_replay` re-verification work. Actual Lazer scores
   237/238 uploaded and a fresh-home client downloaded/played score 238;
   actual Stable score 239 was downloaded via `osu-getreplay.php` and
   played. Live spectating remains unimplemented.
9. Geolocation is not implemented (presence sends country 0 / 0,0
   coordinates). `country_code` is an optional user-controlled profile
   field (v0.9.0+, migration 0018), never IP-inferred; `/me` and user
   JSON include it when set.
10. ~~Global ranks refresh only on the submitting player's own record~~
    **Resolved in v0.4.1** (`19dd85d`): `nagoya recalculate-rankings`
    performs a reproducible full-ranking recalculation (optionally
    filtered by ruleset/category/partition). Score recalculation after
    algorithm migrations remains supported via `algorithm_version` +
    `inputs_digest`.
11. Channel player counts at login are true member counts when the
    social service is attached (v0.3.0); without it they approximate
    online user counts (development fallback).
12. Hardware/anti-cheat hashes from stable logins are parsed but not
    persisted; the stable online checksum therefore cannot be recomputed
    for verification (it still serves as the idempotency key).
13. In-memory storage mode is ephemeral (development only).
14. Multiplayer rooms/matches are implemented for stable Bancho
    packets (v0.6.0, defect-hardened v0.7.0), the lazer realtime
    `/multiplayer` hub (v0.7.0, core room methods; matchmaking,
    ranked play, referee, user style, skip-intro and spectating
    states explicitly unsupported) and the lazer room REST surface
    (v0.7.0 creation/membership; room score token/submission,
    leaderboard and events routes remain unimplemented). Cross-client
    multiplayer shares one service but wire-level interoperability is
    not claimed. Live spectator remains unimplemented (spectator
    upload methods exist, live watching errors honestly).
    Actual-client verification of all multiplayer flows is NOT TESTED
    in this environment.
15. Without a configured OAuth client registry the lazer gateway accepts
    any client identity (open development mode, warned at startup; not
    for production).
16. **Mute has no client wire operation** (stable has no mute
    packet; osu-web has no mute endpoint): muting is enforced
    server-side in the shared service and tested, but users cannot
    mute themselves from a client yet — they can block instead.
17. **Lazer chat updates return immediately** (no long-poll hold);
    clients poll more frequently than against osu-web. Kick
    notifications reach lazer clients via presence reconciliation /
    permission failures, not a dedicated event.
18. **Presence is not block-filtered**: blocked users still appear
    online to the blocker (message delivery is filtered; presence
    hiding is future work).
19. **Stable friend add/remove requires the target to exist** but not
    to be online (bancho.py requires online targets) — a documented
    difference enabling persistent friendships.
20. Lazer response JSON emits the field subset Nagoya can honor;
    unset fields default client-side. `relation_type` is lowercase
    (osu-web shape; the client reads case-insensitively).
21. ~~Reports have no client wire endpoint~~ **Resolved in v0.8.0**:
    `POST /api/v2/reports` implements the osu-web
    `ReportsController@store` contract for `user` and `message`
    reportable types (integration-tested; actual-client NOT TESTED).
    Documented deviation: comments are appended to the single stored
    reason text.
22. ~~Mark-as-read is not implemented~~ **Resolved in v0.4.1**
    (`37df6bc`, migration 0010): `PUT …/mark-as-read/{msg}` → 204 +
    persisted per-channel read state; ownership enforced. The
    actual-client-triggered call was not observed this session (the
    client considered the channel read); the endpoint is verified via
    REST against the live server and by integration tests.
23. ~~Lazer presence display of other users in the client UI not
    actual-client verified~~ **Resolved in v0.4.3**: shared presence is
    bridged into the metadata hub and the actual Lazer dashboard showed
    `labstable Online` (user lookup endpoint + stable presence bridge,
    `1a4b44b`), verified with simultaneous actual Stable and Lazer
    clients. Stable→Lazer and Lazer→Stable chat/read state and restart
    recovery were observed in the same run.
24. **Beatmap set pages show zero play/favourite counts and no fail-time
    graph** — play counts are not yet aggregated from stored scores and
    no ratings system exists; the fields are honest zeros, not fabricated
    values.
25. ~~Stable web endpoints observed but not implemented~~ **Resolved/
    updated in v0.4.2/v0.4.3**: `bancho_connect.php`,
    `osu-getfriends.php`, `osu-getbeatmapinfo.php`,
    `osu-osz2-getscores.php`, `osu-getreplay.php` and
    `osu-markasread.php` are implemented in the Bancho gateway with
    shared services; replay download is actual-client verified in v0.4.3
    and the others via actual client in v0.4.2. `a.localhost/{id}`
    serves optional operator files or honest 404. Non-core endpoints
    observed from the client (`lastfm.php`, `osu-rate.php`) remain
    honest 404s.
26. **macOS Stable laboratory runtime constraints**: requires an
    Apple Silicon/x86_64 host with Rosetta 2 (Apple Silicon), Xcode CLT
    `swiftc`, Docker/OrbStack for rootless loopback :443 publishing
    (or equivalent privileged setup), Homebrew OpenSSL 3 for certificate
    extensions, and a pinned external Whisky engine verified by SHA-256;
    no existing user prefix is reused or modified. Startup crashes and
    modal acknowledgement are documented in the verification report.

## v0.4.3 verification notes (2026-12-20/21)

> Final `verify/v0.4.3` actual-client results are summarized at the top
> of this document and in `docs/verification/actual-client-report.md`
> (v0.4.3 final verification section). The notes below preserve the
> earlier v0.4.3 initial run context, including the historical host lock
> that was resolved for the final run.

- **Rust-first, not Rust-only policy** documented in AGENTS.md §5 and
  ADR-0005; non-Rust dependency requirements enforced for the pinned
  Bouncy Castle C# 2.6.2 helper (narrow interface, MIT license, version
  pinning, security assessment, reproducible NativeAOT build, integration
  tests, optional deployment).
- **Historical initial-run limits (superseded by final `verify/v0.4.3`
  section above)**: during the earlier v0.4.3 run the macOS host display
  session was locked (`loginwindow` + display shield), Stable had
  intermittent Wine startup crashes/updater loops, and no lab-patched
  Lazer endpoint existed. The final verification run on an unlocked host
  with the lab Lazer build resolved those blockers and verified live
  Stable submission/replay, Lazer replay upload/playback, two-client
  presence/chat/read state, restart recovery and provider
  failure/recovery.
- **Operational measurements** (macOS M5, 16 GiB, release binary,
  PostgreSQL lab cluster, shared DB): 128 concurrent submissions (16
  workers) completed in 0.139 s with 0 errors; 16-way duplicate-token
  race returned one score id; 12 replay uploads of 60 frames produced
  682-byte `.osr` downloads each and +8184 bytes / 12 files in the replay
  store; token expiry 404 PASS; reconnect upload PASS; RSS ~30–34 MB
  during workload; connection count stabilized at 17 for the shared
  database (includes the other lab instance); SIGTERM graceful shutdown
  exit 0. See the actual-client report v0.4.3 section for commands.
