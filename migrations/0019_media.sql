-- v0.10.0: typed media assets for user avatars, profile covers,
-- beatmap cover artwork and news artwork. Blob bytes live in the
-- configured media store (filesystem by default); this table records
-- validated metadata, ownership and stable identifiers. User-supplied
-- filenames are never stored or used as paths.
CREATE TABLE media_assets (
    id         BIGSERIAL PRIMARY KEY,
    owner_id   INTEGER REFERENCES users (id) ON DELETE SET NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('avatar', 'profile_cover', 'beatmap_cover', 'news_artwork')),
    format     TEXT NOT NULL CHECK (format IN ('jpeg', 'png')),
    width      INTEGER NOT NULL CHECK (width > 0),
    height     INTEGER NOT NULL CHECK (height > 0),
    byte_size  BIGINT NOT NULL CHECK (byte_size >= 0),
    sha256     TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);

CREATE INDEX media_assets_owner_idx ON media_assets (owner_id);
CREATE INDEX media_assets_created_idx ON media_assets (created_at, id);

-- Persistent profile media references (NULL = default fallback).
ALTER TABLE users
    ADD COLUMN avatar_media_id BIGINT REFERENCES media_assets (id) ON DELETE SET NULL,
    ADD COLUMN profile_cover_media_id BIGINT REFERENCES media_assets (id) ON DELETE SET NULL;

-- Beatmapset cover artwork attachments (one cover per set).
CREATE TABLE beatmapset_covers (
    beatmapset_id BIGINT PRIMARY KEY,
    media_id      BIGINT NOT NULL REFERENCES media_assets (id) ON DELETE CASCADE,
    updated_at    BIGINT NOT NULL
);

CREATE INDEX beatmapset_covers_media_idx ON beatmapset_covers (media_id);

-- News artwork attachment (NULL = typographic fallback).
ALTER TABLE news_posts
    ADD COLUMN art_media_id BIGINT REFERENCES media_assets (id) ON DELETE SET NULL;

CREATE INDEX news_posts_art_media_idx ON news_posts (art_media_id)
    WHERE art_media_id IS NOT NULL;
