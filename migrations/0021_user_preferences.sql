-- v0.11.0: persistent per-user notification and privacy preferences
-- (Nagoya extension; no upstream osu! equivalent). Defaults preserve
-- the pre-v0.11.0 behavior exactly, so upgrades are
-- behavior-preserving; users without a row are served the defaults.
CREATE TABLE user_preferences (
    user_id                 INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    notify_private_messages BOOLEAN NOT NULL DEFAULT TRUE,
    notify_mentions         BOOLEAN NOT NULL DEFAULT TRUE,
    notify_social           BOOLEAN NOT NULL DEFAULT TRUE,
    profile_visibility      TEXT NOT NULL DEFAULT 'public'
                            CHECK (profile_visibility IN ('public', 'friends', 'private')),
    presence_visibility     TEXT NOT NULL DEFAULT 'public'
                            CHECK (presence_visibility IN ('public', 'friends', 'hidden')),
    pm_permissions          TEXT NOT NULL DEFAULT 'friends'
                            CHECK (pm_permissions IN ('everyone', 'friends', 'none')),
    invite_permissions      TEXT NOT NULL DEFAULT 'everyone'
                            CHECK (invite_permissions IN ('everyone', 'friends', 'none')),
    updated_at              BIGINT NOT NULL
);
