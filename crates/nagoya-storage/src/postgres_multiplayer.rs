//! PostgreSQL implementation of the multiplayer repository port
//! (`nagoya_multiplayer::MultiplayerRepository`), feature `postgres`.
//!
//! Runtime-checked queries (no compile-time `DATABASE_URL`), matching
//! the workspace convention. Match results are written transactionally
//! with their entries (migration `0012_multiplayer.sql`). Mod
//! configurations preserve the original client representation:
//! `mods_kind` = 'stable' (legacy bitmask in `mods_bits`) or 'lazer'
//! (comma-separated acronyms in `mods_acronyms`).

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{
    BeatmapId, MatchResult, MatchScoreEntry, ModConfiguration, Readiness, RoomChatMessage, RoomId,
    RoomKind, Ruleset, ScoreId, SlotScore, Team, TeamMode, Timestamp, UserId, WinCondition,
};
use nagoya_multiplayer::{
    MultiplayerRepository, NewMatchResult, NewRoomChatMessage, NewRoomEvent, NewRoomScoreAttempt,
    PlaylistHighScore, RoomEvent, RoomEventQuery, RoomEventType, RoomScoreLink,
};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

fn invalid(msg: String) -> StorageError {
    StorageError::Other(format!("invalid multiplayer row: {msg}"))
}

fn mods_to_row(mods: &ModConfiguration) -> (&'static str, i64, String) {
    match mods {
        ModConfiguration::Stable { legacy_bits } => {
            ("stable", i64::from(*legacy_bits), String::new())
        }
        ModConfiguration::Lazer { acronyms } => ("lazer", 0, acronyms.join(",")),
    }
}

fn mods_from_row(kind: &str, bits: i64, acronyms: &str) -> Result<ModConfiguration, StorageError> {
    match kind {
        "stable" => Ok(ModConfiguration::Stable {
            legacy_bits: u32::try_from(bits).map_err(|_| invalid("bad mods_bits".to_owned()))?,
        }),
        "lazer" => Ok(ModConfiguration::Lazer {
            acronyms: if acronyms.is_empty() {
                Vec::new()
            } else {
                acronyms.split(',').map(str::to_owned).collect()
            },
        }),
        other => Err(invalid(format!("unknown mods_kind {other}"))),
    }
}

fn map_result_row(row: &sqlx::postgres::PgRow) -> Result<MatchResult, StorageError> {
    let id: i64 = row.try_get("id").map_err(err)?;
    let room_id: i64 = row.try_get("room_id").map_err(err)?;
    let ruleset_str: String = row.try_get("ruleset").map_err(err)?;
    let team_mode_str: String = row.try_get("team_mode").map_err(err)?;
    let win_condition_str: String = row.try_get("win_condition").map_err(err)?;
    let beatmap_id: Option<i64> = row.try_get("beatmap_id").map_err(err)?;
    Ok(MatchResult {
        id: u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?,
        room_id: RoomId(
            u64::try_from(room_id).map_err(|_| invalid("negative room_id".to_owned()))?,
        ),
        room_name: row.try_get("room_name").map_err(err)?,
        ruleset: Ruleset::from_lazer_short_name(&ruleset_str)
            .ok_or_else(|| invalid(format!("unknown ruleset {ruleset_str}")))?,
        beatmap_id: beatmap_id.map(|b| nagoya_domain::BeatmapId::new_trusted(b as u64)),
        team_mode: TeamMode::parse(&team_mode_str)
            .ok_or_else(|| invalid(format!("unknown team_mode {team_mode_str}")))?,
        win_condition: WinCondition::parse(&win_condition_str)
            .ok_or_else(|| invalid(format!("unknown win_condition {win_condition_str}")))?,
        started_at: Timestamp::from_unix(row.try_get("started_at").map_err(err)?),
        ended_at: Timestamp::from_unix(row.try_get("ended_at").map_err(err)?),
        entries: Vec::new(),
    })
}

