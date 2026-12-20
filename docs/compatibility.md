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

> **Honest status (v0.4.3 branch, 2026-12-20):** stable score submission
> is **implemented and integration-tested** through the isolated Bouncy
> Castle Rijndael-256 provider (ADR-0013), and the captured actual Stable
> client submission request (`b20261118.1`) was accepted by the fixed
> endpoint (HTTP 200 charts, PostgreSQL row, `.osr` replay stored). A live
> actual-client gameplay→submission GUI re-run after the endpoint fix was
> **BLOCKED** because the host macOS display session became locked
> (`loginwindow` shield; occasional Wine `AccessViolation` startup
> crashes); this is recorded honestly in the v0.4.3 verification report.
> Lazer spectator replay upload (`BeginPlaySessionV2`/
> `SendFrameDataV2`/`EndPlaySessionV2`) is **implemented and
> integration-tested** end-to-end (SignalR MessagePack → bounded frames →
> `.osr`/LZMA → `ReplayService` → download), and operational soak checks
> passed with measurements; **actual osu!lazer replay upload/retrieval
> and two-actual-client coexistence were NOT TESTED/BLOCKED** on this host
> (no lab-patched lazer endpoint; locked display). The v0.4.2 actual
> Stable verification and v0.4.0/v0.4.1 actual Lazer verification below
> remain the latest actual-client evidence where still accurate.
>
> **Previous status (v0.4.2, 2026-12-20):** the **actual osu!stable
> client is actual-client verified on macOS (Apple M5, macOS 27.2.1,
> Whisky 4.8.11 = Wine 11.19 with CrossOver patches)** against Nagoya
> for: login success and wrong-password failure, session establishment,
> polling/ping-pong, stats/presence packets, channel info/auto-join/
> join/part, friends list/add/remove and `osu-getfriends.php`,
> client-authored public and private chat, peer→client chat and status
> updates, explicit logout/re-login with peer-observed presence,
> server-restart recovery, stable web endpoints (`bancho_connect.php`,
> `osu-getbeatmapinfo.php`, `osu-osz2-getscores.php`), avatar host
> honest 404, synthetic beatmap import/metadata display, gameplay
> rendering, mouse + keyboard gameplay, completion/results screens,
> and Stable leaderboard retrieval (explicitly **lab-seeded synthetic
> rows**, not online score submissions). Remaining items: audible audio
> is **NOT TESTED** (manual listening required); stable score submission
> is **BLOCKED** on the documented Rijndael-256/ADR-0005 limit (v0.4.2
> crates.io re-evaluation retained the blocker); observed non-core
> endpoints (`osu-markasread.php`, `lastfm.php`, `osu-rate.php`) remain
> honest 404s. See the
> [actual-client verification report](verification/actual-client-report.md)
> and [macOS environment report](verification/macos-stable-environment.md).
> The v0.4.1 Lazer status below remains valid: the lazer login →
> beatmap selection → gameplay → score submission → personal best →
> leaderboard chain **has been verified with the actual osu!lazer
> client**, as has bidirectional realtime chat and the SignalR metadata
> hub connection.
> v0.4.1 additionally verified live: server-side accuracy recomputation
> on an actual-client submission, persistent score tokens surviving a
> server restart mid-submission (with idempotent retry and expired-token
> rejection), mark-as-read (204 + persisted read state), and an honest
> replay-download 404. Not yet verified: two-client presence display,
> client-triggered mark-as-read, replay upload transport.
> Every row below carries its own evidence level; level-6 claims cite the
> report.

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
| Multiplayer packets (26–61, 70–91…) | community | Investigated | Registry documented; not implemented |
| Spectator packets (13–18, 42/43) | community | Investigated | Not implemented |
| Stable web endpoints (`bancho_connect.php`, `osu-getfriends.php`, `osu-getbeatmapinfo.php`, `osu-osz2-getscores.php`) | community | **Actual-client verified** (macOS v0.4.2) | `b832fb6` + `411538c` + `38b8b82`: shared Beatmap/BeatmapSet/Ranking/Social services; actual client received 200s (`getfriends` body `4`; beatmapinfo line for 91011; getscores seeded Stable rows rendered; connect empty 200); unknown/unranked/unsupported scopes honest markers/empty; leaderboard rows were **lab-seeded synthetic rows** |
| Avatar host (`a.localhost/{id}`) | community | **Actual-client verified (404)** / Integration-tested (file serving) | Optional operator `NAGOYA_AVATARS_DIR`; bound numeric id/default.jpg; actual client requested ids and received honest 404 with no operator files; integration tests cover serving |
| Stable score submission (`/web/osu-submit-modular-selector.php`) | community | Implemented + Integration-tested + actual-client request shape accepted; live GUI rerun BLOCKED | v0.4.3: multipart/decryption via isolated Bouncy Castle C# 2.6.2 helper (`nagoya-legacy-crypto`), authentication, bounded parsing, 18-field decoding, beatmap identity/statistics validation via shared ScoreService, server accuracy+pp, idempotency, transactional persistence, ranking, `.osr` replay association, charts/error responses (docs/protocol/score-submission.md, ADR-0013). Integration tests pass; captured actual client request accepted (200 charts, score row 232, replay `232.osr`); full live actual-client rerun BLOCKED by locked host display |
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
| Credential kind enforcement | primary+community | Integration-tested | Stable-MD5 accounts cannot use password grant |
| OAuth client validation (registry, secrets, grant allowlists) | primary (OAuth2) | Integration-tested | v0.2.0: operator-issued clients; open development mode without a registry (warned) |
| Refresh-token rotation + concurrent-reuse detection | primary (OAuth2 BCP) | Integration-tested | v0.2.0: compare-and-swap rotation; reuse revokes the session |
| Solo score token creation (`POST …/solo/scores`) | primary | **Actual-client verified** | v0.4.0: actual client requested a token after gameplay (multipart/form-data — fixed in `f481b14`); exact checksum + ruleset match (stricter than osu-web converts); token ids kept in Int64 range (`e5ebf4c`). v0.4.1 (`0b9f1cd`, migration 0009, ADR-0010): tokens persisted in PostgreSQL with explicit pending/consumed/expired states, atomic compare-and-swap consumption, idempotent retry; restart-during-pending-submission recovery verified live |
| Solo score submission (`PUT …/solo/scores/{token}`) | primary | **Actual-client verified** | v0.4.0: actual client's SS/100% run submitted → 200 → PostgreSQL row → PB + global leaderboard rendered in the client (report rows 8–11); JSON subset, server-derived identity, idempotent replays, server pp. v0.4.1: accuracy recomputed server-side from submitted statistics + maximum_statistics with pinned judgement weights; actual-client submission verified `server_computed` + competitive; tokens now PostgreSQL-backed (restart recovery verified live) |
| Score validation states (competitive / unranked / rejected) | primary+community | Unit-tested + actual-client verified (v0.4.1) | v0.2.0: nagoya-scoring; unverified accuracy is never competitive. v0.4.1 (`9eac507`, migration 0008): judgement-weight accuracy recomputation (ppy/osu @ `88a1332` ScoreProcessor weights) with conservation/accuracy/combo/grade cross-checks; incomplete maximum_statistics → client-reported, non-competitive |
| Performance calculation (rosu-pp 4.0.1, pinned) | primary (rosu-pp) | Unit-tested | v0.2.0: all four rulesets; pinned regression values on synthetic maps; differential any-mode vs mode-specific paths |
| Beatmap metadata provider (official API v2) | primary | Unit-tested | v0.2.0: checksum lookup, status sync, caching, rate limit/retry; live use requires operator credentials |
| Beatmap lookup (`GET /api/v2/beatmaps/lookup`) | primary | **Actual-client verified** | v0.4.0 (`d1d517c`): issued by the actual client during .osz import (`APIBeatmapMetadataSource.TryLookup`); without it no online ID and no score token |
| Beatmap discovery / search / set details / .osz download | primary | **Actual-client verified** | v0.4.0 (`aa85d57`): actual client browsed, selected and played a served set; search filters honored honestly (`7316156`); tags space-joined (`fc92354`); non-nullable fields omitted not nulled (`4d912b7`) |
| Beatmap difficulty attributes + dates in API JSON | primary | **Actual-client verified** | v0.4.0 (`1213b80`): drain/cs/accuracy/ar + submitted/ranked dates; set panel previously rendered 0s / "vor 2027 Jahren", now correct |
| Beatmap content statistics in API JSON | primary | **Actual-client verified** | v0.4.0 (`15b0478`): bpm/hit_length/total_length/object counts derived from the .osu body; set page previously rendered 00:00/0 |
| `GET /api/v2/news` | primary | **Actual-client verified** | v0.4.0 (`ad43383`): honest empty listing; News overlay previously showed "An unobserved error has occurred" on 404 |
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
| Mark-as-read (`PUT …/channels/{id}/mark-as-read/{msg}`) | primary | Implemented + live-verified via REST (v0.4.1) | `37df6bc`, migration 0010: persists `channel_members.last_read_message_id`; 204 on success; path user must be the caller; integration-tested incl. unauthorized updates. Actual-client-triggered call not observed this session (client considered the channel read); endpoint verified live via REST (204 + persisted row) |
| Remaining API v2 surface | primary | Investigated | Not implemented |
| SignalR metadata hub (`/signalr/metadata`) | primary | **Actual-client verified** (connection) | v0.4.0 (`b351675`/`0ae9b3f`/`38f92fc`): `nagoya-signalr` crate (MessagePack hub protocol, JSON handshake, VarInt framing, WebSocket transport, negotiate tokens) + presence/status contracts; actual client connects (`OnlineMetadataClient connected!`, negotiate 200 + WS tunnel). Displaying a second user's presence in the UI: NOT TESTED |
| SignalR spectator hub (`/signalr/spectator`) | primary | **Replay-upload methods integration-tested; live spectating not implemented** | v0.4.3 (`cf70b46`): negotiate + WebSocket + MessagePack positional decoding for `BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`; `StartWatchingUser` returns an explicit not-implemented error; multiplayer/referee remain honest 404; timestamp extension support added to `nagoya-signalr`. Actual-client replay upload NOT TESTED/BLOCKED on this host (no lab-patched lazer endpoint) |
| Replay upload (SignalR spectator) | primary | **Integration-tested** (synthetic lazer client); actual-client BLOCKED/NOT TESTED | v0.4.3 (`cf70b46`, ADR-0014): bounded frame accumulation, `.osr` + Lazer extension JSON + LZMA (`lzma-rs = 0.3.0`), token→score association, atomic `ReplayService` attach, `GET /api/v2/scores/{id}/download`, `has_replay` true after attachment; portable soak upload/download + reconnect checks PASS; live actual-client upload/playback not driven on this host |
| Spectator / multiplayer / referee hubs (unimplemented parts) | primary | Honest 404 / explicit error | `/signalr/multiplayer` and `/signalr/referee` answer 404; spectator live-watching methods error honestly; full live spectating remains out of scope |
| Replay download (`GET /api/v2/scores/{id}/download`) | primary | Implemented + live-verified (v0.4.1) | `f209219` (ADR-0011): honest 404 when no replay exists (verified live); 200 path integration-tested with MD5 re-verification at serve time; blob existence re-checked so `has_replay` never stays true for an inaccessible replay |
| Client version checks | primary | Investigated | osu-server-spectator `CLIENT_CHECK_VERSION`; not implemented |

