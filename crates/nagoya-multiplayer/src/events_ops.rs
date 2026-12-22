//! Room event logging and the `GET /rooms/{id}/events` service query
//! (v0.7.0 follow-up).

use std::collections::{BTreeMap, BTreeSet};

use nagoya_domain::{MultiplayerRoom, RoomId, RoomKind, SlotState, Team, TeamMode, UserId};

use crate::events::{MatchStartedDetail, NewRoomEvent, RoomEventQuery, RoomEvents};
use crate::service::{MultiplayerError, MultiplayerService};

impl MultiplayerService {
    /// Append a room event. Event persistence is best-effort like the
    /// upstream `MultiplayerEventDispatcher.logToDatabase` wrapper (a
    /// failure is logged and never fails the primary room operation).
    pub(crate) async fn log_room_event(&self, event: NewRoomEvent) {
        let room_id = event.room_id.0;
        let event_type = event.event_type.as_str();
        if let Err(err) = self.repo.add_room_event(&event).await {
            tracing::warn!(?err, room_id, event_type, "room event persistence failed");
        }
    }

    /// Build the `MatchStartedEventDetail` (room type, optional slots,
    /// optional teams) for a realtime match start.
    pub(crate) fn match_started_detail(room: &MultiplayerRoom) -> MatchStartedDetail {
        let mut slots = BTreeMap::new();
        let mut teams = BTreeMap::new();
        if room.settings.team_mode == TeamMode::TeamVsTeam {
            for (_, player) in room.players() {
                match player.team {
                    Team::Red => {
                        teams.insert(player.user_id, "red".to_owned());
                    }
                    Team::Blue => {
                        teams.insert(player.user_id, "blue".to_owned());
                    }
                    Team::Neutral => {}
                }
            }
        }
        for (index, slot) in room.slots.iter().enumerate() {
            if let SlotState::Occupied(player) = slot {
                slots.insert(player.user_id, index as u8);
            }
        }
        let room_type = match (room.settings.kind, room.settings.team_mode) {
            (RoomKind::Playlist, _) => "playlists",
            (RoomKind::Realtime, TeamMode::HeadToHead) => "head_to_head",
            (RoomKind::Realtime, TeamMode::TeamVsTeam) => "team_versus",
        };
        MatchStartedDetail {
            room_type: room_type.to_owned(),
            slots: Some(slots),
            teams: if teams.is_empty() { None } else { Some(teams) },
        }
    }

    /// Query the realtime room event log (`GET /rooms/{room}/events`).
    ///
    /// Visibility matches room details: private rooms are hidden from
    /// non-participants/anonymous viewers; playlist rooms are rejected
    /// with [`MultiplayerError::EventsUnsupported`] (the HTTP layer maps
    /// it to 422 with the verified upstream message).
    pub async fn room_events(
        &self,
        viewer: Option<UserId>,
        room_id: RoomId,
        query: RoomEventQuery,
    ) -> Result<RoomEvents, MultiplayerError> {
        let room = match viewer {
            Some(viewer) => self.get_room(viewer, room_id).await?,
            None => self.get_room_anonymous(room_id).await?,
        };
        if room.kind != RoomKind::Realtime {
            return Err(MultiplayerError::EventsUnsupported);
        }
        let query = RoomEventQuery {
            limit: query.limit.clamp(1, 101),
            after: query.after,
            before: query.before,
        };
        let events = self.repo.room_events(room_id, &query).await?;
        let (first_event_id, last_event_id) = self.repo.room_event_bounds(room_id).await?;
        let item_ids: BTreeSet<u64> = events
            .iter()
            .filter_map(|event| event.playlist_item_id)
            .collect();
        let mut playlist_details = BTreeMap::new();
        for item_id in item_ids {
            let detail = self
                .repo
                .room_playlist_game_started_event(room_id, item_id)
                .await?;
            playlist_details.insert(item_id, detail);
        }
        Ok(RoomEvents {
            room,
            events,
            first_event_id,
            last_event_id,
            playlist_details,
        })
    }
}
