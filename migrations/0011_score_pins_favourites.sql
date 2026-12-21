-- Score pins and beatmapset favourites (v0.5.0, lazer in-app experience).
--
-- score_pins: per-user pins on scores (lazer
--   PUT/DELETE /api/v2/score-pins/{score}; osu-web score_pins table).
--   The (user_id, score_id) pair is the primary key — pinning is
--   idempotent. display_order orders a user's pinned listing; new pins
--   append after the current maximum. Ownership is enforced by the
--   repository (a user can only pin their own scores).
--
-- beatmapset_favourites: per-user marks on beatmapset IDs (lazer
--   POST /api/v2/beatmapsets/{id}/favourites; osu-web
--   beatmapset_favourites). The beatmap content itself lives with the
--   configured providers; only the (user, set) relationship is stored.

CREATE TABLE score_pins (
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    score_id     BIGINT NOT NULL REFERENCES scores (id) ON DELETE CASCADE,
    display_order INTEGER NOT NULL,
    created_at   BIGINT NOT NULL,
    PRIMARY KEY (user_id, score_id)
);

CREATE INDEX score_pins_user_idx ON score_pins (user_id, display_order);

CREATE TABLE beatmapset_favourites (
    user_id       INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    beatmapset_id BIGINT NOT NULL,
    created_at    BIGINT NOT NULL,
    PRIMARY KEY (user_id, beatmapset_id)
);

CREATE INDEX beatmapset_favourites_set_idx ON beatmapset_favourites (beatmapset_id);
