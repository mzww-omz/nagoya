-- Persistent channel read state (milestone: social reliability, v0.4.1).
--
-- channel_members.last_read_message_id records the newest message each
-- member has marked as read via PUT /api/v2/chat/channels/{id}/
-- mark-as-read/{message} (osu-web UserChannel.last_read_id;
-- ChannelsController@markAsRead). The marker is monotonic — adapters
-- apply max(stored, new) so it never moves backwards. NULL = nothing
-- marked read yet.

ALTER TABLE channel_members ADD COLUMN last_read_message_id BIGINT;