## Shared / crossplay

| Feature | Level | Notes |
|---|---|---|
| Shared accounts | Integration-tested | One storage, two credential kinds (ADR-0005) |
| Shared sessions | Integration-tested | Same session service for both gateways |
| Shared presence | Integration-tested | Lazer login marks presence; stable clients see it |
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
   implemented/integration-tested on the v0.4.3 branch with the isolated
   Rijndael-256 provider and captured actual-client request acceptance
   (live post-fix GUI rerun BLOCKED by locked display); non-core web
   endpoints (`osu-markasread.php`, `lastfm.php`, `osu-rate.php`) are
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
   the v0.4.3 branch** (ADR-0013): Rijndael-256-CBC decryption uses the
   isolated pinned Bouncy Castle C# 2.6.2 helper under the Rust-first-
   not-Rust-only policy; `NAGOYA_RIJNDAEL_PROVIDER` enables the endpoint
   (unset = honest 404). Integration-tested and actual captured request
   accepted; live actual GUI rerun blocked by locked host display this
   session (docs/verification/actual-client-report.md).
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
8. ~~Replay upload transport not implemented~~ **Resolved on the v0.4.3
   branch for lazer (SignalR spectator upload subset) and stable
   (submission-attached `.osr`)**: bounded spectator frames are serialized
   to `.osr`/LZMA and attached via `ReplayService`; download and
   `has_replay` re-verification work. Live spectating remains
   unimplemented. Actual-client lazer upload/retrieval was NOT TESTED/
   BLOCKED on this host (synthetic integration + soak PASS).
