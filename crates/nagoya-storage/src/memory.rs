//! In-memory storage adapter.
//!
//! Deterministic and dependency-free: used by unit/integration tests and
//! for local development without a database. User IDs start at 3,
//! reserving 1 (server bot) and 2, mirroring the community convention
//! (bancho.py `FIRST_USER_ID = 3`).

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use nagoya_auth::TokenDigest;
use nagoya_core::ports::{
    MediaRepository, NewScoreToken, NewSession, NewUser, RankHistoryRepository, ScoreToken,
    ScoreTokenRepository, ScoreTokenState, SessionRepository, StorageError, StoredUser,
    TokenConsumeResult, UserRepository,
};
use nagoya_domain::{
    ClientPrivileges, MediaAsset, MediaId, NewMediaAsset, PlayerSession, RankHistoryPoint,
    RankingCategory, RankingPartition, Ruleset, ScoreId, SessionId, SessionState, Timestamp, User,
    UserId, Username,
};

/// The first user ID handed out by adapters.
pub const FIRST_USER_ID: i32 = 3;

#[derive(Debug, Clone)]
pub(crate) struct UserRow {
    pub(crate) user: User,
    pub(crate) credential_hash: String,
}

#[derive(Debug, Clone)]
pub(crate) struct SessionRow {
    pub(crate) session: PlayerSession,
    pub(crate) token_digest: TokenDigest,
    pub(crate) refresh_token_digest: Option<TokenDigest>,
}

#[derive(Debug, Default)]
pub(crate) struct Inner {
    pub(crate) users_by_id: HashMap<i32, UserRow>,
    pub(crate) user_id_by_name_lower: HashMap<String, i32>,
    pub(crate) next_user_id: i32,
    pub(crate) sessions_by_id: HashMap<u64, SessionRow>,
    pub(crate) session_id_by_digest: HashMap<TokenDigest, u64>,
    pub(crate) session_id_by_refresh_digest: HashMap<TokenDigest, u64>,
    pub(crate) next_session_id: u64,
    pub(crate) scores_by_id: HashMap<u64, nagoya_domain::Score>,
    pub(crate) score_id_by_key: HashMap<(i32, String), u64>,
    pub(crate) next_score_id: u64,
    /// Score pins (v0.5.0): (user, score) -> display order.
    pub(crate) score_pins: HashMap<(i32, u64), u32>,
    /// Beatmapset favourites (v0.5.0): (user, set) -> created-at unix.
    pub(crate) favourites: HashMap<(i32, u64), i64>,
    pub(crate) statistics: HashMap<StatsKey, nagoya_domain::PlayerStatistics>,
    /// News posts (v0.8.0): id -> post; IDs assigned from next_news_id.
    pub(crate) news_posts: HashMap<u64, nagoya_core::NewsPost>,
    pub(crate) next_news_id: u64,
    /// Media assets (v0.10.0): id -> metadata; next id from next_media_id.
    pub(crate) media_assets: HashMap<u64, MediaAsset>,
    pub(crate) next_media_id: u64,
    /// Beatmapset cover references: beatmapset id -> media id.
    pub(crate) beatmap_covers: HashMap<u64, MediaId>,
    /// Historical ranking snapshots (v0.10.0).
    pub(crate) rank_history: Vec<RankHistoryPoint>,
    /// Per-user notification/privacy preferences (v0.11.0): user id -> prefs.
    pub(crate) preferences: HashMap<i32, nagoya_domain::UserPreferences>,
    pub(crate) social: SocialInner,
    pub(crate) tokens_by_id: HashMap<u64, ScoreToken>,
    pub(crate) token_order: std::collections::VecDeque<u64>,
    pub(crate) multiplayer: MultiplayerInner,
}

/// In-memory multiplayer state (v0.6.0): durable match results and room
/// chat history. Authoritative room state is ephemeral and lives in
/// `nagoya-multiplayer::MultiplayerService`, not here.
#[derive(Debug, Default)]
pub(crate) struct MultiplayerInner {
    pub(crate) match_results_by_id: HashMap<u64, nagoya_domain::MatchResult>,
    pub(crate) next_match_result_id: u64,
    pub(crate) chat_by_id: HashMap<u64, nagoya_domain::RoomChatMessage>,
    /// Ordered chat message IDs per room (ascending).
    pub(crate) chat_ids_by_room: HashMap<u64, Vec<u64>>,
    pub(crate) next_chat_id: u64,
    /// Room score token links keyed by core score token id.
    pub(crate) score_links_by_token: HashMap<u64, nagoya_multiplayer::RoomScoreLink>,
    /// Playlist high-score / attempt rows keyed by (room, item, user).
    pub(crate) high_scores_by_key: HashMap<(u64, u64, i32), nagoya_multiplayer::PlaylistHighScore>,
    /// Durable room events, ordered by monotonically increasing id.
    pub(crate) room_events: Vec<nagoya_multiplayer::RoomEvent>,
    pub(crate) next_room_event_id: u64,
}

/// In-memory social state (v0.3.0). Kept separate from the account /
/// score state for readability; all of it lives behind the same mutex.
#[derive(Debug, Default)]
pub(crate) struct SocialInner {
    pub(crate) friendships: std::collections::HashSet<(i32, i32)>,
    pub(crate) blocks: std::collections::HashSet<(i32, i32)>,
    pub(crate) mutes: std::collections::HashSet<(i32, i32)>,
    pub(crate) channels_by_id: HashMap<u64, nagoya_social::SocialChannel>,
    pub(crate) channel_id_by_name: HashMap<String, u64>,
    pub(crate) next_channel_id: u64,
    pub(crate) members: HashMap<(u64, i32), nagoya_social::ChannelMembership>,
    pub(crate) messages_by_id: HashMap<u64, nagoya_social::ChatMessage>,
    /// Ordered message IDs per channel (ascending).
    pub(crate) message_ids_by_channel: HashMap<u64, Vec<u64>>,
    pub(crate) message_id_by_uuid: HashMap<(u64, i32, String), u64>,
    pub(crate) next_message_id: u64,
    pub(crate) reports_by_id: HashMap<u64, nagoya_social::Report>,
    pub(crate) next_report_id: u64,
    pub(crate) actions_by_id: HashMap<u64, nagoya_social::ModerationAction>,
    pub(crate) next_action_id: u64,
    pub(crate) silences: HashMap<i32, nagoya_social::Silence>,
    /// Persistent per-user notifications (v0.6.0).
    pub(crate) notifications_by_id: HashMap<u64, nagoya_social::Notification>,
    /// Ordered notification IDs per user (ascending).
    pub(crate) notification_ids_by_user: HashMap<i32, Vec<u64>>,
    /// Idempotency index: (recipient, key) -> notification ID (v0.7.0).
    pub(crate) notification_id_by_idempotency_key: HashMap<(i32, String), u64>,
    pub(crate) next_notification_id: u64,
}

