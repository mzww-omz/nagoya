-- OAuth refresh token support for the lazer gateway (milestone 4).
-- Stable Bancho sessions leave refresh_token_digest NULL.
-- Only digests are stored, never bearer tokens (ADR-0005).

ALTER TABLE sessions ADD COLUMN refresh_token_digest BYTEA;

CREATE UNIQUE INDEX sessions_refresh_digest_idx
    ON sessions (refresh_token_digest)
    WHERE refresh_token_digest IS NOT NULL;