9. Geolocation is not implemented (presence sends country 0 / 0,0
   coordinates; `/me` omits `country_code`).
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
14. Multiplayer and live spectator remain unimplemented (lazer
    multiplayer/referee hubs answer honest 404; spectator upload methods
    exist, live watching errors honestly; stable packets not implemented).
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
21. Reports have no client wire endpoint (filed via the
    service/CLI; osu-web exposes `ChatReportRequest` — a future
    endpoint can map onto the same service method).
22. ~~Mark-as-read is not implemented~~ **Resolved in v0.4.1**
    (`37df6bc`, migration 0010): `PUT …/mark-as-read/{msg}` → 204 +
    persisted per-channel read state; ownership enforced. The
    actual-client-triggered call was not observed this session (the
    client considered the channel read); the endpoint is verified via
    REST against the live server and by integration tests.
23. **Lazer presence display of other users in the client UI is not
    actual-client verified** — the metadata hub connection is (v0.4.0),
    but no second actual client was driven to observe presence rendering.
24. **Beatmap set pages show zero play/favourite counts and no fail-time
    graph** — play counts are not yet aggregated from stored scores and
    no ratings system exists; the fields are honest zeros, not fabricated
    values.
25. ~~Stable web endpoints observed but not implemented~~ **Resolved/
    updated in v0.4.2**: `bancho_connect.php`, `osu-getfriends.php`,
    `osu-getbeatmapinfo.php` and `osu-osz2-getscores.php` are
    implemented in the Bancho gateway with shared services and verified
    with the actual macOS client; `a.localhost/{id}` serves optional
    operator files or answers honest 404. Non-core endpoints observed
    from the client (`osu-markasread.php`, `lastfm.php`, `osu-rate.php`)
    remain honest 404s.