/// The statistics bucket key: (user, ruleset, category, partition).
type StatsKey = (
    i32,
    nagoya_domain::Ruleset,
    nagoya_domain::RankingCategory,
    nagoya_domain::RankingPartition,
);

/// An in-memory adapter implementing the core and social ports.
#[derive(Debug)]
pub struct MemoryStorage {
    pub(crate) inner: Mutex<Inner>,
}

impl Default for MemoryStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryStorage {
    /// Create an empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                next_user_id: FIRST_USER_ID,
                next_session_id: 1,
                next_score_id: 1,
                next_news_id: 1,
                next_media_id: 1,
                social: SocialInner {
                    next_channel_id: 1,
                    next_message_id: 1,
                    next_report_id: 1,
                    next_action_id: 1,
                    next_notification_id: 1,
                    ..SocialInner::default()
                },
                multiplayer: MultiplayerInner {
                    next_match_result_id: 1,
                    next_chat_id: 1,
                    next_room_event_id: 1,
                    ..MultiplayerInner::default()
                },
                ..Inner::default()
            }),
        }
    }

    /// Number of stored users (diagnostics/tests).
    pub fn user_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .users_by_id
            .len()
    }

    /// Number of stored sessions (diagnostics/tests).
    pub fn session_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sessions_by_id
            .len()
    }
}

fn row_to_stored(row: &UserRow) -> StoredUser {
    StoredUser {
        user: row.user.clone(),
        credential_hash: row.credential_hash.clone(),
    }
}

#[async_trait]
impl UserRepository for MemoryStorage {
    async fn create_user(&self, new: &NewUser) -> Result<StoredUser, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = new.username.to_lowercase();
        if inner.user_id_by_name_lower.contains_key(&key) {
            return Err(StorageError::DuplicateUsername);
        }
        let id = inner.next_user_id;
        inner.next_user_id = inner
            .next_user_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("user ID space exhausted".to_owned()))?;

        let user = User {
            id: UserId::new_trusted(id),
            username: Username::new_trusted(new.username.clone()),
            credential_kind: new.credential_kind,
            privileges: ClientPrivileges::player(),
            restricted: false,
            country_code: None,
            avatar_media_id: None,
            profile_cover_media_id: None,
            created_at: new.created_at,
        };
        let row = UserRow {
            user: user.clone(),
            credential_hash: new.credential_hash.clone(),
        };
        inner.users_by_id.insert(id, row.clone());
        inner.user_id_by_name_lower.insert(key, id);
        Ok(row_to_stored(&row))
    }

    async fn find_user_by_name(&self, username: &str) -> Result<Option<StoredUser>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = username.to_lowercase();
        Ok(inner
            .user_id_by_name_lower
            .get(&key)
            .and_then(|id| inner.users_by_id.get(id))
            .map(row_to_stored))
    }

    async fn find_user_by_id(&self, id: UserId) -> Result<Option<StoredUser>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.users_by_id.get(&id.get()).map(row_to_stored))
    }

    async fn search_users(
        &self,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<User>, u64), StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let needle = query.to_lowercase();
        // Rank: 0 exact, 1 prefix, 2 substring; then username, then ID.
        let mut matches: Vec<(u8, String, i32, User)> = inner
            .users_by_id
            .values()
            .filter(|row| !row.user.restricted)
            .filter_map(|row| {
                let name = row.user.username.as_str().to_lowercase();
                let rank = if name == needle {
                    0u8
                } else if name.starts_with(&needle) {
                    1u8
                } else if name.contains(&needle) {
                    2u8
                } else {
                    return None;
                };
                Some((rank, name, row.user.id.get(), row.user.clone()))
            })
            .collect();
        matches.sort_by(|a, b| (a.0, &a.1, a.2).cmp(&(b.0, &b.1, b.2)));
        let total = matches.len() as u64;
        let users = matches
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(|(_, _, _, user)| user)
            .collect();
        Ok((users, total))
    }

    async fn update_credential(
        &self,
        user_id: UserId,
        credential_hash: &str,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(row) = inner.users_by_id.get_mut(&user_id.get()) else {
            return Ok(false);
        };
        row.credential_hash = credential_hash.to_owned();
        Ok(true)
    }

    async fn set_country(
        &self,
        user_id: UserId,
        country: Option<nagoya_domain::CountryCode>,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(row) = inner.users_by_id.get_mut(&user_id.get()) else {
            return Ok(false);
        };
        row.user.country_code = country;
        Ok(true)
    }

    async fn set_avatar_media(
        &self,
        user_id: UserId,
        media_id: Option<MediaId>,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(row) = inner.users_by_id.get_mut(&user_id.get()) else {
            return Ok(false);
        };
        row.user.avatar_media_id = media_id;
        Ok(true)
    }

    async fn set_profile_cover_media(
        &self,
        user_id: UserId,
        media_id: Option<MediaId>,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(row) = inner.users_by_id.get_mut(&user_id.get()) else {
            return Ok(false);
        };
        row.user.profile_cover_media_id = media_id;
        Ok(true)
    }
}

