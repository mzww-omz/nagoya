-- Social foundation schema (v0.3.0 milestone).
--
-- friendships/blocks/mutes: directed user relationships. Blocks and
-- mutes are one-directional delivery filters (see docs/compatibility.md
-- for the exact semantics); friendships gate direct messages when the
-- friend-only DM policy is enabled.
--
-- channels: persistent chat channels. Public/private channels use the
-- osu! '#'-prefixed name convention; PM channels use the deterministic
-- internal name 'pm:<low_user_id>:<high_user_id>' (UNIQUE). kind is
-- 'public' | 'private' | 'pm'. history_enabled gates message-history
-- reads; retention is enforced by the service (prune_channel_messages).
--
-- channel_members: membership with a per-member can_write flag
-- (moderators can revoke write access without removing membership).
--
-- messages: persisted chat messages. (channel_id, sender_id,
-- client_uuid) is UNIQUE where client_uuid is set — the idempotency
-- guarantee for client-generated UUIDs (lazer `uuid` parameter).
-- Message IDs are monotonic per channel (BIGSERIAL) and provide the
-- deterministic ordering key for history and live delivery.
--
-- reports: user reports with an explicit status lifecycle
-- (open/resolved/dismissed) and resolution audit fields.
--
-- moderation_actions: append-only audit log of moderation actions.
--
-- silences: current moderation silence per user (one row per user;
-- replaced on re-silence, removed on unsilence). Expired rows are
-- ignored by reads and cleaned up opportunistically.

CREATE TABLE friendships (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    friend_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (user_id, friend_id)
);

CREATE INDEX friendships_friend_id_idx ON friendships (friend_id);

CREATE TABLE blocks (
    blocker_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    blocked_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (blocker_id, blocked_id)
);

CREATE INDEX blocks_blocked_id_idx ON blocks (blocked_id);

CREATE TABLE mutes (
    muter_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    muted_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (muter_id, muted_id)
);

CREATE INDEX mutes_muted_id_idx ON mutes (muted_id);

CREATE TABLE channels (
    id              BIGSERIAL PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    topic           TEXT NOT NULL DEFAULT '',
    kind            TEXT NOT NULL,
    moderated       BOOLEAN NOT NULL DEFAULT FALSE,
    history_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      BIGINT NOT NULL
);

CREATE INDEX channels_kind_idx ON channels (kind);

CREATE TABLE channel_members (
    channel_id BIGINT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    joined_at  BIGINT NOT NULL,
    can_write  BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (channel_id, user_id)
);

CREATE INDEX channel_members_user_id_idx ON channel_members (user_id);

CREATE TABLE messages (
    id          BIGSERIAL PRIMARY KEY,
    channel_id  BIGINT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    sender_id   INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    content     TEXT NOT NULL,
    is_action   BOOLEAN NOT NULL DEFAULT FALSE,
    client_uuid TEXT,
    sent_at     BIGINT NOT NULL
);

CREATE INDEX messages_channel_id_id_idx ON messages (channel_id, id);

CREATE UNIQUE INDEX messages_client_uuid_idx
    ON messages (channel_id, sender_id, client_uuid)
    WHERE client_uuid IS NOT NULL;

CREATE TABLE reports (
    id          BIGSERIAL PRIMARY KEY,
    reporter_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    target_id   INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    reason      TEXT NOT NULL,
    message_id  BIGINT REFERENCES messages (id) ON DELETE SET NULL,
    status      TEXT NOT NULL DEFAULT 'open',
    created_at  BIGINT NOT NULL,
    resolved_at BIGINT,
    resolved_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    resolution  TEXT
);

CREATE INDEX reports_status_idx ON reports (status, id);
CREATE INDEX reports_target_id_idx ON reports (target_id);

CREATE TABLE moderation_actions (
    id           BIGSERIAL PRIMARY KEY,
    moderator_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    target_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    reason       TEXT NOT NULL,
    channel_id   BIGINT REFERENCES channels (id) ON DELETE SET NULL,
    created_at   BIGINT NOT NULL,
    expires_at   BIGINT
);

CREATE INDEX moderation_actions_target_idx ON moderation_actions (target_id, id);
CREATE INDEX moderation_actions_created_idx ON moderation_actions (created_at);

CREATE TABLE silences (
    user_id      INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    expires_at   BIGINT NOT NULL,
    reason       TEXT NOT NULL,
    moderated_by INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   BIGINT NOT NULL
);

CREATE INDEX silences_expires_at_idx ON silences (expires_at);