26. **macOS Stable laboratory runtime constraints**: requires an
    Apple Silicon/x86_64 host with Rosetta 2 (Apple Silicon), Xcode CLT
    `swiftc`, Docker/OrbStack for rootless loopback :443 publishing
    (or equivalent privileged setup), Homebrew OpenSSL 3 for certificate
    extensions, and a pinned external Whisky engine verified by SHA-256;
    no existing user prefix is reused or modified. Startup crashes and
    modal acknowledgement are documented in the verification report.

## v0.4.3 branch verification notes (2026-12-20)

- **Rust-first, not Rust-only policy** documented in AGENTS.md §5 and
  ADR-0005; non-Rust dependency requirements enforced for the pinned
  Bouncy Castle C# 2.6.2 helper (narrow interface, MIT license, version
  pinning, security assessment, reproducible NativeAOT build, integration
  tests, optional deployment).
- **Actual-client limits in this session**: macOS host display session
  locked (`loginwindow` + display shield) prevented further GUI runs
  after the first gameplay suite; Stable had intermittent Wine startup
  crashes/updater loops (known environmental). Lazer actual-client replay
  upload/two-client coexistence remain NOT TESTED/BLOCKED on this host.
  All other v0.4.3 claims are integration/unit/soak tested as stated.
- **Operational measurements** (macOS M5, 16 GiB, release binary,
  PostgreSQL lab cluster, shared DB): 128 concurrent submissions (16
  workers) completed in 0.139 s with 0 errors; 16-way duplicate-token
  race returned one score id; 12 replay uploads of 60 frames produced
  682-byte `.osr` downloads each and +8184 bytes / 12 files in the replay
  store; token expiry 404 PASS; reconnect upload PASS; RSS ~30–34 MB
  during workload; connection count stabilized at 17 for the shared
  database (includes the other lab instance); SIGTERM graceful shutdown
  exit 0. See the actual-client report v0.4.3 section for commands.