#[async_trait]
impl SessionRepository for MemoryStorage {
    async fn create_session(&self, new: &NewSession) -> Result<PlayerSession, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = inner.next_session_id;
        inner.next_session_id = inner
            .next_session_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("session ID space exhausted".to_owned()))?;

        let session = PlayerSession {
            id: SessionId(id),
            user_id: new.user_id,
            client_kind: new.client_kind.clone(),
            state: SessionState::Active,
            created_at: new.created_at,
            last_seen_at: new.created_at,
            expires_at: new.expires_at,
        };
        inner.sessions_by_id.insert(
            id,
            SessionRow {
                session: session.clone(),
                token_digest: new.token_digest,
                refresh_token_digest: new.refresh_token_digest,
            },
        );
        inner.session_id_by_digest.insert(new.token_digest, id);
        if let Some(refresh) = new.refresh_token_digest {
            inner.session_id_by_refresh_digest.insert(refresh, id);
        }
        Ok(session)
    }

    async fn find_session_by_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .session_id_by_digest
            .get(digest)
            .and_then(|id| inner.sessions_by_id.get(id))
            .map(|row| row.session.clone()))
    }

    async fn find_session_by_refresh_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .session_id_by_refresh_digest
            .get(digest)
            .and_then(|id| inner.sessions_by_id.get(id))
            .map(|row| row.session.clone()))
    }

    async fn rotate_session_tokens(
        &self,
        id: SessionId,
        expected_refresh_digest: Option<TokenDigest>,
        access_digest: TokenDigest,
        refresh_digest: Option<TokenDigest>,
        expires_at: Timestamp,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(row) = inner.sessions_by_id.get(&id.0) else {
            return Ok(false);
        };
        // Compare-and-swap: only rotate while the session is active and
        // the presented refresh digest still matches.
        if row.session.state != SessionState::Active
            || row.refresh_token_digest != expected_refresh_digest
        {
            return Ok(false);
        }
        let Some(mut row) = inner.sessions_by_id.remove(&id.0) else {
            return Ok(false);
        };
        inner.session_id_by_digest.remove(&row.token_digest);
        if let Some(old_refresh) = row.refresh_token_digest {
            inner.session_id_by_refresh_digest.remove(&old_refresh);
        }
        row.token_digest = access_digest;
        row.refresh_token_digest = refresh_digest;
        row.session.expires_at = expires_at;
        row.session.last_seen_at = Timestamp::now();
        inner.session_id_by_digest.insert(access_digest, id.0);
        if let Some(refresh) = refresh_digest {
            inner.session_id_by_refresh_digest.insert(refresh, id.0);
        }
        inner.sessions_by_id.insert(id.0, row);
        Ok(true)
    }

    async fn touch_session(&self, id: SessionId, at: Timestamp) -> Result<(), StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(row) = inner.sessions_by_id.get_mut(&id.0) {
            row.session.last_seen_at = at;
        }
        Ok(())
    }

    async fn set_session_state(
        &self,
        id: SessionId,
        state: SessionState,
    ) -> Result<(), StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(row) = inner.sessions_by_id.get_mut(&id.0) {
            row.session.state = state;
        }
        Ok(())
    }

    async fn delete_expired_sessions(&self, now: Timestamp) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let expired: Vec<u64> = inner
            .sessions_by_id
            .values()
            .filter(|row| row.session.expires_at <= now)
            .map(|row| row.session.id.0)
            .collect();
        let count = expired.len() as u64;
        for id in expired {
            if let Some(row) = inner.sessions_by_id.remove(&id) {
                inner.session_id_by_digest.remove(&row.token_digest);
                if let Some(refresh) = row.refresh_token_digest {
                    inner.session_id_by_refresh_digest.remove(&refresh);
                }
            }
        }
        Ok(count)
    }

    async fn list_sessions_by_user(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<PlayerSession>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut sessions: Vec<PlayerSession> = inner
            .sessions_by_id
            .values()
            .filter(|row| row.session.user_id == user_id)
            .map(|row| row.session.clone())
            .collect();
        // Newest first (by created_at, then id descending for stability).
        sessions.sort_by(|a, b| {
            b.created_at
                .unix()
                .cmp(&a.created_at.unix())
                .then(b.id.0.cmp(&a.id.0))
        });
        sessions.truncate(limit as usize);
        Ok(sessions)
    }

    async fn revoke_all_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ids: Vec<u64> = inner
            .sessions_by_id
            .values()
            .filter(|row| {
                row.session.user_id == user_id && row.session.state == SessionState::Active
            })
            .map(|row| row.session.id.0)
            .collect();
        let count = ids.len() as u64;
        for id in ids {
            if let Some(row) = inner.sessions_by_id.get_mut(&id) {
                row.session.state = SessionState::Revoked;
            }
        }
        Ok(count)
    }

    async fn find_session_by_id(
        &self,
        id: SessionId,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .sessions_by_id
            .get(&id.0)
            .map(|row| row.session.clone()))
    }

    async fn revoke_all_user_sessions_except(
        &self,
        user_id: UserId,
        keep: SessionId,
    ) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ids: Vec<u64> = inner
            .sessions_by_id
            .values()
            .filter(|row| {
                row.session.user_id == user_id
                    && row.session.state == SessionState::Active
                    && row.session.id != keep
            })
            .map(|row| row.session.id.0)
            .collect();
        let count = ids.len() as u64;
        for id in ids {
            if let Some(row) = inner.sessions_by_id.get_mut(&id) {
                row.session.state = SessionState::Revoked;
            }
        }
        Ok(count)
    }
}

#[async_trait]
impl nagoya_core::ScoreRepository for MemoryStorage {
    async fn record_submission(
        &self,
        record: &nagoya_core::ScoreRecord,
    ) -> Result<nagoya_domain::Score, nagoya_core::StorageError> {
        use nagoya_core::StorageError;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (
            record.score.user_id.get(),
            record.score.submission_key.clone(),
        );
        if inner.score_id_by_key.contains_key(&key) {
            return Err(StorageError::DuplicateSubmission);
        }
        let id = inner.next_score_id;
        inner.next_score_id += 1;
        let mut score = record.score.clone();
        score.id = nagoya_domain::ScoreId(id);
        inner.score_id_by_key.insert(key, id);
        inner.scores_by_id.insert(id, score.clone());

        // Apply the statistics update in the same critical section.
        let stats = &record.stats;
        let stats_key = (
            stats.user_id.get(),
            stats.ruleset,
            stats.category,
            stats.partition,
        );
        let entry =
            inner
                .statistics
                .entry(stats_key)
                .or_insert_with(|| nagoya_domain::PlayerStatistics {
                    user_id: stats.user_id,
                    ruleset: stats.ruleset,
                    category: stats.category,
                    partition: stats.partition,
                    play_count: 0,
                    pass_count: 0,
                    ranked_score: 0,
                    total_score: 0,
                    weighted_pp: 0.0,
                    weighted_accuracy: 0.0,
                    global_rank: None,
                    updated_at: nagoya_domain::Timestamp::now(),
                });
        entry.play_count += stats.play_count_delta;
        entry.pass_count += stats.pass_count_delta;
        entry.ranked_score += stats.ranked_score_delta;
        entry.total_score += stats.total_score_delta;
        if let Some(pp) = stats.weighted_pp {
            entry.weighted_pp = pp;
        }
        if let Some(acc) = stats.weighted_accuracy {
            entry.weighted_accuracy = acc;
        }
        entry.updated_at = nagoya_domain::Timestamp::now();
        if stats.weighted_pp.is_some() {
            // Refresh the global rank within the bucket: 1 + the number
            // of players with a higher weighted pp.
            let pp = entry.weighted_pp;
            let higher = inner
                .statistics
                .values()
                .filter(|other| {
                    other.ruleset == stats.ruleset
                        && other.category == stats.category
                        && other.partition == stats.partition
                        && other.user_id != stats.user_id
                        && other.weighted_pp > pp
                })
                .count();
            let entry = inner
                .statistics
                .get_mut(&stats_key)
                .unwrap_or_else(|| unreachable!());
            entry.global_rank = Some(higher as u32 + 1);
        }
        Ok(score)
    }

