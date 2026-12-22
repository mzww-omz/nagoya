-- Notification creation idempotency (v0.7.0).
--
-- Callers that retry notification creation (e.g. after a timeout)
-- supply an idempotency key; the partial unique index makes
-- (recipient, key) unique so a retry returns the originally stored
-- row instead of duplicating it. Rows with a NULL key (callers that
-- do not opt in) are excluded from the index, preserving the v0.6.0
-- behavior. Migration 0013 is intentionally left untouched.

ALTER TABLE notifications ADD COLUMN idempotency_key TEXT;

CREATE UNIQUE INDEX notifications_user_idempotency_key_idx
    ON notifications (user_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
