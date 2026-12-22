-- Durable realtime room event log (v0.7.0 follow-up).
--
-- Mirrors the researched osu-web/osu-server-spectator contract
-- (`multiplayer_realtime_room_events`, osu-web @ 110e9d0
-- RealtimeRoomEvent / RoomsController@events; osu-server-spectator @
-- 69129dd MultiplayerEventDispatcher / MatchStartedEventDetail).
-- Event ids are monotonic (BIGSERIAL) and define the REST event order.
-- Rooms are ephemeral in Nagoya (ADR-0016), so room_id has no foreign
-- key; events remain durable audit rows after a room closes.

CREATE TABLE multiplayer_realtime_room_events (
    id                BIGSERIAL PRIMARY KEY,
    room_id           BIGINT NOT NULL,
    event_type        TEXT NOT NULL,
    playlist_item_id  BIGINT,
    user_id           INTEGER REFERENCES users (id) ON DELETE SET NULL,
    event_detail      TEXT,
    created_at        BIGINT NOT NULL,
    updated_at        BIGINT NOT NULL
);

CREATE INDEX multiplayer_realtime_room_events_room_idx
    ON multiplayer_realtime_room_events (room_id, id);