    async fn find_by_submission_key(
        &self,
        user_id: nagoya_domain::UserId,
        key: &str,
    ) -> Result<Option<nagoya_domain::Score>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .score_id_by_key
            .get(&(user_id.get(), key.to_owned()))
            .and_then(|id| inner.scores_by_id.get(id))
            .cloned())
    }

    async fn find_score(
        &self,
        id: nagoya_domain::ScoreId,
    ) -> Result<Option<nagoya_domain::Score>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.scores_by_id.get(&id.0).cloned())
    }

    async fn leaderboard(
        &self,
        query: &nagoya_ranking::LeaderboardQuery,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::Score>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::Score> = inner
            .scores_by_id
            .values()
            .filter(|score| {
                score.competitive
                    && score.beatmap_id == query.beatmap_id
                    && score.ruleset == query.ruleset
                    && score.ranking_category == query.category
                    && nagoya_domain::RankingPartition::of(&score.client_kind) == query.partition
            })
            .cloned()
            .collect();
        matches.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, query.category));
        let total = matches.len() as u64;
        let items = matches
            .into_iter()
            .skip(query.page.offset as usize)
            .take(query.page.limit as usize)
            .collect();
        Ok(nagoya_ranking::Page::of(items, total, query.page))
    }

    async fn player_best(
        &self,
        user_id: nagoya_domain::UserId,
        beatmap_id: nagoya_domain::BeatmapId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<nagoya_domain::Score>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::Score> = inner
            .scores_by_id
            .values()
            .filter(|score| {
                score.competitive
                    && score.user_id == user_id
                    && score.beatmap_id == beatmap_id
                    && score.ruleset == ruleset
                    && score.ranking_category == category
                    && nagoya_domain::RankingPartition::of(&score.client_kind) == partition
            })
            .cloned()
            .collect();
        matches.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, category));
        Ok(matches.into_iter().next())
    }

    async fn player_best_with_rank(
        &self,
        user_id: nagoya_domain::UserId,
        beatmap_id: nagoya_domain::BeatmapId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<(nagoya_domain::Score, u32)>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::Score> = inner
            .scores_by_id
            .values()
            .filter(|score| {
                score.competitive
                    && score.beatmap_id == beatmap_id
                    && score.ruleset == ruleset
                    && score.ranking_category == category
                    && nagoya_domain::RankingPartition::of(&score.client_kind) == partition
            })
            .cloned()
            .collect();
        matches.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, category));
        let found = matches
            .iter()
            .enumerate()
            .find(|(_, score)| score.user_id == user_id)
            .map(|(index, score)| (score.clone(), index as u32 + 1));
        Ok(found)
    }

    async fn player_bests(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        limit: u32,
    ) -> Result<Vec<nagoya_domain::Score>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::Score> = inner
            .scores_by_id
            .values()
            .filter(|score| {
                score.competitive
                    && score.user_id == user_id
                    && score.ruleset == ruleset
                    && score.ranking_category == category
                    && nagoya_domain::RankingPartition::of(&score.client_kind) == partition
            })
            .cloned()
            .collect();
        matches.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, category));
        Ok(matches.into_iter().take(limit as usize).collect())
    }

    async fn player_statistics(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<nagoya_domain::PlayerStatistics>, nagoya_core::StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .statistics
            .get(&(user_id.get(), ruleset, category, partition))
            .cloned())
    }

    async fn global_ranking(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, nagoya_core::StorageError>
    {
        self.global_ranking_sorted(
            ruleset,
            category,
            partition,
            nagoya_core::GlobalRankingSort::Performance,
            page,
        )
        .await
    }

    async fn global_ranking_sorted(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        sort: nagoya_core::GlobalRankingSort,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, nagoya_core::StorageError>
    {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::PlayerStatistics> = inner
            .statistics
            .values()
            .filter(|stats| {
                stats.ruleset == ruleset
                    && stats.category == category
                    && stats.partition == partition
                    && stats.weighted_pp > 0.0
            })
            .cloned()
            .collect();
        match sort {
            nagoya_core::GlobalRankingSort::Performance => matches.sort_by(|a, b| {
                b.weighted_pp
                    .partial_cmp(&a.weighted_pp)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.user_id.cmp(&b.user_id))
            }),
            nagoya_core::GlobalRankingSort::Score => matches.sort_by(|a, b| {
                b.ranked_score
                    .cmp(&a.ranked_score)
                    .then_with(|| a.user_id.cmp(&b.user_id))
            }),
        }
        let total = matches.len() as u64;
        let items = matches
            .into_iter()
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .collect();
        Ok(nagoya_ranking::Page::of(items, total, page))
    }

    async fn global_ranking_sorted_in_country(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        sort: nagoya_core::GlobalRankingSort,
        country: nagoya_domain::CountryCode,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, nagoya_core::StorageError>
    {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches: Vec<nagoya_domain::PlayerStatistics> = inner
            .statistics
            .values()
            .filter(|stats| {
                if stats.ruleset != ruleset
                    || stats.category != category
                    || stats.partition != partition
                    || stats.weighted_pp <= 0.0
                {
                    return false;
                }
                // Country filter + restricted exclusion (ADR-0008),
                // resolved against the stored user record.
                match inner.users_by_id.get(&stats.user_id.get()) {
                    Some(row) => !row.user.restricted && row.user.country_code == Some(country),
                    None => false,
                }
            })
            .cloned()
            .collect();
        match sort {
            nagoya_core::GlobalRankingSort::Performance => matches.sort_by(|a, b| {
                b.weighted_pp
                    .partial_cmp(&a.weighted_pp)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.user_id.cmp(&b.user_id))
            }),
            nagoya_core::GlobalRankingSort::Score => matches.sort_by(|a, b| {
                b.ranked_score
                    .cmp(&a.ranked_score)
                    .then_with(|| a.user_id.cmp(&b.user_id))
            }),
        }
        let total = matches.len() as u64;
        let items = matches
            .into_iter()
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .collect();
        Ok(nagoya_ranking::Page::of(items, total, page))
    }

    async fn users_with_scores(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<nagoya_domain::UserId>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut users: Vec<nagoya_domain::UserId> = inner
            .scores_by_id
            .values()
            .filter(|s| {
                s.ruleset == ruleset
                    && s.ranking_category == category
                    && nagoya_domain::RankingPartition::of(&s.client_kind) == partition
            })
            .map(|s| s.user_id)
            .collect();
        users.sort_by_key(|u| u.get());
        users.dedup();
        Ok(users)
    }

    async fn user_score_totals(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<nagoya_core::ScoreTotals, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut totals = nagoya_core::ScoreTotals::default();
        for score in inner.scores_by_id.values().filter(|s| {
            s.user_id == user_id
                && s.ruleset == ruleset
                && s.ranking_category == category
                && nagoya_domain::RankingPartition::of(&s.client_kind) == partition
        }) {
            totals.play_count += 1;
            totals.pass_count += i64::from(score.passed);
            totals.total_score += score.client_total_score;
            if score.competitive {
                totals.ranked_score += score.client_total_score;
            }
        }
        Ok(totals)
    }

    async fn player_extra_statistics(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<nagoya_core::ports::PlayerExtraStatistics, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut extra = nagoya_core::ports::PlayerExtraStatistics::default();
        for score in inner.scores_by_id.values().filter(|s| {
            s.user_id == user_id
                && s.ruleset == ruleset
                && s.ranking_category == category
                && nagoya_domain::RankingPartition::of(&s.client_kind) == partition
        }) {
            extra.grade_counts.record(score.grade);
            extra.maximum_combo =
                Some(extra.maximum_combo.unwrap_or(0).max(score.client_max_combo));
        }
        Ok(extra)
    }

    async fn country_rank(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<u32>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(user_row) = inner.users_by_id.get(&user_id.get()) else {
            return Ok(None);
        };
        if user_row.user.restricted {
            return Ok(None);
        }
        let Some(country) = user_row.user.country_code else {
            return Ok(None);
        };
        let mut entries: Vec<nagoya_domain::PlayerStatistics> = inner
            .statistics
            .values()
            .filter(|stats| {
                stats.ruleset == ruleset
                    && stats.category == category
                    && stats.partition == partition
                    && stats.weighted_pp > 0.0
            })
            .filter(|stats| {
                inner
                    .users_by_id
                    .get(&stats.user_id.get())
                    .is_some_and(|row| {
                        !row.user.restricted && row.user.country_code == Some(country)
                    })
            })
            .cloned()
            .collect();
        entries.sort_by(|a, b| {
            b.weighted_pp
                .partial_cmp(&a.weighted_pp)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.user_id.cmp(&b.user_id))
        });
        Ok(entries
            .iter()
            .position(|stats| stats.user_id == user_id)
            .map(|index| index as u32 + 1))
    }

    async fn all_player_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<nagoya_domain::PlayerStatistics>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut rows: Vec<nagoya_domain::PlayerStatistics> = inner
            .statistics
            .values()
            .filter(|stats| {
                stats.ruleset == ruleset
                    && stats.category == category
                    && stats.partition == partition
                    && stats.weighted_pp > 0.0
            })
            .cloned()
            .collect();
        rows.sort_by(|a, b| {
            b.weighted_pp
                .partial_cmp(&a.weighted_pp)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.user_id.cmp(&b.user_id))
        });
        Ok(rows)
    }

    async fn replace_bucket_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        rows: &[nagoya_domain::PlayerStatistics],
    ) -> Result<(), StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .statistics
            .retain(|key, _| !(key.1 == ruleset && key.2 == category && key.3 == partition));
        for row in rows {
            inner.statistics.insert(
                (row.user_id.get(), ruleset, category, partition),
                row.clone(),
            );
        }
        Ok(())
    }

    async fn set_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
        replay: &nagoya_domain::ReplayReference,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(score) = inner.scores_by_id.get_mut(&score_id.0) else {
            return Ok(false);
        };
        let mut reference = replay.clone();
        reference.score_id = score_id;
        score.replay = Some(reference);
        Ok(true)
    }

    async fn clear_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(score) = inner.scores_by_id.get_mut(&score_id.0) else {
            return Ok(false);
        };
        score.replay = None;
        Ok(true)
    }

    async fn user_scores(
        &self,
        query: &nagoya_core::UserScoresQuery,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::Score>, StorageError> {
        use nagoya_core::UserScoreKind;
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let in_bucket = |score: &nagoya_domain::Score| {
            score.user_id == query.user_id
                && score.ruleset == query.ruleset
                && score.ranking_category == query.category
                && nagoya_domain::RankingPartition::of(&score.client_kind) == query.partition
        };
        let matches: Vec<nagoya_domain::Score> = match query.kind {
            UserScoreKind::Best | UserScoreKind::Firsts => {
                // Best competitive score per beatmap.
                let mut best_by_beatmap: HashMap<nagoya_domain::BeatmapId, nagoya_domain::Score> =
                    HashMap::new();
                for score in inner
                    .scores_by_id
                    .values()
                    .filter(|s| in_bucket(s) && s.competitive)
                {
                    let replace = best_by_beatmap
                        .get(&score.beatmap_id)
                        .map(|current| {
                            nagoya_ranking::compare_scores(score, current, query.category)
                                == std::cmp::Ordering::Less
                        })
                        .unwrap_or(true);
                    if replace {
                        best_by_beatmap.insert(score.beatmap_id, score.clone());
                    }
                }
                let mut bests: Vec<nagoya_domain::Score> = best_by_beatmap.into_values().collect();
                if query.kind == UserScoreKind::Firsts {
                    // Keep only scores holding leaderboard position 1:
                    // no other competitive score in the bucket beats it.
                    bests.retain(|score| {
                        !inner.scores_by_id.values().any(|other| {
                            other.competitive
                                && other.beatmap_id == score.beatmap_id
                                && other.ruleset == query.ruleset
                                && other.ranking_category == query.category
                                && nagoya_domain::RankingPartition::of(&other.client_kind)
                                    == query.partition
                                && nagoya_ranking::compare_scores(other, score, query.category)
                                    == std::cmp::Ordering::Less
                        })
                    });
                }
                bests.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, query.category));
                bests
            }
            UserScoreKind::Recent => {
                let mut recent: Vec<nagoya_domain::Score> = inner
                    .scores_by_id
                    .values()
                    .filter(|s| in_bucket(s) && (query.include_fails || s.passed))
                    .cloned()
                    .collect();
                recent.sort_by(|a, b| {
                    b.submitted_at
                        .unix()
                        .cmp(&a.submitted_at.unix())
                        .then_with(|| b.id.0.cmp(&a.id.0))
                });
                recent
            }
            UserScoreKind::Pinned => {
                let mut pinned: Vec<(u32, nagoya_domain::Score)> = inner
                    .score_pins
                    .iter()
                    .filter(|((user, _), _)| *user == query.user_id.get())
                    .filter_map(|((_, score_id), order)| {
                        inner
                            .scores_by_id
                            .get(score_id)
                            .filter(|s| in_bucket(s))
                            .map(|s| (*order, s.clone()))
                    })
                    .collect();
                pinned.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.0.cmp(&b.1.id.0)));
                pinned.into_iter().map(|(_, score)| score).collect()
            }
        };
        let total = matches.len() as u64;
        let items = matches
            .into_iter()
            .skip(query.page.offset as usize)
            .take(query.page.limit as usize)
            .collect();
        Ok(nagoya_ranking::Page::of(items, total, query.page))
    }

    async fn set_score_pinned(
        &self,
        user_id: nagoya_domain::UserId,
        score_id: nagoya_domain::ScoreId,
        pinned: bool,
    ) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        // Ownership check: only the score's owner may pin it.
        let owned = inner
            .scores_by_id
            .get(&score_id.0)
            .map(|score| score.user_id == user_id)
            .unwrap_or(false);
        if !owned {
            return Ok(false);
        }
        let key = (user_id.get(), score_id.0);
        if pinned {
            if !inner.score_pins.contains_key(&key) {
                let next_order = inner
                    .score_pins
                    .iter()
                    .filter(|((user, _), _)| *user == user_id.get())
                    .map(|(_, order)| *order)
                    .max()
                    .map(|max| max + 1)
                    .unwrap_or(1);
                inner.score_pins.insert(key, next_order);
            }
        } else {
            inner.score_pins.remove(&key);
        }
        Ok(true)
    }

    async fn score_pinned(
        &self,
        user_id: nagoya_domain::UserId,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.score_pins.contains_key(&(user_id.get(), score_id.0)))
    }

    async fn score_position(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<Option<u32>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(score) = inner.scores_by_id.get(&score_id.0) else {
            return Ok(None);
        };
        if !score.competitive {
            return Ok(None);
        }
        let partition = nagoya_domain::RankingPartition::of(&score.client_kind);
        let mut board: Vec<&nagoya_domain::Score> = inner
            .scores_by_id
            .values()
            .filter(|other| {
                other.competitive
                    && other.beatmap_id == score.beatmap_id
                    && other.ruleset == score.ruleset
                    && other.ranking_category == score.ranking_category
                    && nagoya_domain::RankingPartition::of(&other.client_kind) == partition
            })
            .collect();
        board.sort_by(|a, b| nagoya_ranking::compare_scores(a, b, score.ranking_category));
        Ok(board
            .iter()
            .position(|other| other.id == score_id)
            .map(|index| index as u32 + 1))
    }
}

