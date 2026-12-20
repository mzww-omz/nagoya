-- Pending score submission tokens (milestone: persistent score
-- lifecycle, v0.4.1).
--
-- Replaces the v0.4.0 in-memory-only token store. Tokens are bound to
-- account, beatmap and ruleset; carry an explicit lifecycle state
-- (pending / consumed / expired); expire at a fixed time; and transition
-- atomically (the consumption compare-and-swap is a single UPDATE ...
-- WHERE state = 'pending'). With this table, pending tokens survive
-- process restarts, so a client retry after a restart can still submit
-- (the scores (user_id, submission_key) unique index remains the final
-- idempotency guard; submission_key is the token id).
--
-- ids stay within the client's signed 64-bit range (ppy/osu
-- APIScoreToken.ID is a signed long).

CREATE TABLE score_tokens (
    id          BIGINT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    beatmap_id  BIGINT NOT NULL,
    ruleset     TEXT NOT NULL,
    state       TEXT NOT NULL,
    created_at  BIGINT NOT NULL,
    expires_at  BIGINT NOT NULL,
    score_id    BIGINT REFERENCES scores (id) ON DELETE SET NULL
);

CREATE INDEX score_tokens_expiry_idx ON score_tokens (state, expires_at);
CREATE INDEX score_tokens_user_idx ON score_tokens (user_id);
