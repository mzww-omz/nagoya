-- Beatmap metadata cache (milestone: nagoya-beatmaps).
--
-- Mirrors official beatmap metadata with revision markers so stale
-- entries can be detected and re-synchronized against the official API
-- (nagoya-beatmaps::sync_stale_entries). Status is stored as the
-- official ranking code (Beatmapset::STATES, osu-web); ruleset as the
-- lazer short name.

CREATE TABLE beatmap_cache (
    beatmap_id         BIGINT PRIMARY KEY,
    beatmapset_id      BIGINT NOT NULL,
    md5                TEXT NOT NULL,
    status             INTEGER NOT NULL,
    ruleset            TEXT NOT NULL,
    mapper             TEXT NOT NULL,
    title              TEXT NOT NULL,
    artist             TEXT NOT NULL,
    version            TEXT NOT NULL,
    difficulty_rating  DOUBLE PRECISION NOT NULL,
    last_updated       BIGINT,
    ranked_date        BIGINT,
    cached_at          BIGINT NOT NULL
);

CREATE UNIQUE INDEX beatmap_cache_md5_idx ON beatmap_cache (md5);
