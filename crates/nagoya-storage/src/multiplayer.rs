//! In-memory adapter for the multiplayer port (v0.6.0).
//!
//! Deterministic and dependency-free, mirroring the other in-memory
//! adapters. Only durable data is stored here (match results and room
//! chat history); authoritative room state is ephemeral and lives in
//! `nagoya-multiplayer::MultiplayerService`.

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{MatchResult, RoomChatMessage, RoomId, ScoreId, Timestamp, UserId};
use nagoya_multiplayer::{
    MultiplayerRepository, NewMatchResult, NewRoomChatMessage, NewRoomEvent, NewRoomScoreAttempt,
    PlaylistHighScore, RoomEvent, RoomEventQuery, RoomEventType, RoomScoreLink,
};

use crate::memory::MemoryStorage;

fn lock(storage: &MemoryStorage) -> std::sync::MutexGuard<'_, crate::memory::Inner> {
    storage.inner.lock().unwrap_or_else(|e| e.into_inner())
}

#[async_trait]
impl MultiplayerRepository for MemoryStorage {
    async fn record_match_result(&self, new: &NewMatchResult) -> Result<MatchResult, StorageError> {
        let mut inner = lock(self);
        let id = inner.multiplayer.next_match_result_id;
        inner.multiplayer.next_match_result_id = inner
            .multiplayer
            .next_match_result_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("match result ID space exhausted".to_owned()))?;
        let result = MatchResult {
            id,
            room_id: new.room_id,
            room_name: new.room_name.clone(),
            ruleset: new.ruleset,
            beatmap_id: new.beatmap_id,
            team_mode: new.team_mode,
            win_condition: new.win_condition,
            started_at: new.started_at,
            ended_at: new.ended_at,
            entries: new.entries.clone(),
        };
        inner
            .multiplayer
            .match_results_by_id
            .insert(id, result.clone());
        Ok(result)
    }

    async fn find_match_result(&self, id: u64) -> Result<Option<MatchResult>, StorageError> {
        let inner = lock(self);
        Ok(inner.multiplayer.match_results_by_id.get(&id).cloned())
    }

    async fn list_room_match_results(
        &self,
        room_id: RoomId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError> {
        let inner = lock(self);
        let mut results: Vec<MatchResult> = inner
            .multiplayer
            .match_results_by_id
            .values()
            .filter(|result| result.room_id == room_id)
            .cloned()
            .collect();
        results.sort_by_key(|result| std::cmp::Reverse(result.id));
        results.truncate(limit as usize);
        Ok(results)
    }

    async fn list_user_match_results(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError> {
        let inner = lock(self);
        let mut results: Vec<MatchResult> = inner
            .multiplayer
            .match_results_by_id
            .values()
            .filter(|result| result.entries.iter().any(|e| e.user_id == user_id))
            .cloned()
            .collect();
        results.sort_by_key(|result| std::cmp::Reverse(result.id));
        results.truncate(limit as usize);
        Ok(results)
    }

    async fn add_room_chat_message(
        &self,
        new: &NewRoomChatMessage,
    ) -> Result<RoomChatMessage, StorageError> {
        let mut inner = lock(self);
        let id = inner.multiplayer.next_chat_id;
        inner.multiplayer.next_chat_id = inner
            .multiplayer
            .next_chat_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("room chat ID space exhausted".to_owned()))?;
        let message = RoomChatMessage {
            id,
            room_id: new.room_id,
            sender_id: new.sender_id,
            content: new.content.clone(),
            sent_at: new.sent_at,
        };
        inner.multiplayer.chat_by_id.insert(id, message.clone());
        inner
            .multiplayer
            .chat_ids_by_room
            .entry(new.room_id.0)
            .or_default()
            .push(id);
        Ok(message)
    }

    async fn room_chat_messages(
        &self,
        room_id: RoomId,
        limit: u32,
        since: Option<u64>,
    ) -> Result<Vec<RoomChatMessage>, StorageError> {
        let inner = lock(self);
        let Some(ids) = inner.multiplayer.chat_ids_by_room.get(&room_id.0) else {
            return Ok(Vec::new());
        };
        let mut messages: Vec<RoomChatMessage> = ids
            .iter()
            .filter(|id| since.is_none_or(|s| **id > s))
            .filter_map(|id| inner.multiplayer.chat_by_id.get(id).cloned())
            .collect();
        // Newest `limit` messages, returned in ascending ID order.
        if messages.len() > limit as usize {
            let skip = messages.len() - limit as usize;
            messages.drain(..skip);
        }
        Ok(messages)
    }

    async fn prune_room_chat(&self, room_id: RoomId, keep: u64) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let Some(ids) = inner.multiplayer.chat_ids_by_room.get_mut(&room_id.0) else {
            return Ok(0);
        };
        if ids.len() <= keep as usize {
            return Ok(0);
        }
        let remove_count = ids.len() - keep as usize;
        let removed: Vec<u64> = ids.drain(..remove_count).collect();
        for id in &removed {
            inner.multiplayer.chat_by_id.remove(id);
        }
        Ok(remove_count as u64)
    }

    async fn delete_room_chat(&self, room_id: RoomId) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let Some(ids) = inner.multiplayer.chat_ids_by_room.remove(&room_id.0) else {
            return Ok(0);
        };
        let count = ids.len() as u64;
        for id in ids {
            inner.multiplayer.chat_by_id.remove(&id);
        }
        Ok(count)
    }

    async fn create_room_score_attempt(
        &self,
        new: &NewRoomScoreAttempt,
        item_max_attempts: Option<u32>,
        room_max_attempts: Option<u32>,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        if inner
            .multiplayer
            .score_links_by_token
            .contains_key(&new.token_id)
        {
            return Err(StorageError::Other(
                "room score token link already exists".to_owned(),
            ));
        }
        let key = (new.room_id.0, new.playlist_item_id, new.user_id.get());
        let item_attempts = inner
            .multiplayer
            .high_scores_by_key
            .get(&key)
            .map(|row| row.attempts)
            .unwrap_or(0);
        if item_max_attempts.is_some_and(|max| item_attempts >= max) {
            return Ok(false);
        }
        let room_attempts: u32 = inner
            .multiplayer
            .high_scores_by_key
            .iter()
            .filter(|((room, _, user), _)| *room == new.room_id.0 && *user == new.user_id.get())
            .map(|(_, row)| row.attempts)
            .sum();
        if room_max_attempts.is_some_and(|max| room_attempts >= max) {
            return Ok(false);
        }
        let row = inner
            .multiplayer
            .high_scores_by_key
            .entry(key)
            .or_insert_with(|| PlaylistHighScore {
                room_id: new.room_id,
                playlist_item_id: new.playlist_item_id,
                user_id: new.user_id,
                score_id: None,
                accuracy: 0.0,
                total_score: 0,
                attempts: 0,
                updated_at: new.created_at,
            });
        row.attempts = row.attempts.saturating_add(1);
        row.updated_at = new.created_at;
        let link = RoomScoreLink {
            token_id: new.token_id,
            room_id: new.room_id,
            playlist_item_id: new.playlist_item_id,
            user_id: new.user_id,
            beatmap_id: new.beatmap_id,
            ruleset: new.ruleset,
            room_kind: new.room_kind,
            created_at: new.created_at,
            score_id: None,
            passed: None,
            accuracy: None,
            total_score: None,
            submitted_at: None,
        };
        inner
            .multiplayer
            .score_links_by_token
            .insert(new.token_id, link);
        Ok(true)
    }

    async fn find_room_score_link(
        &self,
        token_id: u64,
    ) -> Result<Option<RoomScoreLink>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .multiplayer
            .score_links_by_token
            .get(&token_id)
            .cloned())
    }

    async fn complete_room_score_link(
        &self,
        token_id: u64,
        score_id: ScoreId,
        passed: bool,
        accuracy: f64,
        total_score: i64,
        submitted_at: Timestamp,
    ) -> Result<RoomScoreLink, StorageError> {
        let mut inner = lock(self);
        let Some(existing) = inner
            .multiplayer
            .score_links_by_token
            .get(&token_id)
            .cloned()
        else {
            return Err(StorageError::Other(
                "room score token link not found".to_owned(),
            ));
        };
        if existing.score_id.is_some() {
            return Ok(existing);
        }
        let link = inner
            .multiplayer
            .score_links_by_token
            .get_mut(&token_id)
            .expect("checked above");
        link.score_id = Some(score_id);
        link.passed = Some(passed);
        link.accuracy = Some(accuracy);
        link.total_score = Some(total_score);
        link.submitted_at = Some(submitted_at);
        let link = link.clone();
        let key = (link.room_id.0, link.playlist_item_id, link.user_id.get());
        let row = inner
            .multiplayer
            .high_scores_by_key
            .entry(key)
            .or_insert_with(|| PlaylistHighScore {
                room_id: link.room_id,
                playlist_item_id: link.playlist_item_id,
                user_id: link.user_id,
                score_id: None,
                accuracy: 0.0,
                total_score: 0,
                attempts: 0,
                updated_at: submitted_at,
            });
        let qualifies = (passed || link.room_kind == nagoya_domain::RoomKind::Realtime)
            && total_score > row.total_score;
        if qualifies {
            row.score_id = Some(score_id);
            row.accuracy = accuracy;
            row.total_score = total_score;
        }
        row.updated_at = submitted_at;
        Ok(link)
    }

    async fn room_score_links(&self, room_id: RoomId) -> Result<Vec<RoomScoreLink>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .multiplayer
            .score_links_by_token
            .values()
            .filter(|link| link.room_id == room_id)
            .cloned()
            .collect())
    }

    async fn room_high_scores(
        &self,
        room_id: RoomId,
    ) -> Result<Vec<PlaylistHighScore>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .multiplayer
            .high_scores_by_key
            .values()
            .filter(|row| row.room_id == room_id)
            .cloned()
            .collect())
    }

    async fn add_room_event(&self, new: &NewRoomEvent) -> Result<RoomEvent, StorageError> {
        let mut inner = lock(self);
        let id = inner.multiplayer.next_room_event_id;
        inner.multiplayer.next_room_event_id = inner
            .multiplayer
            .next_room_event_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("room event ID space exhausted".to_owned()))?;
        let event = RoomEvent {
            id,
            room_id: new.room_id,
            event_type: new.event_type,
            playlist_item_id: new.playlist_item_id,
            user_id: new.user_id,
            detail: new.detail.clone(),
            created_at: new.created_at,
            updated_at: new.created_at,
        };
        inner.multiplayer.room_events.push(event.clone());
        Ok(event)
    }

    async fn room_events(
        &self,
        room_id: RoomId,
        query: &RoomEventQuery,
    ) -> Result<Vec<RoomEvent>, StorageError> {
        let inner = lock(self);
        let mut rows: Vec<RoomEvent> = inner
            .multiplayer
            .room_events
            .iter()
            .filter(|event| event.room_id == room_id)
            .cloned()
            .collect();
        if let Some(after) = query.after {
            rows.retain(|event| event.id > after);
            rows.sort_by_key(|event| event.id);
            rows.truncate(query.limit as usize);
        } else {
            if let Some(before) = query.before {
                rows.retain(|event| event.id < before);
            }
            rows.sort_by_key(|event| std::cmp::Reverse(event.id));
            rows.truncate(query.limit as usize);
            rows.reverse();
        }
        Ok(rows)
    }

    async fn room_event_bounds(&self, room_id: RoomId) -> Result<(u64, u64), StorageError> {
        let inner = lock(self);
        let mut min: Option<u64> = None;
        let mut max: Option<u64> = None;
        for event in inner
            .multiplayer
            .room_events
            .iter()
            .filter(|event| event.room_id == room_id)
        {
            min = Some(min.map_or(event.id, |m| m.min(event.id)));
            max = Some(max.map_or(event.id, |m| m.max(event.id)));
        }
        Ok((min.unwrap_or(0), max.unwrap_or(0)))
    }

    async fn room_playlist_game_started_event(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Option<RoomEvent>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .multiplayer
            .room_events
            .iter()
            .filter(|event| {
                event.room_id == room_id
                    && event.event_type == RoomEventType::GameStarted
                    && event.playlist_item_id == Some(playlist_item_id)
            })
            .max_by_key(|event| event.id)
            .cloned())
    }
}