fn map_entry_row(row: &sqlx::postgres::PgRow) -> Result<MatchScoreEntry, StorageError> {
    let user_id: i32 = row.try_get("user_id").map_err(err)?;
    let slot: i32 = row.try_get("slot").map_err(err)?;
    let team_str: String = row.try_get("team").map_err(err)?;
    let mods_kind: String = row.try_get("mods_kind").map_err(err)?;
    let mods_bits: i64 = row.try_get("mods_bits").map_err(err)?;
    let mods_acronyms: String = row.try_get("mods_acronyms").map_err(err)?;
    let readiness_str: String = row.try_get("readiness").map_err(err)?;
    let placement: i32 = row.try_get("placement").map_err(err)?;
    let total_score: Option<i64> = row.try_get("total_score").map_err(err)?;
    let accuracy: Option<f64> = row.try_get("accuracy").map_err(err)?;
    let max_combo: Option<i32> = row.try_get("max_combo").map_err(err)?;
    let combo: Option<i32> = row.try_get("combo").map_err(err)?;
    let misses: Option<i32> = row.try_get("misses").map_err(err)?;
    let score = match (total_score, accuracy, max_combo, combo, misses) {
        (Some(total), Some(acc), Some(max_c), Some(cur_c), Some(miss)) => Some(SlotScore {
            total_score: u64::try_from(total)
                .map_err(|_| invalid("negative total_score".to_owned()))?,
            accuracy: acc,
            max_combo: u32::try_from(max_c)
                .map_err(|_| invalid("negative max_combo".to_owned()))?,
            combo: u32::try_from(cur_c).map_err(|_| invalid("negative combo".to_owned()))?,
            misses: u32::try_from(miss).map_err(|_| invalid("negative misses".to_owned()))?,
        }),
        (None, None, None, None, None) => None,
        _ => return Err(invalid("partial score columns".to_owned())),
    };
    Ok(MatchScoreEntry {
        user_id: UserId::new(user_id).ok_or_else(|| invalid("invalid user_id".to_owned()))?,
        slot: u8::try_from(slot).map_err(|_| invalid("bad slot".to_owned()))?,
        team: Team::parse(&team_str).ok_or_else(|| invalid(format!("unknown team {team_str}")))?,
        mods: mods_from_row(&mods_kind, mods_bits, &mods_acronyms)?,
        score,
        readiness: Readiness::parse(&readiness_str)
            .ok_or_else(|| invalid(format!("unknown readiness {readiness_str}")))?,
        placement: u32::try_from(placement).map_err(|_| invalid("bad placement".to_owned()))?,
    })
}

fn map_chat_row(row: &sqlx::postgres::PgRow) -> Result<RoomChatMessage, StorageError> {
    let id: i64 = row.try_get("id").map_err(err)?;
    let room_id: i64 = row.try_get("room_id").map_err(err)?;
    let sender_id: i32 = row.try_get("sender_id").map_err(err)?;
    Ok(RoomChatMessage {
        id: u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?,
        room_id: RoomId(
            u64::try_from(room_id).map_err(|_| invalid("negative room_id".to_owned()))?,
        ),
        sender_id: UserId::new(sender_id).ok_or_else(|| invalid("invalid sender_id".to_owned()))?,
        content: row.try_get("content").map_err(err)?,
        sent_at: Timestamp::from_unix(row.try_get("sent_at").map_err(err)?),
    })
}

