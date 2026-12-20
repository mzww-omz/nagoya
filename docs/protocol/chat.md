# Chat and social protocol contracts (v0.3.0)

Evidence tiers: **primary** = ppy/osu @ `88a1332` (lazer client request
classes and response models) and ppy/osu-web @ `110e9d0` (routes,
controllers, transformers); **community** = bancho.py @ `f10c03a3`
(stable wire behavior). Behaviors are integration-tested with synthetic
clients (`crates/nagoya-lazer-gateway/tests/social_cross_client.rs`,
`crates/nagoya-storage/tests/social_service.rs`); v0.4.2/v0.4.3 added
actual Stable/Lazer cross-client and realtime verification recorded in
`docs/verification/actual-client-report.md`.

## Shared domain semantics (Nagoya policy, ADR-0008)

- **Friendship** is directed (`A` friends `B`). Direct messages require
  the *target* to have friended the sender when the friend-only DM
  policy is enabled (default; `NAGOYA_CHAT_PM_FRIENDS_ONLY`).
- **Block** is one-directional (community-verified bancho.py
  semantics): the blocker never receives the blocked user's messages
  (channels and PMs, live *and* history), and PMs from the blocked
  user to the blocker are rejected. The blocked user still receives
  the blocker's messages.
- **Mute** (Nagoya extension; no client wire operation in v0.3.0): the
  muter does not receive the muted user's *channel* messages (live and
  history). PMs are unaffected.
- **Restricted** users are treated as nonexistent by all social
  features (osu-web behavior).
- **Silence** (moderation) blocks all chat writes until expiry; reads
  remain allowed. PMs to a silenced target are rejected.
- Message history applies the same block/mute sender filter as live
  delivery (osu-web `Message::filter`), so pull-based clients cannot
  bypass the filters.

## osu!stable (Bancho HTTP) — community-verified