#[async_trait]
impl nagoya_core::FavouriteRepository for MemoryStorage {
    async fn set_favourite(
        &self,
        user_id: nagoya_domain::UserId,
        set_id: nagoya_domain::BeatmapsetId,
        favourite: bool,
    ) -> Result<(), StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (user_id.get(), set_id.get());
        if favourite {
            inner
                .favourites
                .entry(key)
                .or_insert_with(|| Timestamp::now().unix());
        } else {
            inner.favourites.remove(&key);
        }
        Ok(())
    }

    async fn is_favourite(
        &self,
        user_id: nagoya_domain::UserId,
        set_id: nagoya_domain::BeatmapsetId,
    ) -> Result<bool, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .favourites
            .contains_key(&(user_id.get(), set_id.get())))
    }

    async fn favourite_set_ids(
        &self,
        user_id: nagoya_domain::UserId,
    ) -> Result<Vec<nagoya_domain::BeatmapsetId>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<nagoya_domain::BeatmapsetId> = inner
            .favourites
            .keys()
            .filter(|(user, _)| *user == user_id.get())
            .map(|(_, set)| nagoya_domain::BeatmapsetId::new_trusted(*set))
            .collect();
        ids.sort_by_key(|id| id.get());
        Ok(ids)
    }

    async fn favourites_page(
        &self,
        user_id: nagoya_domain::UserId,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::BeatmapsetId>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries: Vec<(i64, u64)> = inner
            .favourites
            .iter()
            .filter(|((user, _), _)| *user == user_id.get())
            .map(|((_, set), created)| (*created, *set))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let total = entries.len() as u64;
        let items = entries
            .into_iter()
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .map(|(_, set)| nagoya_domain::BeatmapsetId::new_trusted(set))
            .collect();
        Ok(nagoya_ranking::Page::of(items, total, page))
    }

    async fn favourite_count(
        &self,
        set_id: nagoya_domain::BeatmapsetId,
    ) -> Result<u64, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .favourites
            .keys()
            .filter(|(_, set)| *set == set_id.get())
            .count() as u64)
    }
}

