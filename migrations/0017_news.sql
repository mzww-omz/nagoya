-- News posts (v0.8.0): operator-published announcements served by
-- `GET /api/v2/news` (lazer client contract, ppy/osu-web @ 110e9d0
-- NewsController) and the first-party web platform.
--
-- Bodies are stored as markdown; the API emits the stored markdown
-- honestly (Nagoya has no HTML rendering pipeline). `published_at` /
-- `updated_at` are unix seconds (the workspace Timestamp convention).
CREATE TABLE news_posts (
    id           BIGSERIAL PRIMARY KEY,
    slug         TEXT NOT NULL UNIQUE,
    title        TEXT NOT NULL,
    body         TEXT NOT NULL,
    author_id    INTEGER NOT NULL REFERENCES users (id),
    published_at BIGINT NOT NULL,
    updated_at   BIGINT NOT NULL,
    visible      BOOLEAN NOT NULL DEFAULT TRUE
);

-- Newest-first listing with the (published_at, id) cursor.
CREATE INDEX news_posts_published_idx
    ON news_posts (visible, published_at DESC, id DESC);