## nagoya! client (feat/client-foundation, unreleased)

The client foundation milestone implements **original native behavior
and public-format parsing only**. Evidence levels below follow ADR-0006
for engine behavior and the S0–S3 scale of `skin-compatibility.md` §1
for skin features. **No feature is claimed stable-compatible**; every
compatibility question remains open per `skin-compatibility.md` §3 and
`gameplay-engine.md` §15.

| Area | Status | Evidence |
|---|---|---|
| Clock domains, input provenance, bounded queues | Implemented, unit-tested (level 4) | `nagoya-client-platform`/`-input`/`-resources` tests |
| `.osu`/`.osz` parsing (public format) | Implemented, unit+integration-tested (level 4) | `nagoya-client-beatmap` 50 tests incl. exact time parsing, malformed input, limits |
| Deterministic simulation (circles, Native profile) | Implemented, unit+integration-tested (level 4); partition invariance across 6 render schedules proven synthetically | `nagoya-client-gameplay` 42 tests (G00/G01/G03/G04/G05/G10–G12/G14/G19 subsets) |
| LazerReference judgement windows | Implemented as a comparison profile ([OBSERVED-REF] pinned ppy/osu `OsuHitWindows`) | `nagoya-client-gameplay` boundary matrices OD 0/5/8/10 |
| Stable-compat judgement rounding | **NOT IMPLEMENTED — UNRESOLVED** (0.5 vs 1.5 ms public conflict) | `gameplay-verification.md` §4.1 boundary procedure pending |
| Skin package import + `skin.ini` + resolution (F00–F11) | Implemented, **S1 fixture-tested** (independently derived expected traces) | `nagoya-client-skin` 143 tests incl. `tests/conformance.rs` |
| Skin actual-client comparison (S2/S3) | **NOT TESTED** | Mac verification work collects actual-client skin evidence separately |
| Native replay (NGRP v1) record/verify | Implemented, unit+integration-tested (level 4); cross-process hash reproduction demonstrated via `selftest --emit` + `verify-replay` | `nagoya-client-replay` 31 tests; `nagoya-client` selftest 15/15 |
| Legacy `.osr` replay codec | **NOT IMPLEMENTED** (deferred; LZMA + stable quantization OPEN) | `gameplay-engine.md` §15 |
| Sliders/spinners/mania/taiko/catch compilation, mods pipeline | **NOT IMPLEMENTED** (deferred; beatmap parser accepts the formats) | crate docs |
| Rendering / audio device / OS input backends, windowing | **NOT IMPLEMENTED** (headless abstraction + recorder only) | ADR-0015 consequences |
| Proposed V-metric targets (`gameplay-verification.md` §1) | **Targets, not measurements** — no reference-host benchmark has been run | this milestone ran headless deterministic tests only |