/// Bound on live pending tokens in the in-memory adapter (bounded
/// resources; the PostgreSQL adapter relies on expiry cleanup instead).
const MAX_PENDING_TOKENS: usize = 4096;

/// Generate a token id within the client's signed 64-bit range
/// (ppy/osu `APIScoreToken.ID` is a signed long; larger ids overflow
/// its Newtonsoft reader — actual-client evidence 2026-12-20).
fn random_token_id() -> u64 {
    use rand::Rng;
    rand::thread_rng().gen_range(1..=i64::MAX as u64)
}

#[async_trait]
impl ScoreTokenRepository for MemoryStorage {
    async fn create_token(&self, new: &NewScoreToken) -> Result<ScoreToken, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        // Opportunistic expiry cleanup (correctness never depends on
        // it; callers check expires_at).
        let now = new.created_at;
        let expired: Vec<u64> = inner
            .tokens_by_id
            .iter()
            .filter(|(_, t)| {
                t.state == ScoreTokenState::Pending && now.unix() >= t.expires_at.unix()
            })
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if let Some(token) = inner.tokens_by_id.get_mut(&id) {
                token.state = ScoreTokenState::Expired;
            }
        }
        // Capacity bound: evict the oldest pending tokens.
        let pending = inner
            .tokens_by_id
            .values()
            .filter(|t| t.state == ScoreTokenState::Pending)
            .count();
        if pending >= MAX_PENDING_TOKENS {
            while let Some(oldest) = inner.token_order.pop_front() {
                let evict = inner
                    .tokens_by_id
                    .get(&oldest)
                    .map(|t| t.state == ScoreTokenState::Pending)
                    .unwrap_or(false);
                if evict {
                    inner.tokens_by_id.remove(&oldest);
                    break;
                }
            }
        }
        // Bounded collision retry on the random id.
        for _ in 0..16 {
            let id = random_token_id();
            if inner.tokens_by_id.contains_key(&id) {
                continue;
            }
            let token = ScoreToken {
                id,
                user_id: new.user_id,
                beatmap_id: new.beatmap_id,
                ruleset: new.ruleset,
                state: ScoreTokenState::Pending,
                created_at: new.created_at,
                expires_at: new.expires_at,
                score_id: None,
            };
            inner.tokens_by_id.insert(id, token.clone());
            inner.token_order.push_back(id);
            return Ok(token);
        }
        Err(StorageError::Other(
            "could not allocate a unique score token id".to_owned(),
        ))
    }

    async fn find_token(&self, id: u64) -> Result<Option<ScoreToken>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.tokens_by_id.get(&id).cloned())
    }

    async fn consume_token(
        &self,
        id: u64,
        score_id: ScoreId,
    ) -> Result<TokenConsumeResult, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(token) = inner.tokens_by_id.get_mut(&id) else {
            return Ok(TokenConsumeResult::NotPending);
        };
        match token.state {
            ScoreTokenState::Pending => {
                token.state = ScoreTokenState::Consumed;
                token.score_id = Some(score_id);
                Ok(TokenConsumeResult::Consumed)
            }
            ScoreTokenState::Consumed => Ok(TokenConsumeResult::AlreadyConsumed {
                score_id: token.score_id.unwrap_or(score_id),
            }),
            ScoreTokenState::Expired => Ok(TokenConsumeResult::NotPending),
        }
    }

    async fn expire_tokens(&self, now: Timestamp) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut count = 0;
        for token in inner.tokens_by_id.values_mut() {
            if token.state == ScoreTokenState::Pending && now.unix() >= token.expires_at.unix() {
                token.state = ScoreTokenState::Expired;
                count += 1;
            }
        }
        Ok(count)
    }
}