| Operation | Packets | Reference behavior implemented |
|---|---|---|
| Friends list at login | server 72 | Persistent friend IDs sent in the login sequence |
| Friend add/remove | client 73/74 | Persisted; **no response packet** (bancho.py `FriendAdd.handle`); target must exist (Nagoya difference: not required to be online) |
| Channel join | client 63 → server 64 + 65 | Membership recorded; join success + channel info with true member count (bancho.py `Player.join_channel`); other members receive updated info |
| Channel part | client 78 → server 66 + 65 | Membership removed; channel kick + updated info to the leaver (bancho.py `Player.leave_channel`) |
| Public message | client 1 → server 7 | Recipients = channel members minus sender, blockers-of-sender and muters-of-sender; recipient field = channel name; no sender echo (bancho.py `Channel.send`) |
| Private message | client 25 → server 7 | Target resolved by username; recipient field = the **recipient's own username** (bancho.py `Player.send` with no channel); no sender echo |
| PM errors | server 100 / 101 | `UserDmBlocked(target)` when the target blocked the sender or the friend-only policy rejects; `TargetIsSilenced(target)` when the target is silenced; payload is message-shaped `("", "", target, 0)` (bancho.py `user_dm_blocked` / `target_silenced`) |
| Offline target | server 24 | Notification "… is currently offline, but will receive your message on their next login" (bancho.py); the message persists in PM history |
| Silenced sender | — | Message dropped silently (bancho.py) |
| Over-long / rate-limited | server 24 | Notification (Nagoya rejects instead of bancho.py's 2000-char truncation — documented difference) |
| Read acknowledgement (HTTP `/web/osu-markasread.php`) | HTTP GET `u`/`h`/`channel` | v0.4.3 (`4ab8f45`): validates stable credentials and channel target, updates shared `channel_members.last_read_message_id` monotonically via `mark_conversation_read`; integration-tested; actual Stable-triggered call not observed (NOT TESTED) |

Channel names: public/private channels use the `#` convention; PM
conversations are addressed by the partner's username and are not
joinable channels.

## osu!lazer (REST API v2) — primary evidence

Lazer chat uses **REST polling, not SignalR** (verified against the
pinned client's request classes). Implemented endpoints:

| Endpoint | Client request class | Notes |
|---|---|---|
| `GET /api/v2/chat/channels` | `ListChannelsRequest` | Public channels; `ChannelTransformer` field subset |
| `GET /api/v2/chat/channels/{id}` | `GetChannelRequest` | + `current_user_attributes` (can_message, can_message_error) |
| `PUT /api/v2/chat/channels/{id}/users/{user}` | `JoinChannelRequest` | Path user must be the caller (osu-web `ChannelsController@join` → 403 otherwise) |
| `DELETE /api/v2/chat/channels/{id}/users/{user}` | `LeaveChannelRequest` | 204 on success |
| `GET /api/v2/chat/channels/{id}/messages?limit&since&until` | `GetMessagesRequest` | Limit clamped 1..=50 (osu-web); since/until pagination; block/mute sender filter |
| `POST /api/v2/chat/channels/{id}/messages` | `PostMessageRequest` | Params `message`, `is_action`, `uuid` (query, form or JSON body); client-UUID idempotency; 429 on rate limit |
| `POST /api/v2/chat/new` | `CreateNewPrivateMessageRequest` | Params `target_id`, `message`, `is_action`, `uuid`; response `{channel, message, new_channel_id}` (`CreateNewPrivateMessageResponse`); 422 unknown target (osu-web) |
| `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}` | `MarkChannelAsReadRequest` | v0.4.1 (`37df6bc`, migration 0010): 204 on success; persists `channel_members.last_read_message_id`; path user must be the caller (ownership enforced; unauthorized updates rejected). v0.4.3 (`4ab8f45`): shared read state exposed in channel JSON top-level `last_read_id`/`last_message_id` and `current_user_attributes.last_read_id`; sending a message marks the sender read (actual Lazer message 15 DB marker verified) |
| `GET /api/v2/chat/updates?since` | `GetUpdatesRequest` | `{presence, messages}` (`GetUpdatesResponse`); **returns immediately — no long-poll hold** (documented deviation); messages = history after `since` merged with the session's realtime outbox events, deduplicated by message ID |
| `GET /api/v2/friends` | `GetFriendsRequest` | `List<APIRelation>`: `{target_id, relation_type, mutual}` |
| `POST /api/v2/friends?target={id}` | `AddFriendRequest` | `target` is a **query parameter** (client evidence); response `{user_relation: APIRelation}` (`AddFriendResponse`); 404 unknown target, 422 self |
| `DELETE /api/v2/friends/{id}` | `DeleteFriendRequest` | 204 / 404 |
| `GET /api/v2/blocks`, `POST /api/v2/blocks?target={id}`, `DELETE /api/v2/blocks/{id}` | `GetBlocksRequest`, `BlockUserRequest`, `UnblockUserRequest` | Same shapes as friends with `relation_type: "block"` |

Deviations from osu-web (documented in docs/compatibility.md):
updates returns immediately; mark-as-read read state is per-channel
persistent but not yet synced across the client's sessions as an
unread-count push; response JSON is a honored field subset;
`relation_type` is emitted lowercase (the client's
`StringEnumConverter` reads case-insensitively); kick events reach
lazer clients via presence reconciliation rather than a dedicated
event; reports have no wire endpoint yet.

## Delivery semantics (shared router)

- Stable sessions consume **push** outboxes drained on each poll;
  lazer sessions consume the same `SocialEvent` stream merged with
  pull-based history in `chat/updates`.
- Per-session outboxes are bounded (256 events); the oldest event is
  dropped and counted when full (slow-consumer handling); gateways
  log non-zero drop counts.
- Offline recipients are reported by the service; their messages
  persist in history (where enabled) and are visible on reconnect.
- Duplicate delivery is prevented twice: client-UUID dedup at the
  service (unique index) and message-ID dedup in each outbox.
- Ordering: message IDs are monotonic; outboxes are FIFO; history is
  ID-ordered.
- No lock is held across network or database operations; the router
  mutex covers only in-memory queue manipulation.