fn map_score_link_row(row: &sqlx::postgres::PgRow) -> Result<RoomScoreLink, StorageError> {
    let token_id: i64 = row.try_get("token_id").map_err(err)?;
    let score_id: Option<i64> = row.try_get("score_id").map_err(err)?;
    let room_id: i64 = row.try_get("room_id").map_err(err)?;
    let playlist_item_id: i64 = row.try_get("playlist_item_id").map_err(err)?;
    let user_id: i32 = row.try_get("user_id").map_err(err)?;
    let beatmap_id: i64 = row.try_get("beatmap_id").map_err(err)?;
    let ruleset_str: String = row.try_get("ruleset").map_err(err)?;
    let room_kind_str: String = row.try_get("room_kind").map_err(err)?;
    let passed: Option<bool> = row.try_get("passed").map_err(err)?;
    let accuracy: Option<f64> = row.try_get("accuracy").map_err(err)?;
    let total_score: Option<i64> = row.try_get("total_score").map_err(err)?;
    let submitted_at: Option<i64> = row.try_get("submitted_at").map_err(err)?;
    Ok(RoomScoreLink {
        token_id: u64::try_from(token_id).map_err(|_| invalid("negative token_id".to_owned()))?,
        room_id: RoomId(
            u64::try_from(room_id).map_err(|_| invalid("negative room_id".to_owned()))?,
        ),
        playlist_item_id: u64::try_from(playlist_item_id)
            .map_err(|_| invalid("negative playlist_item_id".to_owned()))?,
        user_id: UserId::new(user_id).ok_or_else(|| invalid("invalid user_id".to_owned()))?,
        beatmap_id: BeatmapId::new_trusted(
            u64::try_from(beatmap_id).map_err(|_| invalid("negative beatmap_id".to_owned()))?,
        ),
        ruleset: Ruleset::from_lazer_short_name(&ruleset_str)
            .ok_or_else(|| invalid(format!("unknown ruleset {ruleset_str}")))?,
        room_kind: RoomKind::parse(&room_kind_str)
            .ok_or_else(|| invalid(format!("unknown room_kind {room_kind_str}")))?,
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
        score_id: score_id.map(|id| ScoreId(id as u64)),
        passed,
        accuracy,
        total_score,
        submitted_at: submitted_at.map(Timestamp::from_unix),
    })
}

fn map_high_score_row(row: &sqlx::postgres::PgRow) -> Result<PlaylistHighScore, StorageError> {
    let room_id: i64 = row.try_get("room_id").map_err(err)?;
    let playlist_item_id: i64 = row.try_get("playlist_item_id").map_err(err)?;
    let user_id: i32 = row.try_get("user_id").map_err(err)?;
    let score_id: Option<i64> = row.try_get("score_id").map_err(err)?;
    let attempts: i32 = row.try_get("attempts").map_err(err)?;
    Ok(PlaylistHighScore {
        room_id: RoomId(
            u64::try_from(room_id).map_err(|_| invalid("negative room_id".to_owned()))?,
        ),
        playlist_item_id: u64::try_from(playlist_item_id)
            .map_err(|_| invalid("negative playlist_item_id".to_owned()))?,
        user_id: UserId::new(user_id).ok_or_else(|| invalid("invalid user_id".to_owned()))?,
        score_id: score_id.map(|id| ScoreId(id as u64)),
        accuracy: row.try_get("accuracy").map_err(err)?,
        total_score: row.try_get("total_score").map_err(err)?,
        attempts: u32::try_from(attempts).map_err(|_| invalid("negative attempts".to_owned()))?,
        updated_at: Timestamp::from_unix(row.try_get("updated_at").map_err(err)?),
    })
}

fn map_room_event_row(row: &sqlx::postgres::PgRow) -> Result<RoomEvent, StorageError> {
    let id: i64 = row.try_get("id").map_err(err)?;
    let room_id: i64 = row.try_get("room_id").map_err(err)?;
    let event_type_str: String = row.try_get("event_type").map_err(err)?;
    let playlist_item_id: Option<i64> = row.try_get("playlist_item_id").map_err(err)?;
    let user_id: Option<i32> = row.try_get("user_id").map_err(err)?;
    let event_detail: Option<String> = row.try_get("event_detail").map_err(err)?;
    Ok(RoomEvent {
        id: u64::try_from(id).map_err(|_| invalid("negative event id".to_owned()))?,
        room_id: RoomId(
            u64::try_from(room_id).map_err(|_| invalid("negative room_id".to_owned()))?,
        ),
        event_type: RoomEventType::parse(&event_type_str)
            .ok_or_else(|| invalid(format!("unknown event_type {event_type_str}")))?,
        playlist_item_id: playlist_item_id
            .map(|id| {
                u64::try_from(id).map_err(|_| invalid("negative playlist_item_id".to_owned()))
            })
            .transpose()?,
        user_id: user_id
            .map(|id| UserId::new(id).ok_or_else(|| invalid("invalid event user_id".to_owned())))
            .transpose()?,
        detail: match event_detail {
            Some(raw) => Some(crate::event_detail::decode_detail(&raw)?),
            None => None,
        },
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
        updated_at: Timestamp::from_unix(row.try_get("updated_at").map_err(err)?),
    })
}

