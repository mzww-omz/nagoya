-- Multiplayer durable data (v0.6.0, ADR-0016).
--
-- Authoritative room state is EPHEMERAL (held by
-- nagoya-multiplayer::MultiplayerService in memory, like presence) and
-- is deliberately NOT persisted here. Only durable data is stored:
-- match results (with their per-player score entries, written
-- transactionally) and room chat history.
--
-- match_results.room_id references the ephemeral room identity; there
-- is intentionally no foreign key (rooms are not rows). room_id values
-- are monotonic per server process; results remain valid history after
-- the room itself is gone.
--
-- Mod configurations preserve the original client representation
-- (project policy): mods_kind is 'stable' (mods_bits is the legacy
-- bitmask) or 'lazer' (mods_acronyms is a comma-separated acronym
-- list; acronyms are alphanumeric and never contain commas).

CREATE TABLE match_results (
    id            BIGSERIAL PRIMARY KEY,
    room_id       BIGINT NOT NULL,
    room_name     TEXT NOT NULL,
    ruleset       TEXT NOT NULL,
    beatmap_id    BIGINT,
    team_mode     TEXT NOT NULL,
    win_condition TEXT NOT NULL,
    started_at    BIGINT NOT NULL,
    ended_at      BIGINT NOT NULL
);

CREATE INDEX match_results_room_idx ON match_results (room_id, id DESC);

CREATE TABLE match_result_entries (
    id            BIGSERIAL PRIMARY KEY,
    result_id     BIGINT NOT NULL REFERENCES match_results (id) ON DELETE CASCADE,
    user_id       INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    slot          INTEGER NOT NULL,
    team          TEXT NOT NULL,
    mods_kind     TEXT NOT NULL,
    mods_bits     BIGINT NOT NULL DEFAULT 0,
    mods_acronyms TEXT NOT NULL DEFAULT '',
    total_score   BIGINT,
    accuracy      DOUBLE PRECISION,
    max_combo     INTEGER,
    combo         INTEGER,
    misses        INTEGER,
    readiness     TEXT NOT NULL,
    placement     INTEGER NOT NULL
);

CREATE INDEX match_result_entries_result_idx ON match_result_entries (result_id, placement);
CREATE INDEX match_result_entries_user_idx ON match_result_entries (user_id, result_id DESC);

CREATE TABLE room_chat_messages (
    id        BIGSERIAL PRIMARY KEY,
    room_id   BIGINT NOT NULL,
    sender_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    content   TEXT NOT NULL,
    sent_at   BIGINT NOT NULL
);

CREATE INDEX room_chat_messages_room_idx ON room_chat_messages (room_id, id);
