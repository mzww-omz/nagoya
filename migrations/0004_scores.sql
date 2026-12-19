-- Score persistence and player statistics (milestone: score lifecycle).
--
-- scores: one row per accepted submission. The (user_id, submission_key)
-- pair is UNIQUE — the idempotency guarantee (stable: client online
-- checksum; lazer: server score token). Client-reported and
-- server-validated values are separate columns; pp is only ever
-- server-computed (pp/algorithm_version/inputs_digest are NULL until
-- calculated). competitive/unranked_reason make the validation state
-- explicit.
--
-- player_statistics: counters and weighted totals per
-- (user, ruleset, category, partition) bucket, updated in the same
-- transaction as the score insert.

CREATE TABLE scores (
    id               BIGSERIAL PRIMARY KEY,
    user_id          INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    beatmap_id       BIGINT NOT NULL,
    submission_key   TEXT NOT NULL,
    ruleset          TEXT NOT NULL,
    mods_repr        TEXT NOT NULL,
    category         TEXT NOT NULL,
    client_kind      TEXT NOT NULL,
    client_version   TEXT NOT NULL,
    n300             INTEGER NOT NULL,
    n100             INTEGER NOT NULL,
    n50              INTEGER NOT NULL,
    n_geki           INTEGER NOT NULL,
    n_katu           INTEGER NOT NULL,
    n_miss           INTEGER NOT NULL,
    grade            TEXT NOT NULL,
    passed           BOOLEAN NOT NULL,
    perfect          BOOLEAN NOT NULL,
    total_score      BIGINT NOT NULL,
    max_combo        INTEGER NOT NULL,
    client_accuracy  DOUBLE PRECISION,
    accuracy_percent DOUBLE PRECISION NOT NULL,
    accuracy_source  TEXT NOT NULL,
    competitive      BOOLEAN NOT NULL,
    unranked_reason  TEXT,
    pp               DOUBLE PRECISION,
    algorithm_version TEXT,
    inputs_digest    TEXT,
    replay_format    TEXT,
    replay_key       TEXT,
    replay_md5       TEXT,
    submitted_at     BIGINT NOT NULL
);

CREATE UNIQUE INDEX scores_submission_key_idx ON scores (user_id, submission_key);
CREATE INDEX scores_leaderboard_idx ON scores (beatmap_id, ruleset, category, competitive);
CREATE INDEX scores_user_idx ON scores (user_id, ruleset, category);

CREATE TABLE player_statistics (
    user_id           INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    ruleset           TEXT NOT NULL,
    category          TEXT NOT NULL,
    partition         TEXT NOT NULL,
    play_count        BIGINT NOT NULL DEFAULT 0,
    pass_count        BIGINT NOT NULL DEFAULT 0,
    ranked_score      BIGINT NOT NULL DEFAULT 0,
    total_score       BIGINT NOT NULL DEFAULT 0,
    weighted_pp       DOUBLE PRECISION NOT NULL DEFAULT 0,
    weighted_accuracy DOUBLE PRECISION NOT NULL DEFAULT 0,
    global_rank       INTEGER,
    updated_at        BIGINT NOT NULL,
    PRIMARY KEY (user_id, ruleset, category, partition)
);

CREATE INDEX player_statistics_ranking_idx
    ON player_statistics (ruleset, category, partition, weighted_pp DESC);
