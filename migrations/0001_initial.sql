-- Nagoya initial schema (ADR-0003).
--
-- User IDs start at 3: 1 is reserved for the server bot and 2 is reserved,
-- mirroring the community convention (bancho.py FIRST_USER_ID = 3).
-- Usernames are unique case-insensitively (username_lower).

CREATE TABLE users (
    id              INTEGER PRIMARY KEY,
    username        TEXT NOT NULL,
    username_lower  TEXT NOT NULL UNIQUE,
    credential_kind TEXT NOT NULL,
    credential_hash TEXT NOT NULL,
    privileges      INTEGER NOT NULL DEFAULT 1,
    restricted      BOOLEAN NOT NULL DEFAULT FALSE,
    created_at      BIGINT NOT NULL
);

CREATE SEQUENCE user_id_seq START 3;
ALTER TABLE users ALTER COLUMN id SET DEFAULT nextval('user_id_seq');
ALTER SEQUENCE user_id_seq OWNED BY users.id;

CREATE TABLE sessions (
    id             BIGSERIAL PRIMARY KEY,
    user_id        INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    client_kind    TEXT NOT NULL,
    client_version TEXT NOT NULL,
    token_digest   BYTEA NOT NULL UNIQUE,
    state          TEXT NOT NULL,
    created_at     BIGINT NOT NULL,
    last_seen_at   BIGINT NOT NULL,
    expires_at     BIGINT NOT NULL
);

CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);