/// Load the entries of a result, ordered by placement.
async fn load_entries(
    storage: &PostgresStorage,
    result_id: u64,
) -> Result<Vec<MatchScoreEntry>, StorageError> {
    let rows = sqlx::query(
        "SELECT user_id, slot, team, mods_kind, mods_bits, mods_acronyms,
                total_score, accuracy, max_combo, combo, misses, readiness, placement
         FROM match_result_entries
         WHERE result_id = $1
         ORDER BY placement ASC",
    )
    .bind(result_id as i64)
    .fetch_all(storage.pool())
    .await
    .map_err(err)?;
    rows.iter().map(map_entry_row).collect()
}

#[async_trait]
impl MultiplayerRepository for PostgresStorage {
    async fn record_match_result(&self, new: &NewMatchResult) -> Result<MatchResult, StorageError> {
        let mut tx = self.pool().begin().await.map_err(err)?;
        let ruleset = new.ruleset.lazer_short_name();
        let team_mode = new.team_mode.as_str();
        let win_condition = new.win_condition.as_str();
        let row = sqlx::query(
            "INSERT INTO match_results
                 (room_id, room_name, ruleset, beatmap_id, team_mode, win_condition,
                  started_at, ended_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING id",
        )
        .bind(new.room_id.0 as i64)
        .bind(&new.room_name)
        .bind(ruleset)
        .bind(new.beatmap_id.map(|b| b.get() as i64))
        .bind(team_mode)
        .bind(win_condition)
        .bind(new.started_at.unix())
        .bind(new.ended_at.unix())
        .fetch_one(&mut *tx)
        .await
        .map_err(err)?;
        let id: i64 = row.try_get("id").map_err(err)?;

        for entry in &new.entries {
            let (mods_kind, mods_bits, mods_acronyms) = mods_to_row(&entry.mods);
            let (total_score, accuracy, max_combo, combo, misses) = match &entry.score {
                Some(score) => (
                    Some(score.total_score as i64),
                    Some(score.accuracy),
                    Some(score.max_combo as i32),
                    Some(score.combo as i32),
                    Some(score.misses as i32),
                ),
                None => (None, None, None, None, None),
            };
            sqlx::query(
                "INSERT INTO match_result_entries
                     (result_id, user_id, slot, team, mods_kind, mods_bits, mods_acronyms,
                      total_score, accuracy, max_combo, combo, misses, readiness, placement)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(id)
            .bind(entry.user_id.get())
            .bind(i32::from(entry.slot))
            .bind(entry.team.as_str())
            .bind(mods_kind)
            .bind(mods_bits)
            .bind(&mods_acronyms)
            .bind(total_score)
            .bind(accuracy)
            .bind(max_combo)
            .bind(combo)
            .bind(misses)
            .bind(entry.readiness.as_str())
            .bind(entry.placement as i32)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;

        let mut result = MatchResult {
            id: u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?,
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
        result.entries = load_entries(self, result.id).await?;
        Ok(result)
    }

    async fn find_match_result(&self, id: u64) -> Result<Option<MatchResult>, StorageError> {
        let row = sqlx::query("SELECT * FROM match_results WHERE id = $1")
            .bind(id as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(err)?;
        let Some(row) = row else { return Ok(None) };
        let mut result = map_result_row(&row)?;
        result.entries = load_entries(self, result.id).await?;
        Ok(Some(result))
    }

    async fn list_room_match_results(
        &self,
        room_id: RoomId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError> {
        let rows =
            sqlx::query("SELECT * FROM match_results WHERE room_id = $1 ORDER BY id DESC LIMIT $2")
                .bind(room_id.0 as i64)
                .bind(i64::from(limit))
                .fetch_all(self.pool())
                .await
                .map_err(err)?;
        let mut results = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut result = map_result_row(row)?;
            result.entries = load_entries(self, result.id).await?;
            results.push(result);
        }
        Ok(results)
    }

    async fn list_user_match_results(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError> {
        let rows = sqlx::query(
            "SELECT DISTINCT r.* FROM match_results r
             JOIN match_result_entries e ON e.result_id = r.id
             WHERE e.user_id = $1
             ORDER BY r.id DESC
             LIMIT $2",
        )
        .bind(user_id.get())
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        let mut results = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut result = map_result_row(row)?;
            result.entries = load_entries(self, result.id).await?;
            results.push(result);
        }
        Ok(results)
    }

    async fn add_room_chat_message(
        &self,
        new: &NewRoomChatMessage,
    ) -> Result<RoomChatMessage, StorageError> {
        let row = sqlx::query(
            "INSERT INTO room_chat_messages (room_id, sender_id, content, sent_at)
             VALUES ($1, $2, $3, $4)
             RETURNING id, room_id, sender_id, content, sent_at",
        )
        .bind(new.room_id.0 as i64)
        .bind(new.sender_id.get())
        .bind(&new.content)
        .bind(new.sent_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_chat_row(&row)
    }

    async fn room_chat_messages(
        &self,
        room_id: RoomId,
        limit: u32,
        since: Option<u64>,
    ) -> Result<Vec<RoomChatMessage>, StorageError> {
        // Newest `limit` messages after `since`, returned ascending.
        let rows = sqlx::query(
            "SELECT * FROM (
                 SELECT id, room_id, sender_id, content, sent_at
                 FROM room_chat_messages
                 WHERE room_id = $1 AND ($2::BIGINT IS NULL OR id > $2)
                 ORDER BY id DESC
                 LIMIT $3
             ) newest
             ORDER BY id ASC",
        )
        .bind(room_id.0 as i64)
        .bind(since.map(|s| s as i64))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_chat_row).collect()
    }

    async fn prune_room_chat(&self, room_id: RoomId, keep: u64) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "DELETE FROM room_chat_messages
             WHERE room_id = $1
               AND id NOT IN (
                   SELECT id FROM room_chat_messages
                   WHERE room_id = $1
                   ORDER BY id DESC
                   LIMIT $2
               )",
        )
        .bind(room_id.0 as i64)
        .bind(keep as i64)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected())
    }

    async fn delete_room_chat(&self, room_id: RoomId) -> Result<u64, StorageError> {
        let result = sqlx::query("DELETE FROM room_chat_messages WHERE room_id = $1")
            .bind(room_id.0 as i64)
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected())
    }

