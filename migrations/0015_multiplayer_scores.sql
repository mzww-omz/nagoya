-- Multiplayer room playlist score tokens, links, high scores and
-- attempt counters (v0.7.0 follow-up).
--
-- Pending room score tokens link the shared score_tokens row (created
-- through the existing ScoreTokenRepository, ADR-0010) to a room
-- playlist item. Completion fills the score fields and atomically
-- updates the per-user playlist high score with osu-web's rules:
-- strictly higher total_score replaces, failed scores are ignored for
-- playlist rooms, and realtime rooms accept failed high scores.
--
-- Attempts live on multiplayer_scores_high (per room/item/user) and
-- are summed for the room-wide attempt limit; room/session and
-- playlist-item identities are ephemeral, so there are no foreign keys
-- to room tables.

CREATE TABLE multiplayer_playlist_item_scores (
    token_id          BIGINT PRIMARY KEY REFERENCES score_tokens (id) ON DELETE CASCADE,
    score_id          BIGINT UNIQUE REFERENCES scores (id) ON DELETE CASCADE,
    room_id           BIGINT NOT NULL,
    playlist_item_id  BIGINT NOT NULL,
    user_id           INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    beatmap_id        BIGINT NOT NULL,
    ruleset           TEXT NOT NULL,
    room_kind         TEXT NOT NULL,
    created_at        BIGINT NOT NULL,
    passed            BOOLEAN,
    accuracy          DOUBLE PRECISION,
    total_score       BIGINT,
    submitted_at      BIGINT
);

CREATE INDEX multiplayer_playlist_item_scores_room_idx
    ON multiplayer_playlist_item_scores (room_id, playlist_item_id);

CREATE TABLE multiplayer_scores_high (
    room_id           BIGINT NOT NULL,
    playlist_item_id  BIGINT NOT NULL,
    user_id           INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    score_id          BIGINT REFERENCES scores (id) ON DELETE CASCADE,
    accuracy          DOUBLE PRECISION NOT NULL DEFAULT 0,
    total_score       BIGINT NOT NULL DEFAULT 0,
    attempts          INTEGER NOT NULL DEFAULT 0,
    updated_at        BIGINT NOT NULL,
    PRIMARY KEY (room_id, playlist_item_id, user_id)
);

CREATE INDEX multiplayer_scores_high_item_idx
    ON multiplayer_scores_high (room_id, playlist_item_id, total_score DESC, score_id ASC);
