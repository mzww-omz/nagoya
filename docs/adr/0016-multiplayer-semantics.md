# ADR-0016: Multiplayer semantics, state machines and evidence model

- Status: accepted (v0.6.0)
- Date: 2026-12-21

## Context

v0.6.0 introduces the multiplayer foundation: a shared,
protocol-independent room/match service consumed by the stable Bancho
gateway and the lazer REST API, plus persistent notifications. The
stable wire behavior is only community-verifiable (bancho.py @
`f10c03a3`); the lazer contracts are primary evidence (ppy/osu @
`88a1332`, ppy/osu-web @ `110e9d0`, ppy/osu-server-spectator @
`69129dd`). Several semantics have no direct reference and require
explicit project policy. Cross-client multiplayer (stable and lazer
players in the same room) is a separate capability that requires
actual evidence and verification; it is explicitly out of scope here.

## Decisions

1. **One multiplayer service, two gateways.** All room/match business
   rules live in `nagoya-multiplayer::MultiplayerService`; gateways
   only translate protocol traffic. No gateway duplicates permission
   logic (project requirements §8, §11). The crate depends only on
   `nagoya-domain` + `nagoya-core` ports — no Bancho packet types, no
   Lazer API models (ADR-0001).

2. **Authoritative room state is ephemeral; results and chat are
   durable.** Rooms live in service memory (like presence,
   `docs/architecture.md`): they are created on demand, closed on
   delete/empty/max-age cleanup, and never persisted. Durable data —
   match results (written transactionally with their score entries)
   and room chat history — goes through the `MultiplayerRepository`
   port (memory + PostgreSQL adapters, migration 0012). If result
   persistence fails, the result is retained as pending and retried by
   the periodic cleanup; the room stays in `Results` (honest failure,
   never a fabricated success).

3. **Deterministic state machines with injected time.** Every
   transition is an explicit service operation taking a `Timestamp`;
   the model contains no wall-clock reads (rate limiting excepted,
   same as the social layer). The machines (documented with diagrams
   in `docs/protocol/multiplayer.md`):
   - Room: `Open → Closed` (delete, empty-on-leave, cleanup).
   - Match: `Idle → Countdown → Playing → Results → Idle`, with
     `Countdown/Playing → Idle` via abort.
   - Slot: `Open ↔ Locked`, `Open → Occupied → Open`; readiness
     `NotReady ↔ Ready → Playing → {Finished, Failed, Skipped,
     NoMap}` (terminal).

4. **Host ownership and deterministic migration.** The host is always
   an occupied slot. On leave/kick/disconnect of the host, ownership
   migrates immediately to the **lowest-index remaining occupied
   slot** (community-verified bancho.py `Player.leave_match`). When no
   other player remains, ownership is unchanged until cleanup removes
   disconnected players past the reconnect grace period.

5. **Disconnect/reconnect grace.** A disconnected player keeps their
   slot for `reconnect_grace_seconds` (default 60 s); cleanup then
   removes them (mid-play removals forfeit: their entry is recorded as
   `Failed` with their last live score, retained on the room until
   finalization so results stay complete). Reconnect within the grace
   period restores the slot.

6. **Match start policy.** Starting requires a selected beatmap and —
   per `require_all_ready` (default true) — every occupied slot ready
   with the beatmap. Documented difference: the community-verified
   bancho.py reference does not enforce all-ready; Nagoya's stricter
   default is a project policy choice, configurable per deployment.
   The stable gateway begins play immediately on MATCH_START (the
   stable wire has no countdown); the countdown applies to
   maintenance-driven flows (`tick_countdowns`).

7. **Private rooms and passwords.** A password-protected room is
   private: hidden from discovery for non-participants, join requires
   the password (moderators bypass, matching the community-verified
   staff bypass). Lobby listings show full slot data for public rooms
   (bancho.py behavior; participant identities are public like
   presence) with the password hidden (`0x0B 0x00` marker); private
   rooms are listed only to participants. One room per user.

