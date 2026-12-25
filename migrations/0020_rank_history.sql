-- v0.10.0: persistent historical ranking snapshots.
-- Only currently ranked, non-restricted players are recorded; collection
-- starts when this milestone is deployed (no backfilled/fabricated history).
-- Bounded retention is enforced by the snapshot service (prune before the
-- configured cutoff); the composite primary key keeps snapshots idempotent.
CREATE TABLE rank_history (
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    ruleset      TEXT NOT NULL,
    category     TEXT NOT NULL,
    partition    TEXT NOT NULL,
    recorded_at  BIGINT NOT NULL,
    global_rank  INTEGER NOT NULL CHECK (global_rank > 0),
    pp           DOUBLE PRECISION NOT NULL,
    ranked_score BIGINT NOT NULL,
    accuracy     DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (user_id, ruleset, category, partition, recorded_at)
);

CREATE INDEX rank_history_user_idx
    ON rank_history (user_id, ruleset, category, partition, recorded_at DESC);

CREATE INDEX rank_history_recorded_idx ON rank_history (recorded_at);
