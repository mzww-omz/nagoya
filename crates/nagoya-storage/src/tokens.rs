//! PostgreSQL implementation of the score token repository port
//! (`nagoya_core::ScoreTokenRepository`), feature `postgres` (v0.4.1).
//!
//! Pending tokens persist across process restarts, so a client retry
//! after a restart can still submit. Consumption is an atomic
//! compare-and-swap (`UPDATE ... WHERE state = 'pending'`): exactly one
//! concurrent submission wins; losers observe the consuming score and
//! return it (idempotent retry). The scores (user_id, submission_key)
//! unique index remains the final idempotency guard.

use async_trait::async_trait;
use nagoya_core::ports::{
    NewScoreToken, ScoreToken, ScoreTokenRepository, ScoreTokenState, StorageError,
    TokenConsumeResult,
};
use nagoya_domain::{BeatmapId, Ruleset, ScoreId, Timestamp, UserId};
use sqlx::Row;

use crate::postgres::PostgresStorage;

/// Generate a token id within the client's signed 64-bit range
/// (ppy/osu `APIScoreToken.ID` is a signed long; larger ids overflow
/// its Newtonsoft reader — actual-client evidence 2026-12-20).
fn random_token_id() -> u64 {
    use rand::Rng;
    rand::thread_rng().gen_range(1..=i64::MAX as u64)
}

fn map_token_row(row: &sqlx::postgres::PgRow) -> Result<ScoreToken, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid score token row: {msg}"));
    let id: i64 = row
        .try_get("id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let user_id: i32 = row
        .try_get("user_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let beatmap_id: i64 = row
        .try_get("beatmap_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let ruleset_str: String = row
        .try_get("ruleset")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let state_str: String = row
        .try_get("state")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let score_id: Option<i64> = row
        .try_get("score_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    Ok(ScoreToken {
        id: id as u64,
        user_id: UserId::new_trusted(user_id),
        beatmap_id: BeatmapId::new_trusted(beatmap_id as u64),
        ruleset: Ruleset::from_lazer_short_name(&ruleset_str)
            .ok_or_else(|| invalid(format!("ruleset {ruleset_str}")))?,
        state: ScoreTokenState::parse(&state_str)
            .ok_or_else(|| invalid(format!("state {state_str}")))?,
        created_at: Timestamp::from_unix(
            row.try_get("created_at")
                .map_err(|e| StorageError::Other(e.to_string()))?,
        ),
        expires_at: Timestamp::from_unix(
            row.try_get("expires_at")
                .map_err(|e| StorageError::Other(e.to_string()))?,
        ),
        score_id: score_id.map(|id| ScoreId(id as u64)),
    })
}

#[async_trait]
impl ScoreTokenRepository for PostgresStorage {
    async fn create_token(&self, new: &NewScoreToken) -> Result<ScoreToken, StorageError> {
        // Opportunistic expiry cleanup on creation (bounded write
        // amplification: one UPDATE per token created). Correctness
        // never depends on it — callers check expires_at.
        sqlx::query(
            "UPDATE score_tokens SET state = 'expired'
             WHERE state = 'pending' AND expires_at <= $1",
        )
        .bind(new.created_at.unix())
        .execute(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;

        // Bounded collision retry on the random id (unique PK).
        for _ in 0..16 {
            let id = random_token_id();
            let inserted = sqlx::query(
                "INSERT INTO score_tokens
                     (id, user_id, beatmap_id, ruleset, state, created_at, expires_at, score_id)
                 VALUES ($1,$2,$3,$4,'pending',$5,$6,NULL)
                 ON CONFLICT (id) DO NOTHING
                 RETURNING id",
            )
            .bind(id as i64)
            .bind(new.user_id.get())
            .bind(new.beatmap_id.get() as i64)
            .bind(new.ruleset.lazer_short_name())
            .bind(new.created_at.unix())
            .bind(new.expires_at.unix())
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
            if inserted.is_some() {
                return self
                    .find_token(id)
                    .await?
                    .ok_or_else(|| StorageError::Other("token vanished after insert".to_owned()));
            }
        }
        Err(StorageError::Other(
            "could not allocate a unique score token id".to_owned(),
        ))
    }

    async fn find_token(&self, id: u64) -> Result<Option<ScoreToken>, StorageError> {
        let row = sqlx::query("SELECT * FROM score_tokens WHERE id = $1")
            .bind(id as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref().map(map_token_row).transpose()
    }

    async fn consume_token(
        &self,
        id: u64,
        score_id: ScoreId,
    ) -> Result<TokenConsumeResult, StorageError> {
        // Atomic compare-and-swap: only a pending token transitions.
        let row = sqlx::query(
            "UPDATE score_tokens SET state = 'consumed', score_id = $2
             WHERE id = $1 AND state = 'pending'
             RETURNING id",
        )
        .bind(id as i64)
        .bind(score_id.0 as i64)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        if row.is_some() {
            return Ok(TokenConsumeResult::Consumed);
        }
        // Lost the race or the token is not pending: read the current
        // state to distinguish an already-consumed token (concurrent
        // retry) from an unknown/expired one.
        match self.find_token(id).await? {
            Some(token) => match token.state {
                ScoreTokenState::Consumed => Ok(TokenConsumeResult::AlreadyConsumed {
                    score_id: token.score_id.unwrap_or(score_id),
                }),
                _ => Ok(TokenConsumeResult::NotPending),
            },
            None => Ok(TokenConsumeResult::NotPending),
        }
    }

    async fn expire_tokens(&self, now: Timestamp) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "UPDATE score_tokens SET state = 'expired'
             WHERE state = 'pending' AND expires_at <= $1",
        )
        .bind(now.unix())
        .execute(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected())
    }
}