8. **Authorization on every operation.** Host-only: settings,
   beatmap, password, start, abort, kick, transfer, slot lock,
   return-to-lobby. Participant-only: chat, ready/mods/team/slot
   changes, score submission, invites. Moderator override for delete/
   kick/join-password. Restricted users are treated as nonexistent.
   Rate limits (token buckets) on create/join/chat/invite; bounded
   rooms (`max_rooms`), slots (16), chat length/retention, and
   per-session event outboxes (256, drop-oldest + counting).

9. **Score collection and results.** Live scores are accepted only
   from the owning slot during `Playing`, validated (finite accuracy
   0–1, bounded totals, combo ≤ max_combo), and exact duplicates are
   idempotent. When all occupied slots are terminal the match
   finalizes: placements by the room's win condition (score /
   accuracy / combo / scorev2), ties broken by lower slot index,
   players without scores last; the result is persisted
   transactionally with its entries. Mid-play departures forfeit
   (recorded as `Failed` with their last live score).

10. **Stable wire mapping deviations (documented, not fabricated).**
    `map_name`/`map_md5` empty and `seed` 0 (rooms store the beatmap
    ID only); match IDs truncated to the wire u16; failed/skipped
    slots keep the `playing` status byte (bancho.py behavior); live
    score frames raw-forwarded per sender via a bounded gateway cache
    (bancho.py behavior) with domain accuracy computed from judgement
    counts (classic stable formula; geki/katu ignored — bancho.py
    performs no validation at all); invite text follows bancho.py's
    `Come join my game: [osump://<id>/<password> <name>].` format.
    Tournament packets (93/108/109) and spectator packets remain
    unsupported.

11. **Lazer surface honesty.** Implemented: `GET /api/v2/rooms`
    (discovery with `mode`/`status` filters, fail-closed on unknown
    values) and `GET /api/v2/rooms/{id}` (details; private rooms
    hidden), JSON shaped per the pinned client's `Room` model and
    osu-web's `RoomTransformer`/multiplayer_rooms enums. Documented
    deviations: empty `playlist` (the lazer playlist model is not
    implemented), `channel_id` null (room chat is room-scoped, not
    bridged to a social channel), open-ended rooms (`ends_at` null),
    `type` mapped from the Nagoya team mode, `queue_mode` always
    `host_only`. The SignalR `/multiplayer` hub (MessagePack
    positional serialization per osu-server-spectator) is **not
    implemented** and answers an honest 404; realtime room state sync
    is future work gated on the research branches.

12. **Notifications are per-recipient rows.** osu-web stores a shared
    `notifications` row plus per-user `user_notifications` read state;
    Nagoya generates notifications per recipient (room invites,
    report resolutions) and stores one row per recipient with
    `is_read` on the same row (migration 0013). The API response shape
    is unchanged (`APINotification` fields; `object_id` serialized as
    a string per the client model). Acknowledgment is
    recipient-scoped and idempotent; `POST /api/v2/notifications/
    mark-read` accepts IDs or acknowledges all (204).

13. **Evidence levels.** Stable multiplayer: community-verified
    (bancho.py @ `f10c03a3`), integration-tested with synthetic
    clients over real HTTP. Lazer rooms/notifications: primary
    evidence (ppy/osu @ `88a1332`, osu-web @ `110e9d0`),
    integration-tested. Actual-client verification: NOT TESTED in
    this environment (recorded honestly in
    `docs/verification/actual-client-report.md`). Cross-client
    multiplayer: not implemented, not claimed.

## Consequences

- Stable and lazer clients share one room model but **not** one
  wire behavior; cross-client rooms require the lazer realtime hub
  (future work) plus actual-client verification.
- Rooms do not survive a server restart (ephemeral by design);
  match results and chat history do (durable).
- The stable gateway's immediate-start behavior means the countdown
  is only observable through maintenance-driven flows until the lazer
  hub exists.
- Teams beyond head-to-head/team-vs (tag coop, tag team vs) are not
  modeled; the wire bytes are parsed but mapped to the two supported
  modes.