    async fn create_room_score_attempt(
        &self,
        new: &NewRoomScoreAttempt,
        item_max_attempts: Option<u32>,
        room_max_attempts: Option<u32>,
    ) -> Result<bool, StorageError> {
        let mut tx = self.pool().begin().await.map_err(err)?;
        // Serialize attempt accounting per (room, user) across playlist
        // items so concurrent token requests cannot both pass the
        // room-wide or per-item limit check. The advisory lock is
        // transaction-scoped and released on commit/rollback.
        let lock_key = format!(
            "multiplayer-score-attempt:{}:{}",
            new.room_id.0,
            new.user_id.get()
        );
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(&lock_key)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        let item_attempts: Option<i32> = sqlx::query_scalar(
            "SELECT attempts FROM multiplayer_scores_high
             WHERE room_id = $1 AND playlist_item_id = $2 AND user_id = $3
             FOR UPDATE",
        )
        .bind(new.room_id.0 as i64)
        .bind(new.playlist_item_id as i64)
        .bind(new.user_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        let item_attempts = item_attempts.unwrap_or(0).max(0) as u32;
        if item_max_attempts.is_some_and(|max| item_attempts >= max) {
            return Ok(false);
        }
        let room_attempts: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(attempts), 0)::BIGINT FROM multiplayer_scores_high
             WHERE room_id = $1 AND user_id = $2",
        )
        .bind(new.room_id.0 as i64)
        .bind(new.user_id.get())
        .fetch_one(&mut *tx)
        .await
        .map_err(err)?;
        if room_max_attempts.is_some_and(|max| room_attempts.max(0) as u32 >= max) {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO multiplayer_playlist_item_scores
                 (token_id, score_id, room_id, playlist_item_id, user_id, beatmap_id,
                  ruleset, room_kind, created_at)
             VALUES ($1, NULL, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(new.token_id as i64)
        .bind(new.room_id.0 as i64)
        .bind(new.playlist_item_id as i64)
        .bind(new.user_id.get())
        .bind(new.beatmap_id.get() as i64)
        .bind(new.ruleset.lazer_short_name())
        .bind(new.room_kind.as_str())
        .bind(new.created_at.unix())
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query(
            "INSERT INTO multiplayer_scores_high
                 (room_id, playlist_item_id, user_id, score_id, accuracy, total_score,
                  attempts, updated_at)
             VALUES ($1, $2, $3, NULL, 0, 0, 1, $4)
             ON CONFLICT (room_id, playlist_item_id, user_id)
             DO UPDATE SET attempts = multiplayer_scores_high.attempts + 1,
                           updated_at = EXCLUDED.updated_at",
        )
        .bind(new.room_id.0 as i64)
        .bind(new.playlist_item_id as i64)
        .bind(new.user_id.get())
        .bind(new.created_at.unix())
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)?;
        Ok(true)
    }

