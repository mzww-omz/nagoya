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

> **Honest status: nothing in this matrix has been verified with an actual
> osu! client.** All verification used synthetic Rust clients speaking the
> documented protocols. See "Known limitations" below and
> [manual-verification.md](manual-verification.md) for the reproducible
> procedures required before any level-6 claim.

## osu!stable (Bancho)

All stable-protocol evidence is **community-verified** (bancho.py @
`f10c03a3`; the stable client and official Bancho are closed-source).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| Packet framing, primitives, strings | community | Unit-tested | Golden fixtures hand-derived; proptest; fuzz harness |
| HTTP transport (POST /, cho-token, osu-token) | community | Integration-tested | ADR-0004; raw TCP transport **not implemented** |
| Login request parsing | community | Integration-tested | Body format + version string mirror the reference |
| Login success sequence | community | Integration-tested | Protocol version → login reply → privileges → notification → channels → menu icon → friends → silence → presence/stats |
| Login failure codes (-1, -2) | community | Integration-tested | -1 wrong credentials/malformed; -2 old client (config-gated) |
| Session polling, multi-packet bodies | community | Integration-tested | In-order processing; 400 on malformed |
| Unknown token → notification + restart | community | Integration-tested | Reference behavior |
| Ping/Pong | community | Integration-tested | Byte-exact over live HTTP |
| Status updates (CHANGE_ACTION) | community | Integration-tested | Incl. Relax/Autopilot mode-byte semantics |
| Presence broadcast to other users | community | Integration-tested | Via bounded domain event outboxes |
| User stats/presence requests (85/97/98) | community | Integration-tested | |
| Logout (client 2, server 12) | community | Integration-tested | Session revoked; UserLeft broadcast |
| Channel join/part (63/78) | community | Integration-tested | v0.3.0: persistent membership; join success + channel info (bancho.py `Player.join_channel`); part → channel kick + updated info (`Player.leave_channel`); private channels reject non-invited joins |
| Channel info/auto-join at login (65/67/89) | community | Integration-tested | v0.3.0: auto-join channels are persistent social channels with true member counts; member-count updates broadcast on join/part/kick |
| Chat messages (1/25, server 7) | community | Integration-tested | v0.3.0: public + private delivery via the shared router; no sender echo; PM recipient field is the recipient's own username (bancho.py `Player.send`); silenced senders dropped silently; DM-blocked (100) / target-silenced (101) error packets; offline-target notification |
| Friends list (72, 73/74) | community | Integration-tested | v0.3.0: persistent friendships; list sent at login; add/remove persisted (no response packet, per reference) |
| User blocking / muting | community (block) + Nagoya policy (mute) | Integration-tested | v0.3.0: block = one-directional delivery filter + PM rejection (bancho.py semantics); mute = channel-message filter for the muter only, PMs unaffected; **no stable wire operation for mute** (service-level only) |
| Privileges packet (71) | community | Integration-tested | Nagoya sends actual privileges; reference ORs SUPPORTER (documented difference) |
| Multiplayer packets (26–61, 70–91…) | community | Investigated | Registry documented; not implemented |
| Spectator packets (13–18, 42/43) | community | Investigated | Not implemented |
| Score submission (`/web/osu-submit-modular-selector.php`) | community | Investigated (blocked) | v0.2.0: contract documented in docs/protocol/score-submission.md; endpoint NOT implemented — no audited Rijndael-256 crate exists and ADR-0005 prohibits hand-rolling crypto |
| Stable-format submissions via core ScoreService | community | Integration-tested | v0.2.0: legacy bitmasks, online-checksum idempotency keys, full lifecycle verified at service level |
| Raw TCP transport (port 13381-style) | — | Not investigated | Future milestone; necessity not established by protocol evidence |
| Tournament client | community | Not investigated | |

## osu!lazer