#[async_trait]
impl nagoya_core::NewsRepository for MemoryStorage {
    async fn create_news_post(
        &self,
        new: &nagoya_core::NewNewsPost,
    ) -> Result<nagoya_core::NewsPost, StorageError> {
        self.create_news_post_with_visibility(new, true).await
    }

    async fn create_news_post_with_visibility(
        &self,
        new: &nagoya_core::NewNewsPost,
        visible: bool,
    ) -> Result<nagoya_core::NewsPost, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.news_posts.values().any(|p| p.slug == new.slug) {
            return Err(StorageError::Other(format!(
                "duplicate key value violates unique constraint \"news_posts_slug_key\" (slug {})",
                new.slug
            )));
        }
        let id = inner.next_news_id;
        inner.next_news_id = inner
            .next_news_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("news post ID space exhausted".to_owned()))?;
        let post = nagoya_core::NewsPost {
            id,
            slug: new.slug.clone(),
            title: new.title.clone(),
            body: new.body.clone(),
            author_id: new.author_id,
            published_at: new.published_at,
            updated_at: new.published_at,
            visible,
            art_media_id: None,
        };
        inner.news_posts.insert(id, post.clone());
        Ok(post)
    }

    async fn find_news_post(&self, id: u64) -> Result<Option<nagoya_core::NewsPost>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.news_posts.get(&id).cloned())
    }

    async fn save_news_post(
        &self,
        post: &nagoya_core::NewsPost,
    ) -> Result<Option<nagoya_core::NewsPost>, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner
            .news_posts
            .values()
            .any(|existing| existing.id != post.id && existing.slug == post.slug)
        {
            return Err(StorageError::Other(format!(
                "duplicate key value violates unique constraint \"news_posts_slug_key\" (slug {})",
                post.slug
            )));
        }
        if !inner.news_posts.contains_key(&post.id) {
            return Ok(None);
        }
        inner.news_posts.insert(post.id, post.clone());
        Ok(Some(post.clone()))
    }

    async fn list_visible_news(
        &self,
        published_range: Option<(i64, i64)>,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<nagoya_core::NewsPost>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut posts: Vec<nagoya_core::NewsPost> = inner
            .news_posts
            .values()
            .filter(|p| p.visible)
            .filter(|p| match published_range {
                Some((start, end)) => {
                    let at = p.published_at.unix();
                    at >= start && at < end
                }
                None => true,
            })
            .filter(|p| match before {
                Some((at, id)) => (p.published_at.unix(), p.id) < (at, id),
                None => true,
            })
            .cloned()
            .collect();
        posts.sort_by(|a, b| {
            b.published_at
                .unix()
                .cmp(&a.published_at.unix())
                .then_with(|| b.id.cmp(&a.id))
        });
        posts.truncate(limit as usize);
        Ok(posts)
    }

    async fn list_all_news(
        &self,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<nagoya_core::NewsPost>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut posts: Vec<nagoya_core::NewsPost> = inner
            .news_posts
            .values()
            .filter(|p| match before {
                Some((at, id)) => (p.published_at.unix(), p.id) < (at, id),
                None => true,
            })
            .cloned()
            .collect();
        posts.sort_by(|a, b| {
            b.published_at
                .unix()
                .cmp(&a.published_at.unix())
                .then_with(|| b.id.cmp(&a.id))
        });
        posts.truncate(limit as usize);
        Ok(posts)
    }

    async fn delete_news_post(&self, id: u64) -> Result<bool, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.news_posts.remove(&id).is_some())
    }

    async fn news_years(&self) -> Result<Vec<i64>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut years: Vec<i64> = inner
            .news_posts
            .values()
            .filter(|p| p.visible)
            .map(|p| p.published_at.year())
            .collect();
        years.sort_unstable();
        years.dedup();
        years.reverse();
        Ok(years)
    }
}

