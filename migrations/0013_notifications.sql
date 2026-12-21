-- Persistent per-user notifications (v0.6.0, P2 social improvements).
--
-- Contract evidence (primary): osu-web @ 110e9d0
--   app/Transformers/NotificationTransformer.php (id, name, created_at,
--   object_type, object_id, source_user_id, is_read, details) and
--   app/Http/Controllers/NotificationsController.php (index,
--   mark-read).
--
-- Documented deviation: osu-web stores a shared `notifications` row
-- plus per-user `user_notifications` read-state rows. Nagoya generates
-- notifications per recipient (room invites, report resolutions,
-- moderation actions), so one row per recipient carries `is_read`
-- directly. The API response shape is unchanged.

CREATE TABLE notifications (
    id              BIGSERIAL PRIMARY KEY,
    user_id         INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    object_type     TEXT,
    object_id       BIGINT,
    source_user_id  INTEGER REFERENCES users (id) ON DELETE CASCADE,
    details         TEXT NOT NULL DEFAULT '{}',
    is_read         BOOLEAN NOT NULL DEFAULT FALSE,
    created_at      BIGINT NOT NULL
);

CREATE INDEX notifications_user_idx ON notifications (user_id, id DESC);
CREATE INDEX notifications_user_unread_idx ON notifications (user_id) WHERE NOT is_read;