Evidence is **primary** (ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
ppy/osu-server-spectator @ `69129dd`).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| OAuth2 password grant | primary | Integration-tested | Form params + JSON shape per OAuth.cs |
| OAuth2 refresh token grant | primary | Integration-tested | Rotation; old tokens revoked |
| OAuth error shape | primary | Integration-tested | error/message/hint |
| `GET /api/v2/me/{ruleset?}` | primary | Integration-tested | APIMe field subset; gaps documented |
| Bearer auth + 401 shape | primary | Integration-tested | |
| Credential kind enforcement | primary+community | Integration-tested | Stable-MD5 accounts cannot use password grant |
| OAuth client validation (registry, secrets, grant allowlists) | primary (OAuth2) | Integration-tested | v0.2.0: operator-issued clients; open development mode without a registry (warned) |
| Refresh-token rotation + concurrent-reuse detection | primary (OAuth2 BCP) | Integration-tested | v0.2.0: compare-and-swap rotation; reuse revokes the session |
| Solo score token creation (`POST …/solo/scores`) | primary | Integration-tested | v0.2.0: exact checksum + ruleset match (stricter than osu-web converts) |
| Solo score submission (`PUT …/solo/scores/{token}`) | primary | Integration-tested | v0.2.0: JSON subset, server-derived identity, idempotent replays, server pp |
| Score validation states (competitive / unranked / rejected) | primary+community | Unit-tested | v0.2.0: nagoya-scoring; unverified accuracy is never competitive |
| Performance calculation (rosu-pp 4.0.1, pinned) | primary (rosu-pp) | Unit-tested | v0.2.0: all four rulesets; pinned regression values on synthetic maps; differential any-mode vs mode-specific paths |
| Beatmap metadata provider (official API v2) | primary | Unit-tested | v0.2.0: checksum lookup, status sync, caching, rate limit/retry; live use requires operator credentials |
| Leaderboards / personal bests / global ranking / statistics | community (bancho.py formulas) | Integration-tested | v0.2.0: per (ruleset, category, partition); deterministic ordering; paginated |
| Relax/Autopilot categories | community | Integration-tested | v0.2.0: separate partitions, score-ordered (no pp model exists) |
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
| Mark-as-read (`PUT …/channels/{id}/mark-as-read/{msg}`) | primary | Known gap | Observed actual-client request 2026-12-19 → 404; osu-web contract is 204 + persisted read state; not implemented (client treats as fire-and-forget) |
| Remaining API v2 surface | primary | Investigated | Not implemented |
| SignalR hubs (/spectator, /multiplayer, /metadata, /referee) | primary | Investigated | Client is **MessagePack-protocol-only** (actual-client evidence 2026-12-19); contract mapped in docs/protocol/lazer.md §4; not implemented — blocks lazer presence display |
| Replay upload (SignalR spectator) | primary | Investigated | Not implemented; `has_replay` always false |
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

## Known limitations (v0.3.0)

1. **No actual-client verification.** Everything above is synthetic-client
   tested. Real osu!stable/lazer connectivity is unverified; see
   [manual-verification.md](manual-verification.md) for the procedures
   required before any level-6 claim.
2. Stable evidence is community-sourced; packet layouts could differ from
   current official Bancho behavior in unverified ways.
3. **Stable score submission endpoint is not implemented** — blocked on an
   audited Rijndael-256 implementation (docs/protocol/score-submission.md).
   Stable-format submissions are verified at the service level instead.
4. Lazer osu! scores with slider-tick statistics are recorded with
   client-reported accuracy and are **not competitive** until lazer
   judgement-weight accuracy recomputation is implemented (ADR-0007).
5. Relax/Autopilot rankings are score-ordered (no performance model
   exists); they never receive pp.
6. Stable and lazer rankings are separate partitions (ADR-0007).
7. Pending lazer score tokens are in-memory (single-instance; lost on
   restart).
8. Replay upload (lazer SignalR spectator, stable replay storage) is not
   implemented; `has_replay` is always false.
9. Geolocation is not implemented (presence sends country 0 / 0,0
   coordinates; `/me` omits `country_code`).
10. Global ranks refresh on the submitting player's own record; a full
    recalculation pass is future work. Score recalculation after
    algorithm migrations is supported via `algorithm_version` +
    `inputs_digest`.
11. Channel player counts at login are true member counts when the
    social service is attached (v0.3.0); without it they approximate
    online user counts (development fallback).
12. Hardware/anti-cheat hashes from stable logins are parsed but not
    persisted; the stable online checksum therefore cannot be recomputed
    for verification (it still serves as the idempotency key).
13. In-memory storage mode is ephemeral (development only).
14. Multiplayer and spectator remain unimplemented.
16. **Mute has no client wire operation** in v0.3.0 (stable has no mute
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
21. Reports have no client wire endpoint in v0.3.0 (filed via the
    service/CLI; osu-web exposes `ChatReportRequest` — a future
    endpoint can map onto the same service method).
15. Without a configured OAuth client registry the lazer gateway accepts
    any client identity (open development mode, warned at startup; not
    for production).