    async fn find_room_score_link(
        &self,
        token_id: u64,
    ) -> Result<Option<RoomScoreLink>, StorageError> {
        let row = sqlx::query("SELECT * FROM multiplayer_playlist_item_scores WHERE token_id = $1")
            .bind(token_id as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(err)?;
        row.as_ref().map(map_score_link_row).transpose()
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
        let mut tx = self.pool().begin().await.map_err(err)?;
        let row = sqlx::query(
            "SELECT * FROM multiplayer_playlist_item_scores WHERE token_id = $1 FOR UPDATE",
        )
        .bind(token_id as i64)
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        let Some(row) = row else {
            return Err(StorageError::Other(
                "room score token link not found".to_owned(),
            ));
        };
        let existing = map_score_link_row(&row)?;
        if existing.score_id.is_some() {
            return Ok(existing);
        }
        let updated = sqlx::query(
            "UPDATE multiplayer_playlist_item_scores
             SET score_id = $2, passed = $3, accuracy = $4, total_score = $5, submitted_at = $6
             WHERE token_id = $1
             RETURNING *",
        )
        .bind(token_id as i64)
        .bind(score_id.0 as i64)
        .bind(passed)
        .bind(accuracy)
        .bind(total_score)
        .bind(submitted_at.unix())
        .fetch_one(&mut *tx)
        .await
        .map_err(err)?;
        let link = map_score_link_row(&updated)?;
        let high = sqlx::query(
            "SELECT score_id, total_score FROM multiplayer_scores_high
             WHERE room_id = $1 AND playlist_item_id = $2 AND user_id = $3
             FOR UPDATE",
        )
        .bind(link.room_id.0 as i64)
        .bind(link.playlist_item_id as i64)
        .bind(link.user_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        let (current_score_id, current_total): (Option<i64>, i64) = match high {
            Some(row) => (
                row.try_get("score_id").map_err(err)?,
                row.try_get("total_score").map_err(err)?,
            ),
            None => (None, 0),
        };
        let _ = current_score_id;
        let qualifies =
            (passed || link.room_kind == RoomKind::Realtime) && total_score > current_total;
        if qualifies {
            sqlx::query(
                "INSERT INTO multiplayer_scores_high
                     (room_id, playlist_item_id, user_id, score_id, accuracy, total_score,
                      attempts, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, 0, $7)
                 ON CONFLICT (room_id, playlist_item_id, user_id)
                 DO UPDATE SET score_id = EXCLUDED.score_id,
                               accuracy = EXCLUDED.accuracy,
                               total_score = EXCLUDED.total_score,
                               updated_at = EXCLUDED.updated_at",
            )
            .bind(link.room_id.0 as i64)
            .bind(link.playlist_item_id as i64)
            .bind(link.user_id.get())
            .bind(score_id.0 as i64)
            .bind(accuracy)
            .bind(total_score)
            .bind(submitted_at.unix())
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        } else {
            sqlx::query(
                "UPDATE multiplayer_scores_high SET updated_at = $4
                 WHERE room_id = $1 AND playlist_item_id = $2 AND user_id = $3",
            )
            .bind(link.room_id.0 as i64)
            .bind(link.playlist_item_id as i64)
            .bind(link.user_id.get())
            .bind(submitted_at.unix())
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;
        Ok(link)
    }

    async fn room_score_links(&self, room_id: RoomId) -> Result<Vec<RoomScoreLink>, StorageError> {
        let rows = sqlx::query(
            "SELECT * FROM multiplayer_playlist_item_scores
             WHERE room_id = $1 ORDER BY created_at ASC, token_id ASC",
        )
        .bind(room_id.0 as i64)
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_score_link_row).collect()
    }

    async fn room_high_scores(
        &self,
        room_id: RoomId,
    ) -> Result<Vec<PlaylistHighScore>, StorageError> {
        let rows = sqlx::query(
            "SELECT * FROM multiplayer_scores_high WHERE room_id = $1
             ORDER BY playlist_item_id ASC, user_id ASC",
        )
        .bind(room_id.0 as i64)
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_high_score_row).collect()
    }

    async fn add_room_event(&self, new: &NewRoomEvent) -> Result<RoomEvent, StorageError> {
        let detail = new
            .detail
            .as_ref()
            .map(|detail| crate::event_detail::encode_detail(detail).to_string());
        let row = sqlx::query(
            "INSERT INTO multiplayer_realtime_room_events
                 (room_id, event_type, playlist_item_id, user_id, event_detail,
                  created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $6)
             RETURNING *",
        )
        .bind(new.room_id.0 as i64)
        .bind(new.event_type.as_str())
        .bind(new.playlist_item_id.map(|id| id as i64))
        .bind(new.user_id.map(|id| id.get()))
        .bind(detail)
        .bind(new.created_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_room_event_row(&row)
    }

    async fn room_events(
        &self,
        room_id: RoomId,
        query: &RoomEventQuery,
    ) -> Result<Vec<RoomEvent>, StorageError> {
        let rows = if let Some(after) = query.after {
            sqlx::query(
                "SELECT * FROM multiplayer_realtime_room_events
                 WHERE room_id = $1 AND id > $2
                 ORDER BY id ASC LIMIT $3",
            )
            .bind(room_id.0 as i64)
            .bind(after as i64)
            .bind(i64::from(query.limit))
            .fetch_all(self.pool())
            .await
            .map_err(err)?
        } else {
            let rows = sqlx::query(
                "SELECT * FROM multiplayer_realtime_room_events
                 WHERE room_id = $1 AND ($2::BIGINT IS NULL OR id < $2)
                 ORDER BY id DESC LIMIT $3",
            )
            .bind(room_id.0 as i64)
            .bind(query.before.map(|b| b as i64))
            .bind(i64::from(query.limit))
            .fetch_all(self.pool())
            .await
            .map_err(err)?;
            let mut rows = rows;
            rows.reverse();
            rows
        };
        rows.iter().map(map_room_event_row).collect()
    }

    async fn room_event_bounds(&self, room_id: RoomId) -> Result<(u64, u64), StorageError> {
        let row = sqlx::query(
            "SELECT COALESCE(MIN(id), 0)::BIGINT AS first_id,
                    COALESCE(MAX(id), 0)::BIGINT AS last_id
             FROM multiplayer_realtime_room_events WHERE room_id = $1",
        )
        .bind(room_id.0 as i64)
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        let first: i64 = row.try_get("first_id").map_err(err)?;
        let last: i64 = row.try_get("last_id").map_err(err)?;
        Ok((
            u64::try_from(first).map_err(|_| invalid("negative first_id".to_owned()))?,
            u64::try_from(last).map_err(|_| invalid("negative last_id".to_owned()))?,
        ))
    }

    async fn room_playlist_game_started_event(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Option<RoomEvent>, StorageError> {
        let row = sqlx::query(
            "SELECT * FROM multiplayer_realtime_room_events
             WHERE room_id = $1 AND playlist_item_id = $2 AND event_type = $3
             ORDER BY id DESC LIMIT 1",
        )
        .bind(room_id.0 as i64)
        .bind(playlist_item_id as i64)
        .bind(RoomEventType::GameStarted.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_room_event_row).transpose()
    }
}
