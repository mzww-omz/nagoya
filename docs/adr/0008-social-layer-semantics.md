# ADR-0008: Social layer semantics and delivery model

- Status: accepted (v0.3.0)
- Date: 2026-12-19

## Context

v0.3.0 introduces a shared social layer (friends, blocks, mutes,
channels, direct messages, reports, moderation) consumed by both the
stable and lazer gateways. The stable wire behavior is only
community-verifiable (bancho.py); the lazer contracts are primary
 evidence (ppy/osu + osu-web). Several semantics have no direct
reference and require explicit project policy.

## Decisions

1. **One social service, two gateways.** All social business rules
   live in `nagoya-social::SocialService`; gateways only translate
   protocol traffic. No gateway duplicates permission logic
   (project requirements §8, §11).
2. **Directed relationships.** Friendships, blocks and mutes are
   directed rows. Block semantics follow the community-verified
   bancho.py delivery filter (one-directional: the blocker does not
   receive the blocked user's messages; PMs from blocked to blocker
   are rejected). Mute is a Nagoya extension: a channel-message
   filter for the muter only; PMs unaffected. Both filters apply to
   live delivery **and** history reads (osu-web `Message::filter`),
   so pull-based clients cannot bypass them.
3. **Friend-only DMs by default** (`pm_friends_only = true`):
   privacy-preserving default for an invite-only community; the
   target must have friended the sender. Configurable via
   `NAGOYA_CHAT_PM_FRIENDS_ONLY`.
4. **Restricted users are treated as nonexistent** by all social
   features (osu-web behavior), including friend/block/report
   targets and PM resolution.
5. **Delivery model**: stable consumes bounded per-session push
   outboxes (256 events, drop-oldest with drop counting) drained on
   poll; lazer consumes the same `SocialEvent` stream merged with
   pull-based history in `chat/updates` (deduplicated by message ID).
   Lazer chat is REST polling, not SignalR (verified against the
   pinned client's request classes). `chat/updates` returns
   immediately — no long-poll hold (documented deviation).
6. **Idempotency**: client-generated UUIDs (lazer `uuid` parameter)
   are deduplicated per (channel, sender) via a partial unique index;
   outboxes additionally never queue the same message ID twice.
7. **Moderation is server-enforced and auditable**: the moderator
   privilege is checked inside the service for every moderation
   operation; all actions append to an audit log with actor, target,
   kind, reason and expiry. The admin CLI acts through a moderator
   account (same checks); `create-user --moderator` is the documented
   bootstrap path. No web dashboard.
8. **Retention is bounded and configurable**: per-channel history
   retention (default 1000 messages, `NAGOYA_CHAT_HISTORY_LIMIT`);
   channels can disable history. Message and report rate limits are
   token buckets in the service (ephemeral, per-instance).
9. **No unnecessary personal data**: the social schema stores no IP
   addresses, device identifiers or message content beyond what
   chat requires; reports store a reason string and optional message
   reference only.

## Consequences

- Mute has no client wire operation in v0.3.0 (no stable packet, no
  osu-web endpoint); it is enforced server-side and tested, and users
  can block instead. A future endpoint can expose it.
- Presence is not block-filtered (message delivery is); presence
  hiding is future work.
- Lazer clients poll `chat/updates` more frequently than against
  osu-web because there is no long-poll hold.