#[async_trait]
impl MediaRepository for MemoryStorage {
    async fn user_media_usage(
        &self,
        owner_id: nagoya_domain::UserId,
    ) -> Result<(u64, u64), StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut count = 0u64;
        let mut bytes = 0u64;
        for asset in inner.media_assets.values() {
            if asset.owner_id == Some(owner_id) {
                count += 1;
                bytes = bytes.saturating_add(asset.byte_size);
            }
        }
        Ok((count, bytes))
    }

    async fn total_media_usage(&self) -> Result<(u64, u64), StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let count = inner.media_assets.len() as u64;
        let bytes = inner
            .media_assets
            .values()
            .fold(0u64, |acc, asset| acc.saturating_add(asset.byte_size));
        Ok((count, bytes))
    }

    async fn list_media_usage_by_owner(
        &self,
        limit: u32,
    ) -> Result<Vec<(nagoya_domain::UserId, u64, u64)>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut by_owner: HashMap<nagoya_domain::UserId, (u64, u64)> = HashMap::new();
        for asset in inner.media_assets.values() {
            if let Some(owner) = asset.owner_id {
                let entry = by_owner.entry(owner).or_insert((0, 0));
                entry.0 += 1;
                entry.1 = entry.1.saturating_add(asset.byte_size);
            }
        }
        let mut rows: Vec<(nagoya_domain::UserId, u64, u64)> = by_owner
            .into_iter()
            .map(|(owner, (count, bytes))| (owner, count, bytes))
            .collect();
        rows.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        rows.truncate(limit as usize);
        Ok(rows)
    }

    async fn create_media_asset(&self, new: &NewMediaAsset) -> Result<MediaAsset, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = inner.next_media_id;
        inner.next_media_id = id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("media ID space exhausted".to_owned()))?;
        let asset = MediaAsset {
            id: MediaId(id),
            owner_id: new.owner_id,
            kind: new.kind,
            format: new.format,
            width: new.width,
            height: new.height,
            byte_size: new.byte_size,
            sha256: new.sha256.clone(),
            created_at: new.created_at,
            updated_at: new.updated_at,
        };
        inner.media_assets.insert(id, asset.clone());
        Ok(asset)
    }

    async fn find_media_asset(&self, id: MediaId) -> Result<Option<MediaAsset>, StorageError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .media_assets
            .get(&id.0)
            .cloned())
    }

    async fn delete_media_asset(&self, id: MediaId) -> Result<bool, StorageError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .media_assets
            .remove(&id.0)
            .is_some())
    }

    async fn media_reference_count(&self, id: MediaId) -> Result<u64, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut count = 0u64;
        count += inner
            .users_by_id
            .values()
            .filter(|row| {
                row.user.avatar_media_id == Some(id) || row.user.profile_cover_media_id == Some(id)
            })
            .count() as u64;
        count += inner
            .beatmap_covers
            .values()
            .filter(|media| **media == id)
            .count() as u64;
        count += inner
            .news_posts
            .values()
            .filter(|post| post.art_media_id == Some(id))
            .count() as u64;
        Ok(count)
    }

    async fn list_unreferenced_media(
        &self,
        older_than: Timestamp,
        limit: u32,
    ) -> Result<Vec<MediaAsset>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let referenced = |id: MediaId| {
            inner.users_by_id.values().any(|row| {
                row.user.avatar_media_id == Some(id) || row.user.profile_cover_media_id == Some(id)
            }) || inner.beatmap_covers.values().any(|media| *media == id)
                || inner
                    .news_posts
                    .values()
                    .any(|post| post.art_media_id == Some(id))
        };
        let mut assets: Vec<MediaAsset> = inner
            .media_assets
            .values()
            .filter(|asset| asset.created_at.unix() <= older_than.unix() && !referenced(asset.id))
            .cloned()
            .collect();
        assets.sort_by_key(|asset| (asset.created_at.unix(), asset.id.0));
        assets.truncate(limit as usize);
        Ok(assets)
    }

    async fn get_beatmap_cover(&self, beatmapset_id: u64) -> Result<Option<MediaId>, StorageError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .beatmap_covers
            .get(&beatmapset_id)
            .copied())
    }

    async fn get_beatmap_covers(
        &self,
        beatmapset_ids: &[u64],
    ) -> Result<HashMap<u64, MediaId>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(beatmapset_ids
            .iter()
            .filter_map(|id| inner.beatmap_covers.get(id).map(|media| (*id, *media)))
            .collect())
    }

    async fn set_beatmap_cover(
        &self,
        beatmapset_id: u64,
        media_id: MediaId,
        _updated_at: Timestamp,
    ) -> Result<Option<MediaId>, StorageError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .beatmap_covers
            .insert(beatmapset_id, media_id))
    }

    async fn remove_beatmap_cover(
        &self,
        beatmapset_id: u64,
    ) -> Result<Option<MediaId>, StorageError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .beatmap_covers
            .remove(&beatmapset_id))
    }
}

#[async_trait]
impl RankHistoryRepository for MemoryStorage {
    async fn record_rank_history(&self, points: &[RankHistoryPoint]) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut inserted = 0u64;
        for point in points {
            let exists = inner.rank_history.iter().any(|existing| {
                existing.user_id == point.user_id
                    && existing.ruleset == point.ruleset
                    && existing.category == point.category
                    && existing.partition == point.partition
                    && existing.recorded_at == point.recorded_at
            });
            if !exists {
                inner.rank_history.push(point.clone());
                inserted += 1;
            }
        }
        inner
            .rank_history
            .sort_by_key(|point| point.recorded_at.unix());
        Ok(inserted)
    }

    async fn list_rank_history(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<RankHistoryPoint>, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut rows: Vec<RankHistoryPoint> = inner
            .rank_history
            .iter()
            .filter(|point| {
                point.user_id == user_id
                    && point.ruleset == ruleset
                    && point.category == category
                    && point.partition == partition
                    && since.is_none_or(|at| point.recorded_at.unix() >= at)
            })
            .cloned()
            .collect();
        rows.sort_by_key(|b| std::cmp::Reverse(b.recorded_at.unix()));
        rows.truncate(limit as usize);
        Ok(rows)
    }

    async fn prune_rank_history(&self, before: Timestamp) -> Result<u64, StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let total = inner.rank_history.len();
        inner
            .rank_history
            .retain(|point| point.recorded_at.unix() >= before.unix());
        Ok((total - inner.rank_history.len()) as u64)
    }
}

#[async_trait]
impl nagoya_core::PreferenceRepository for MemoryStorage {
    async fn get_preferences(
        &self,
        user_id: nagoya_domain::UserId,
    ) -> Result<nagoya_domain::UserPreferences, StorageError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .preferences
            .get(&user_id.get())
            .copied()
            .unwrap_or_default())
    }

    async fn set_preferences(
        &self,
        user_id: nagoya_domain::UserId,
        preferences: &nagoya_domain::UserPreferences,
        _updated_at: Timestamp,
    ) -> Result<(), StorageError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.preferences.insert(user_id.get(), *preferences);
        Ok(())
    }
}
