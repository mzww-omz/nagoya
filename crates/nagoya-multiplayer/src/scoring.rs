//! Room playlist score tokens, score completion and leaderboard
//! aggregation (v0.7.0 follow-up).
//!
//! Contracts: ppy/osu-web @ `110e9d0` `Room::startPlay` /
//! `assertValidStartPlay`, `ScoreLink::complete`,
//! `PlaylistItemUserHighScore` and `UserScoreAggregate`; researched in
//! `docs/research/multiplayer/lazer/rest-api.md` §2.7-2.12 and
//! `playlist.md` §5. All permission and validation rules stay in this
//! shared service so both gateways observe the same behavior.

use std::collections::HashMap;

use nagoya_domain::{
    BeatmapId, PlaylistItem, RoomId, RoomKind, Ruleset, ScoreId, Timestamp, UserId,
};

use crate::ports::{NewRoomScoreAttempt, PlaylistHighScore, RoomScoreLink};
use crate::service::{MultiplayerError, MultiplayerService};

/// One user's aggregate entry in a room leaderboard.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomLeaderboardEntry {
    pub user_id: UserId,
    pub accuracy: f64,
    pub attempts: u32,
    pub completed: u32,
    pub total_score: i64,
    pub last_score_id: Option<ScoreId>,
    /// 1-based rank in the room aggregate ordering.
    pub position: u32,
}

/// The room aggregate leaderboard (`RoomsController@leaderboard`).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomLeaderboard {
    pub entries: Vec<RoomLeaderboardEntry>,
    pub viewer: Option<RoomLeaderboardEntry>,
}

impl MultiplayerService {
    /// Validate a room score token request and record the attempt.
    ///
    /// `same_beatmapset` is `Some(true)`/`Some(false)` for freestyle
    /// items when the gateway resolved the requested beatmap's set
    /// through the beatmap provider; `None` disables freestyle items
    /// fail-closed (the caller cannot prove set membership).
    #[allow(clippy::too_many_arguments)]
    pub async fn begin_room_score_attempt(
        &self,
        actor: UserId,
        token_id: u64,
        room_id: RoomId,
        playlist_item_id: u64,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        same_beatmapset: Option<bool>,
        now: Timestamp,
    ) -> Result<RoomScoreLink, MultiplayerError> {
        self.load_user(actor).await?;
        let (item_max, room_max, room_kind) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.settings.kind == RoomKind::Realtime && room.slot_of(actor).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            if room
                .settings
                .ends_at
                .is_some_and(|ends| now.unix() >= ends.unix())
            {
                return Err(MultiplayerError::RoomEnded);
            }
            let Some(item) = room.playlist_item(playlist_item_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if item.expired {
                return Err(MultiplayerError::ScoreSubmissionRejected(
                    "Cannot play an expired playlist item.".to_owned(),
                ));
            }
            if item.played_at.is_some() {
                return Err(MultiplayerError::ScoreSubmissionRejected(
                    "Cannot play a playlist item that has already been played.".to_owned(),
                ));
            }
            let mut validated = item.clone();
            validated.validate()?;
            if item.freestyle {
                if same_beatmapset != Some(true) {
                    return Err(MultiplayerError::ScoreSubmissionRejected(
                        "freestyle beatmap is not in the playlist item's beatmapset".to_owned(),
                    ));
                }
            } else if beatmap_id != item.beatmap_id || ruleset != item.ruleset {
                return Err(MultiplayerError::ScoreSubmissionRejected(
                    "beatmap or ruleset does not match the playlist item".to_owned(),
                ));
            }
            (
                item.max_attempts,
                room.settings.max_attempts,
                room.settings.kind,
            )
        };

        let recorded = self
            .repo
            .create_room_score_attempt(
                &NewRoomScoreAttempt {
                    token_id,
                    room_id,
                    playlist_item_id,
                    user_id: actor,
                    beatmap_id,
                    ruleset,
                    room_kind,
                    created_at: now,
                },
                item_max,
                room_max,
            )
            .await?;
        if !recorded {
            return Err(MultiplayerError::MaxAttemptsReached);
        }
        self.repo
            .find_room_score_link(token_id)
            .await?
            .ok_or(MultiplayerError::NotFound)
    }

    /// Find a room score token link by its core score token id.
    pub async fn room_score_link(
        &self,
        token_id: u64,
    ) -> Result<Option<RoomScoreLink>, MultiplayerError> {
        Ok(self.repo.find_room_score_link(token_id).await?)
    }

    /// Validate that a room score submission may complete (token link
    /// matches, room still accepts scores, required/allowed mods hold)
    /// without storing anything. Callers invoke this before running the
    /// shared score pipeline so invalid submissions never store a score.
    pub async fn validate_room_score_submission(
        &self,
        actor: UserId,
        token_id: u64,
        room_id: RoomId,
        playlist_item_id: u64,
        mods: &[String],
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let link = self
            .repo
            .find_room_score_link(token_id)
            .await?
            .ok_or(MultiplayerError::NotFound)?;
        if link.user_id != actor
            || link.room_id != room_id
            || link.playlist_item_id != playlist_item_id
        {
            return Err(MultiplayerError::NotFound);
        }
        if link.score_id.is_some() {
            return Ok(());
        }
        self.validate_room_score_mods(room_id, playlist_item_id, mods, now)
            .await
    }

