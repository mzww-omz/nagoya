//! In-memory adapter for the multiplayer port (v0.6.0).
//!
//! Deterministic and dependency-free, mirroring the other in-memory
//! adapters. Only durable data is stored here (match results and room
//! chat history); authoritative room state is ephemeral and lives in
//! `nagoya-multiplayer::MultiplayerService`.

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{MatchResult, RoomChatMessage, RoomId, UserId};
use nagoya_multiplayer::{MultiplayerRepository, NewMatchResult, NewRoomChatMessage};

use crate::memory::MemoryStorage;

fn lock(storage: &MemoryStorage) -> std::sync::MutexGuard<'_, crate::memory::Inner> {
    storage.inner.lock().unwrap_or_else(|e| e.into_inner())
}

#[async_trait]
impl MultiplayerRepository for MemoryStorage {
    async fn record_match_result(
        &self,
        new: &NewMatchResult,
    ) -> Result<MatchResult, StorageError> {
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
}