    async fn validate_room_score_mods(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
        mods: &[String],
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        let item: PlaylistItem = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if let Some(ends_at) = room.settings.ends_at {
                if now.unix() > ends_at.unix() + 300 {
                    return Err(MultiplayerError::ScoreSubmissionClosed);
                }
            }
            room.playlist_item(playlist_item_id)
                .cloned()
                .ok_or(MultiplayerError::NotFound)?
        };
        let normalize = |acronym: &str| acronym.trim().to_uppercase();
        let submitted: Vec<String> = mods.iter().map(|m| normalize(m)).collect();
        let required: Vec<String> = item.required_mods.iter().map(|m| normalize(m)).collect();
        if required.iter().any(|m| !submitted.contains(m)) {
            return Err(MultiplayerError::ScoreSubmissionRejected(
                "This play does not include the mods required.".to_owned(),
            ));
        }
        if !item.freestyle {
            let allowed: Vec<String> = item.allowed_mods.iter().map(|m| normalize(m)).collect();
            if submitted
                .iter()
                .any(|m| !required.contains(m) && !allowed.contains(m))
            {
                return Err(MultiplayerError::ScoreSubmissionRejected(
                    "This play includes mods that are not allowed.".to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Validate and complete a room score token after the score was
    /// stored by the shared score service. Idempotent: an already
    /// completed token returns its stored link.
    #[allow(clippy::too_many_arguments)]
    pub async fn complete_room_score(
        &self,
        actor: UserId,
        token_id: u64,
        room_id: RoomId,
        playlist_item_id: u64,
        mods: &[String],
        passed: bool,
        accuracy: f64,
        total_score: i64,
        score_id: ScoreId,
        now: Timestamp,
    ) -> Result<RoomScoreLink, MultiplayerError> {
        self.load_user(actor).await?;
        let link = self
            .repo
            .find_room_score_link(token_id)
            .await?
            .ok_or(MultiplayerError::NotFound)?;
        if link.user_id != actor
            || link.room_id != room_id
            || link.playlist_item_id != playlist_item_id
        {
            return Err(MultiplayerError::NotFound);
        }
        if link.score_id.is_some() {
            return Ok(link);
        }

        self.validate_room_score_mods(room_id, playlist_item_id, mods, now)
            .await?;

        Ok(self
            .repo
            .complete_room_score_link(token_id, score_id, passed, accuracy, total_score, now)
            .await?)
    }

    /// Per-user high-score rows of one playlist item (completed scores
    /// only), sorted `score_desc` (`total_score DESC, score_id ASC`).
    pub async fn playlist_high_scores(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Vec<PlaylistHighScore>, MultiplayerError> {
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.playlist_item(playlist_item_id).is_none() {
                return Err(MultiplayerError::NotFound);
            }
        }
        let mut rows = self.repo.room_high_scores(room_id).await?;
        rows.retain(|row| row.playlist_item_id == playlist_item_id && row.score_id.is_some());
        rows.sort_by(|a, b| {
            b.total_score
                .cmp(&a.total_score)
                .then_with(|| a.score_id.cmp(&b.score_id))
        });
        Ok(rows)
    }

    /// Completed score links of one playlist item (for score detail lookup).
    pub async fn room_playlist_score_links(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Vec<RoomScoreLink>, MultiplayerError> {
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.playlist_item(playlist_item_id).is_none() {
                return Err(MultiplayerError::NotFound);
            }
        }
        let mut links = self.repo.room_score_links(room_id).await?;
        links.retain(|link| link.playlist_item_id == playlist_item_id && link.score_id.is_some());
        Ok(links)
    }

    /// Aggregate room leaderboard (`RoomsController@leaderboard`).
    pub async fn room_leaderboard(
        &self,
        room_id: RoomId,
        viewer: Option<UserId>,
    ) -> Result<RoomLeaderboard, MultiplayerError> {
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !inner.rooms.contains_key(&room_id) {
                return Err(MultiplayerError::NotFound);
            }
        }
        let rows = self.repo.room_high_scores(room_id).await?;
        let mut by_user: HashMap<UserId, (f64, u32, u32, i64, Option<ScoreId>)> = HashMap::new();
        for row in rows {
            let entry = by_user.entry(row.user_id).or_insert((0.0, 0, 0, 0, None));
            entry.1 = entry.1.saturating_add(row.attempts);
            if let Some(score_id) = row.score_id {
                entry.0 += row.accuracy;
                entry.2 += 1;
                entry.3 += row.total_score;
                entry.4 = Some(entry.4.map_or(score_id, |cur| cur.max(score_id)));
            }
        }
        let mut entries: Vec<RoomLeaderboardEntry> = by_user
            .into_iter()
            .filter(|(_, (_, _, completed, _, _))| *completed > 0)
            .map(
                |(user_id, (accuracy_sum, attempts, completed, total_score, last))| {
                    RoomLeaderboardEntry {
                        user_id,
                        accuracy: if completed > 0 {
                            accuracy_sum / f64::from(completed)
                        } else {
                            0.0
                        },
                        attempts,
                        completed,
                        total_score,
                        last_score_id: last,
                        position: 0,
                    }
                },
            )
            .collect();
        entries.sort_by(|a, b| {
            b.total_score.cmp(&a.total_score).then_with(|| {
                a.last_score_id
                    .map(|id| id.0)
                    .unwrap_or(0)
                    .cmp(&b.last_score_id.map(|id| id.0).unwrap_or(0))
            })
        });
        for (index, entry) in entries.iter_mut().enumerate() {
            entry.position = index as u32 + 1;
        }
        let viewer_entry = viewer.and_then(|id| entries.iter().find(|e| e.user_id == id).cloned());
        Ok(RoomLeaderboard {
            entries,
            viewer: viewer_entry,
        })
    }
}
