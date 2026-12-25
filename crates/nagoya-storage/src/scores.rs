//! PostgreSQL implementation of the score repository port
//! (`nagoya_core::ScoreRepository`), feature `postgres`.

use async_trait::async_trait;
use nagoya_core::ports::{ScoreRecord, ScoreRepository, StorageError};
use nagoya_domain::{
    AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, LazerJudgementStats, ModConfiguration,
    PerformanceAttributes, PlayerStatistics, RankingCategory, RankingPartition, ReplayFormat,
    ReplayReference, Ruleset, Score, ScoreId, Timestamp, UnrankedReason, UserId,
};
use nagoya_ranking::{LeaderboardQuery, Page, PageRequest};
use sqlx::Row;

use crate::postgres::PostgresStorage;

/// Serialize mods for storage.
fn mods_to_storage(mods: &ModConfiguration) -> String {
    match mods {
        ModConfiguration::Stable { legacy_bits } => format!("stable:{legacy_bits:#x}"),
        ModConfiguration::Lazer { acronyms } => format!("lazer:{}", acronyms.join(",")),
    }
}

/// Parse stored mods back into the domain representation.
fn mods_from_storage(s: &str) -> Option<ModConfiguration> {
    if let Some(bits) = s.strip_prefix("stable:") {
        let bits = u32::from_str_radix(bits.strip_prefix("0x")?, 16).ok()?;
        Some(ModConfiguration::Stable { legacy_bits: bits })
    } else {
        let acronyms = s.strip_prefix("lazer:")?;
        Some(ModConfiguration::Lazer {
            acronyms: if acronyms.is_empty() {
                Vec::new()
            } else {
                acronyms.split(',').map(str::to_owned).collect()
            },
        })
    }
}

fn client_kind_to_storage(kind: &ClientKind) -> (&'static str, &str) {
    match kind {
        ClientKind::Stable { version } => ("stable", version.as_str()),
        ClientKind::Lazer { version } => ("lazer", version.as_str()),
    }
}

fn client_kind_from_storage(kind: &str, version: String) -> Option<ClientKind> {
    match kind {
        "stable" => Some(ClientKind::Stable { version }),
        "lazer" => Some(ClientKind::Lazer { version }),
        _ => None,
    }
}

fn grade_to_storage(grade: Grade) -> &'static str {
    grade.as_stable_str()
}

/// Read a non-negative INTEGER column as u32.
fn read_u32(row: &sqlx::postgres::PgRow, column: &str) -> Result<u32, StorageError> {
    let value: i32 = row
        .try_get(column)
        .map_err(|e| StorageError::Other(e.to_string()))?;
    u32::try_from(value)
        .map_err(|_| StorageError::Other(format!("invalid score row: negative {column}")))
}

/// The deterministic total-order clause for a ranking category
/// (mirrors `nagoya_ranking::compare_scores`; ADR-0007: Relax and
/// Autopilot never use the Vanilla pp formula).
fn score_order_clause(category: RankingCategory) -> &'static str {
    match category {
        RankingCategory::Vanilla => {
            "pp DESC NULLS LAST, total_score DESC, accuracy_percent DESC, submitted_at ASC, id ASC"
        }
        RankingCategory::Relax | RankingCategory::Autopilot => {
            "total_score DESC, accuracy_percent DESC, submitted_at ASC, id ASC"
        }
    }
}

fn map_score_row(row: &sqlx::postgres::PgRow) -> Result<Score, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid score row: {msg}"));
    let id: i64 = row
        .try_get("id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let user_id: i32 = row
        .try_get("user_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let beatmap_id: i64 = row
        .try_get("beatmap_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let submission_key: String = row
        .try_get("submission_key")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let ruleset_str: String = row
        .try_get("ruleset")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let mods_repr: String = row
        .try_get("mods_repr")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let category_str: String = row
        .try_get("category")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let client_kind_str: String = row
        .try_get("client_kind")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let client_version: String = row
        .try_get("client_version")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let grade_str: String = row
        .try_get("grade")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let accuracy_source_str: String = row
        .try_get("accuracy_source")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let unranked_reason_str: Option<String> = row
        .try_get("unranked_reason")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let replay_format_str: Option<String> = row
        .try_get("replay_format")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let replay_key: Option<String> = row
        .try_get("replay_key")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let replay_md5: Option<String> = row
        .try_get("replay_md5")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let statistics_json: Option<String> = row
        .try_get("statistics_json")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let maximum_statistics_json: Option<String> = row
        .try_get("maximum_statistics_json")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let statistics_complete: Option<bool> = row
        .try_get("statistics_complete")
        .map_err(|e| StorageError::Other(e.to_string()))?;

    let ruleset = Ruleset::from_lazer_short_name(&ruleset_str)
        .ok_or_else(|| invalid(format!("ruleset {ruleset_str}")))?;
    let mods = mods_from_storage(&mods_repr).ok_or_else(|| invalid(format!("mods {mods_repr}")))?;
    let category = RankingCategory::parse(&category_str)
        .ok_or_else(|| invalid(format!("category {category_str}")))?;
    let client_kind = client_kind_from_storage(&client_kind_str, client_version)
        .ok_or_else(|| invalid(format!("client_kind {client_kind_str}")))?;
    let grade =
        Grade::parse_stable(&grade_str).ok_or_else(|| invalid(format!("grade {grade_str}")))?;
    let accuracy_source = AccuracySource::parse(&accuracy_source_str)
        .ok_or_else(|| invalid(format!("accuracy_source {accuracy_source_str}")))?;
    let unranked_reason = unranked_reason_str
        .map(|s| UnrankedReason::parse(&s).ok_or_else(|| invalid(format!("unranked_reason {s}"))))
        .transpose()?;

    let pp: Option<f64> = row
        .try_get("pp")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let algorithm_version: Option<String> = row
        .try_get("algorithm_version")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let inputs_digest: Option<String> = row
        .try_get("inputs_digest")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let performance = match (pp, algorithm_version, inputs_digest) {
        (Some(pp), Some(version), Some(digest)) => Some(PerformanceAttributes {
            pp,
            algorithm_version: version,
            inputs_digest: digest,
        }),
        (None, None, None) => None,
        _ => return Err(invalid("partial performance columns".to_owned())),
    };

    let replay = match (replay_format_str, replay_key, replay_md5) {
        (Some(format), Some(key), Some(md5)) => {
            let format = match format.as_str() {
                "stable_osr" => ReplayFormat::StableOsr,
                "lazer_json" => ReplayFormat::LazerJson,
                other => return Err(invalid(format!("replay_format {other}"))),
            };
            Some(ReplayReference {
                score_id: ScoreId(id as u64),
                format,
                storage_key: key,
                md5,
            })
        }
        (None, None, None) => None,
        _ => return Err(invalid("partial replay columns".to_owned())),
    };

    // Full lazer judgement statistics (migration 0008). All three
    // columns are set together or all NULL; a statistics payload that
    // does not parse is treated as absent evidence (never guessed).
    let judgement_stats = match (
        statistics_json,
        maximum_statistics_json,
        statistics_complete,
    ) {
        (Some(stats), Some(max), Some(complete)) => {
            match (
                nagoya_domain::JudgementStatistics::from_json(&stats),
                nagoya_domain::JudgementStatistics::from_json(&max),
            ) {
                (Some(statistics), Some(maximum_statistics)) => Some(LazerJudgementStats {
                    statistics,
                    maximum_statistics,
                    complete,
                }),
                _ => None,
            }
        }
        (None, None, None) => None,
        _ => return Err(invalid("partial judgement statistics columns".to_owned())),
    };

    Ok(Score {
        id: ScoreId(id as u64),
        user_id: UserId::new_trusted(user_id),
        beatmap_id: BeatmapId::new_trusted(beatmap_id as u64),
        ruleset,
        mods,
        ranking_category: category,
        client_kind,
        submission_key,
        counts: HitCounts {
            n300: read_u32(row, "n300")?,
            n100: read_u32(row, "n100")?,
            n50: read_u32(row, "n50")?,
            n_geki: read_u32(row, "n_geki")?,
            n_katu: read_u32(row, "n_katu")?,
            n_miss: read_u32(row, "n_miss")?,
        },
        judgement_stats,
        grade,
        passed: row
            .try_get("passed")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        perfect: row
            .try_get("perfect")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        client_total_score: row
            .try_get("total_score")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        client_accuracy: row
            .try_get("client_accuracy")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        client_max_combo: read_u32(row, "max_combo")?,
        accuracy_percent: row
            .try_get("accuracy_percent")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        accuracy_source,
        competitive: row
            .try_get("competitive")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        unranked_reason,
        performance,
        replay,
        submitted_at: Timestamp::from_unix(
            row.try_get("submitted_at")
                .map_err(|e| StorageError::Other(e.to_string()))?,
        ),
    })
}

fn map_stats_row(row: &sqlx::postgres::PgRow) -> Result<PlayerStatistics, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid statistics row: {msg}"));
    let user_id: i32 = row
        .try_get("user_id")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let ruleset_str: String = row
        .try_get("ruleset")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let category_str: String = row
        .try_get("category")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    let partition_str: String = row
        .try_get("partition")
        .map_err(|e| StorageError::Other(e.to_string()))?;
    Ok(PlayerStatistics {
        user_id: UserId::new_trusted(user_id),
        ruleset: Ruleset::from_lazer_short_name(&ruleset_str)
            .ok_or_else(|| invalid(format!("ruleset {ruleset_str}")))?,
        category: RankingCategory::parse(&category_str)
            .ok_or_else(|| invalid(format!("category {category_str}")))?,
        partition: RankingPartition::parse(&partition_str)
            .ok_or_else(|| invalid(format!("partition {partition_str}")))?,
        play_count: row
            .try_get("play_count")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        pass_count: row
            .try_get("pass_count")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        ranked_score: row
            .try_get("ranked_score")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        total_score: row
            .try_get("total_score")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        weighted_pp: row
            .try_get("weighted_pp")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        weighted_accuracy: row
            .try_get("weighted_accuracy")
            .map_err(|e| StorageError::Other(e.to_string()))?,
        global_rank: row
            .try_get::<Option<i32>, _>("global_rank")
            .map_err(|e| StorageError::Other(e.to_string()))?
            .map(|r| r as u32),
        updated_at: Timestamp::from_unix(
            row.try_get("updated_at")
                .map_err(|e| StorageError::Other(e.to_string()))?,
        ),
    })
}

/// True when the error is a unique-constraint violation.
fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505")
    )
}

#[async_trait]
impl ScoreRepository for PostgresStorage {
    async fn record_submission(&self, record: &ScoreRecord) -> Result<Score, StorageError> {
        let score = &record.score;
        let stats = &record.stats;
        let mut tx = self
            .pool()
            .begin()
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;

        let (kind, version) = client_kind_to_storage(&score.client_kind);
        let (replay_format, replay_key, replay_md5) = match &score.replay {
            Some(replay) => (
                Some(
                    match replay.format {
                        ReplayFormat::StableOsr => "stable_osr",
                        ReplayFormat::LazerJson => "lazer_json",
                    }
                    .to_owned(),
                ),
                Some(replay.storage_key.clone()),
                Some(replay.md5.clone()),
            ),
            None => (None, None, None),
        };
        let perf = score.performance.as_ref();
        let (statistics_json, maximum_statistics_json, statistics_complete) =
            match &score.judgement_stats {
                Some(stats) => (
                    Some(stats.statistics.to_json()),
                    Some(stats.maximum_statistics.to_json()),
                    Some(stats.complete),
                ),
                None => (None, None, None),
            };
        let insert = sqlx::query(
            "INSERT INTO scores
                 (user_id, beatmap_id, submission_key, ruleset, mods_repr, category,
                  client_kind, client_version, n300, n100, n50, n_geki, n_katu, n_miss,
                  grade, passed, perfect, total_score, max_combo, client_accuracy,
                  accuracy_percent, accuracy_source, competitive, unranked_reason,
                  pp, algorithm_version, inputs_digest,
                  replay_format, replay_key, replay_md5, submitted_at,
                  statistics_json, maximum_statistics_json, statistics_complete)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,
                     $21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32,$33,$34)
             RETURNING id",
        )
        .bind(score.user_id.get())
        .bind(score.beatmap_id.get() as i64)
        .bind(&score.submission_key)
        .bind(score.ruleset.lazer_short_name())
        .bind(mods_to_storage(&score.mods))
        .bind(score.ranking_category.as_str())
        .bind(kind)
        .bind(version)
        .bind(score.counts.n300 as i32)
        .bind(score.counts.n100 as i32)
        .bind(score.counts.n50 as i32)
        .bind(score.counts.n_geki as i32)
        .bind(score.counts.n_katu as i32)
        .bind(score.counts.n_miss as i32)
        .bind(grade_to_storage(score.grade))
        .bind(score.passed)
        .bind(score.perfect)
        .bind(score.client_total_score)
        .bind(score.client_max_combo as i32)
        .bind(score.client_accuracy)
        .bind(score.accuracy_percent)
        .bind(score.accuracy_source.as_str())
        .bind(score.competitive)
        .bind(score.unranked_reason.map(|r| r.as_str()))
        .bind(perf.map(|p| p.pp))
        .bind(perf.map(|p| p.algorithm_version.as_str()))
        .bind(perf.map(|p| p.inputs_digest.as_str()))
        .bind(replay_format)
        .bind(replay_key)
        .bind(replay_md5)
        .bind(score.submitted_at.unix())
        .bind(statistics_json)
        .bind(maximum_statistics_json)
        .bind(statistics_complete)
        .fetch_one(&mut *tx)
        .await;

        let row = match insert {
            Ok(row) => row,
            Err(err) if is_unique_violation(&err) => {
                return Err(StorageError::DuplicateSubmission);
            }
            Err(err) => return Err(StorageError::Other(err.to_string())),
        };
        let id: i64 = row
            .try_get("id")
            .map_err(|e| StorageError::Other(e.to_string()))?;

        // Statistics upsert in the same transaction: counters accumulate,
        // weighted totals are replaced when provided.
        sqlx::query(
            "INSERT INTO player_statistics
                 (user_id, ruleset, category, partition, play_count, pass_count,
                  ranked_score, total_score, weighted_pp, weighted_accuracy, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,COALESCE($9,0),COALESCE($10,0),$11)
             ON CONFLICT (user_id, ruleset, category, partition) DO UPDATE SET
                  play_count = player_statistics.play_count + EXCLUDED.play_count,
                  pass_count = player_statistics.pass_count + EXCLUDED.pass_count,
                  ranked_score = player_statistics.ranked_score + EXCLUDED.ranked_score,
                  total_score = player_statistics.total_score + EXCLUDED.total_score,
                  weighted_pp = COALESCE(EXCLUDED.weighted_pp, player_statistics.weighted_pp),
                  weighted_accuracy = COALESCE(EXCLUDED.weighted_accuracy, player_statistics.weighted_accuracy),
                  updated_at = EXCLUDED.updated_at",
        )
        .bind(stats.user_id.get())
        .bind(stats.ruleset.lazer_short_name())
        .bind(stats.category.as_str())
        .bind(stats.partition.as_str())
        .bind(stats.play_count_delta)
        .bind(stats.pass_count_delta)
        .bind(stats.ranked_score_delta)
        .bind(stats.total_score_delta)
        .bind(stats.weighted_pp)
        .bind(stats.weighted_accuracy)
        .bind(Timestamp::now().unix())
        .execute(&mut *tx)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;

        // Refresh the global rank within the bucket when weighted totals
        // were recomputed: 1 + players with a higher weighted pp.
        if let Some(pp) = stats.weighted_pp {
            sqlx::query(
                "UPDATE player_statistics SET global_rank = 1 + (
                     SELECT COUNT(*) FROM player_statistics
                     WHERE ruleset = $2 AND category = $3 AND partition = $4
                       AND weighted_pp > $5 AND user_id <> $1
                 )
                 WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND partition = $4",
            )
            .bind(stats.user_id.get())
            .bind(stats.ruleset.lazer_short_name())
            .bind(stats.category.as_str())
            .bind(stats.partition.as_str())
            .bind(pp)
            .execute(&mut *tx)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;

        let mut stored = score.clone();
        stored.id = ScoreId(id as u64);
        if let Some(replay) = stored.replay.as_mut() {
            replay.score_id = stored.id;
        }
        Ok(stored)
    }

    async fn find_by_submission_key(
        &self,
        user_id: UserId,
        key: &str,
    ) -> Result<Option<Score>, StorageError> {
        let row = sqlx::query("SELECT * FROM scores WHERE user_id = $1 AND submission_key = $2")
            .bind(user_id.get())
            .bind(key)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref().map(map_score_row).transpose()
    }

    async fn find_score(&self, id: ScoreId) -> Result<Option<Score>, StorageError> {
        let row = sqlx::query("SELECT * FROM scores WHERE id = $1")
            .bind(id.0 as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref().map(map_score_row).transpose()
    }

    async fn leaderboard(&self, query: &LeaderboardQuery) -> Result<Page<Score>, StorageError> {
        let category = query.category.as_str();
        let partition = query.partition.as_str();
        // Category-specific ordering (ADR-0007): Vanilla ranks by
        // server-computed pp; Relax/Autopilot have no pp model and rank
        // by total score. Mirrors nagoya_ranking::compare_scores.
        let order = score_order_clause(query.category);
        let sql = format!(
            "SELECT * FROM scores
             WHERE beatmap_id = $1 AND ruleset = $2 AND category = $3 AND competitive = TRUE
               AND client_kind = $4
             ORDER BY {order}
             LIMIT $5 OFFSET $6"
        );
        let rows = sqlx::query(&sql)
            .bind(query.beatmap_id.get() as i64)
            .bind(query.ruleset.lazer_short_name())
            .bind(category)
            .bind(partition)
            .bind(i64::from(query.page.limit))
            .bind(i64::from(query.page.offset))
            .fetch_all(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 = sqlx::query(
            "SELECT COUNT(*) AS n FROM scores
             WHERE beatmap_id = $1 AND ruleset = $2 AND category = $3 AND competitive = TRUE
               AND client_kind = $4",
        )
        .bind(query.beatmap_id.get() as i64)
        .bind(query.ruleset.lazer_short_name())
        .bind(category)
        .bind(partition)
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("n")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let items = rows
            .iter()
            .map(map_score_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page::of(items, total as u64, query.page))
    }

    async fn player_best(
        &self,
        user_id: UserId,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<Score>, StorageError> {
        let order = score_order_clause(category);
        let sql = format!(
            "SELECT * FROM scores
             WHERE user_id = $1 AND beatmap_id = $2 AND ruleset = $3 AND category = $4
               AND client_kind = $5 AND competitive = TRUE
             ORDER BY {order}
             LIMIT 1"
        );
        let row = sqlx::query(&sql)
            .bind(user_id.get())
            .bind(beatmap_id.get() as i64)
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref().map(map_score_row).transpose()
    }

    async fn player_best_with_rank(
        &self,
        user_id: UserId,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<(Score, u32)>, StorageError> {
        let order = score_order_clause(category);
        let sql = format!(
            "SELECT * FROM (
                SELECT scores.*,
                       ROW_NUMBER() OVER (ORDER BY {order}) AS leaderboard_position
                FROM scores
                WHERE beatmap_id = $1 AND ruleset = $2 AND category = $3
                  AND competitive = TRUE AND client_kind = $4
             ) ranked
             WHERE user_id = $5
             ORDER BY leaderboard_position ASC
             LIMIT 1"
        );
        let row = sqlx::query(&sql)
            .bind(beatmap_id.get() as i64)
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .bind(user_id.get())
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let Some(row) = row else {
            return Ok(None);
        };
        let position: i64 = row
            .try_get("leaderboard_position")
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let position = u32::try_from(position)
            .map_err(|_| StorageError::Other("invalid leaderboard position".to_owned()))?;
        Ok(Some((map_score_row(&row)?, position)))
    }

    async fn player_bests(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        limit: u32,
    ) -> Result<Vec<Score>, StorageError> {
        let order = score_order_clause(category);
        let sql = format!(
            "SELECT * FROM scores
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4
               AND competitive = TRUE
             ORDER BY {order}
             LIMIT $5"
        );
        let rows = sqlx::query(&sql)
            .bind(user_id.get())
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .bind(i64::from(limit))
            .fetch_all(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        rows.iter().map(map_score_row).collect()
    }

    async fn player_statistics(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<PlayerStatistics>, StorageError> {
        let row = sqlx::query(
            "SELECT * FROM player_statistics
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND partition = $4",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref().map(map_stats_row).transpose()
    }

    async fn global_ranking(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, StorageError> {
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
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        sort: nagoya_core::GlobalRankingSort,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, StorageError> {
        // Both sorts consider players with a weighted pp total,
        // mirroring osu-web's `rank_score > 0` filter
        // (RankingController@index, global case).
        let order = match sort {
            nagoya_core::GlobalRankingSort::Performance => "weighted_pp DESC, user_id ASC",
            nagoya_core::GlobalRankingSort::Score => "ranked_score DESC, user_id ASC",
        };
        let sql = format!(
            "SELECT * FROM player_statistics
             WHERE ruleset = $1 AND category = $2 AND partition = $3 AND weighted_pp > 0
             ORDER BY {order}
             LIMIT $4 OFFSET $5"
        );
        let rows = sqlx::query(&sql)
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .bind(i64::from(page.limit))
            .bind(i64::from(page.offset))
            .fetch_all(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 = sqlx::query(
            "SELECT COUNT(*) AS n FROM player_statistics
             WHERE ruleset = $1 AND category = $2 AND partition = $3 AND weighted_pp > 0",
        )
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("n")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let items = rows
            .iter()
            .map(map_stats_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page::of(items, total as u64, page))
    }

    async fn global_ranking_sorted_in_country(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        sort: nagoya_core::GlobalRankingSort,
        country: nagoya_domain::CountryCode,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, StorageError> {
        // v0.9.1: the country filter is pushed into the query (join
        // against the stored user record) so pagination, totals and
        // positions are computed within the filtered set. Restricted
        // users are excluded (ADR-0008). Both sorts consider players
        // with a weighted pp total, mirroring the unfiltered query.
        let order = match sort {
            nagoya_core::GlobalRankingSort::Performance => "ps.weighted_pp DESC, ps.user_id ASC",
            nagoya_core::GlobalRankingSort::Score => "ps.ranked_score DESC, ps.user_id ASC",
        };
        let sql = format!(
            "SELECT ps.* FROM player_statistics ps
             JOIN users u ON u.id = ps.user_id
             WHERE ps.ruleset = $1 AND ps.category = $2 AND ps.partition = $3
               AND ps.weighted_pp > 0
               AND u.country_code = $4 AND NOT u.restricted
             ORDER BY {order}
             LIMIT $5 OFFSET $6"
        );
        let rows = sqlx::query(&sql)
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .bind(country.as_str())
            .bind(i64::from(page.limit))
            .bind(i64::from(page.offset))
            .fetch_all(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 = sqlx::query(
            "SELECT COUNT(*) AS n FROM player_statistics ps
             JOIN users u ON u.id = ps.user_id
             WHERE ps.ruleset = $1 AND ps.category = $2 AND ps.partition = $3
               AND ps.weighted_pp > 0
               AND u.country_code = $4 AND NOT u.restricted",
        )
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .bind(country.as_str())
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("n")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let items = rows
            .iter()
            .map(map_stats_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page::of(items, total as u64, page))
    }

    async fn users_with_scores(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<nagoya_domain::UserId>, StorageError> {
        let rows = sqlx::query(
            "SELECT DISTINCT user_id FROM scores
             WHERE ruleset = $1 AND category = $2 AND client_kind = $3
             ORDER BY user_id",
        )
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(rows
            .iter()
            .map(|row| {
                row.try_get::<i32, _>("user_id")
                    .map(nagoya_domain::UserId::new_trusted)
                    .map_err(|e| StorageError::Other(e.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?)
    }

    async fn user_score_totals(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<nagoya_core::ScoreTotals, StorageError> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS play_count,
                    COALESCE(SUM(CASE WHEN passed THEN 1 ELSE 0 END), 0)::bigint AS pass_count,
                    COALESCE(SUM(total_score) FILTER (WHERE competitive), 0)::bigint AS ranked_score,
                    COALESCE(SUM(total_score), 0)::bigint AS total_score
             FROM scores
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(nagoya_core::ScoreTotals {
            play_count: row
                .try_get("play_count")
                .map_err(|e| StorageError::Other(e.to_string()))?,
            pass_count: row
                .try_get("pass_count")
                .map_err(|e| StorageError::Other(e.to_string()))?,
            ranked_score: row
                .try_get("ranked_score")
                .map_err(|e| StorageError::Other(e.to_string()))?,
            total_score: row
                .try_get("total_score")
                .map_err(|e| StorageError::Other(e.to_string()))?,
        })
    }

    async fn player_extra_statistics(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<nagoya_core::ports::PlayerExtraStatistics, StorageError> {
        let rows = sqlx::query(
            "SELECT grade, COUNT(*) AS n FROM scores
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4
             GROUP BY grade",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let mut extra = nagoya_core::ports::PlayerExtraStatistics::default();
        for row in rows {
            let grade_str: String = row
                .try_get("grade")
                .map_err(|e| StorageError::Other(e.to_string()))?;
            let count: i64 = row
                .try_get("n")
                .map_err(|e| StorageError::Other(e.to_string()))?;
            let Some(grade) = Grade::parse_stable(&grade_str) else {
                return Err(StorageError::Other(format!(
                    "unknown stored grade {grade_str}"
                )));
            };
            let count = count.max(0) as u64;
            match grade {
                Grade::X | Grade::XH => extra.grade_counts.ss += count,
                Grade::S | Grade::SH => extra.grade_counts.s += count,
                Grade::A => extra.grade_counts.a += count,
                Grade::B => extra.grade_counts.b += count,
                Grade::C => extra.grade_counts.c += count,
                Grade::D => extra.grade_counts.d += count,
                Grade::F | Grade::N => extra.grade_counts.f += count,
            }
        }
        let combo: Option<i32> = sqlx::query_scalar(
            "SELECT MAX(max_combo) FROM scores
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        extra.maximum_combo = combo.map(|value| value.max(0) as u32);
        Ok(extra)
    }

    async fn country_rank(
        &self,
        user_id: nagoya_domain::UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<u32>, StorageError> {
        let row = sqlx::query(
            "WITH target AS (
                 SELECT country_code FROM users
                 WHERE id = $1 AND NOT restricted AND country_code IS NOT NULL
             ), ranked AS (
                 SELECT ps.user_id,
                        ROW_NUMBER() OVER (ORDER BY ps.weighted_pp DESC, ps.user_id ASC) AS pos
                 FROM player_statistics ps
                 JOIN users u ON u.id = ps.user_id
                 WHERE ps.ruleset = $2 AND ps.category = $3 AND ps.partition = $4
                   AND ps.weighted_pp > 0
                   AND NOT u.restricted
                   AND u.country_code = (SELECT country_code FROM target)
             )
             SELECT pos FROM ranked WHERE user_id = $1",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.map(|row| {
            row.try_get::<i64, _>("pos")
                .map(|pos| pos.max(0) as u32)
                .map_err(|e| StorageError::Other(e.to_string()))
        })
        .transpose()
    }

    async fn all_player_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<nagoya_domain::PlayerStatistics>, StorageError> {
        let rows = sqlx::query(
            "SELECT * FROM player_statistics
             WHERE ruleset = $1 AND category = $2 AND partition = $3 AND weighted_pp > 0
             ORDER BY weighted_pp DESC, user_id ASC",
        )
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        rows.iter().map(map_stats_row).collect()
    }

    async fn replace_bucket_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        rows: &[nagoya_domain::PlayerStatistics],
    ) -> Result<(), StorageError> {
        let mut tx = self
            .pool()
            .begin()
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        sqlx::query(
            "DELETE FROM player_statistics
             WHERE ruleset = $1 AND category = $2 AND partition = $3",
        )
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .execute(&mut *tx)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        for row in rows {
            sqlx::query(
                "INSERT INTO player_statistics
                     (user_id, ruleset, category, partition, play_count, pass_count,
                      ranked_score, total_score, weighted_pp, weighted_accuracy,
                      global_rank, updated_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
            )
            .bind(row.user_id.get())
            .bind(ruleset.lazer_short_name())
            .bind(category.as_str())
            .bind(partition.as_str())
            .bind(row.play_count)
            .bind(row.pass_count)
            .bind(row.ranked_score)
            .bind(row.total_score)
            .bind(row.weighted_pp)
            .bind(row.weighted_accuracy)
            .bind(row.global_rank.map(|r| r as i32))
            .bind(row.updated_at.unix())
            .execute(&mut *tx)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        }
        tx.commit()
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(())
    }

    async fn set_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
        replay: &nagoya_domain::ReplayReference,
    ) -> Result<bool, StorageError> {
        let format = match replay.format {
            nagoya_domain::ReplayFormat::StableOsr => "stable_osr",
            nagoya_domain::ReplayFormat::LazerJson => "lazer_json",
        };
        let result = sqlx::query(
            "UPDATE scores SET replay_format = $2, replay_key = $3, replay_md5 = $4
             WHERE id = $1",
        )
        .bind(score_id.0 as i64)
        .bind(format)
        .bind(&replay.storage_key)
        .bind(&replay.md5)
        .execute(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() > 0)
    }

    async fn clear_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "UPDATE scores SET replay_format = NULL, replay_key = NULL, replay_md5 = NULL
             WHERE id = $1",
        )
        .bind(score_id.0 as i64)
        .execute(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() > 0)
    }

    async fn user_scores(
        &self,
        query: &nagoya_core::UserScoresQuery,
    ) -> Result<Page<Score>, StorageError> {
        use nagoya_core::UserScoreKind;
        let order = score_order_clause(query.category);
        let ruleset = query.ruleset.lazer_short_name();
        let category = query.category.as_str();
        let partition = query.partition.as_str();
        let user_id = query.user_id.get();
        let limit = i64::from(query.page.limit);
        let offset = i64::from(query.page.offset);

        let (sql, count_sql): (String, String) = match query.kind {
            UserScoreKind::Best => (
                format!(
                    "SELECT * FROM (
                        SELECT DISTINCT ON (beatmap_id) * FROM scores
                        WHERE user_id = $1 AND ruleset = $2 AND category = $3
                          AND client_kind = $4 AND competitive = TRUE
                        ORDER BY beatmap_id, {order}
                     ) best
                     ORDER BY {order}
                     LIMIT $5 OFFSET $6"
                ),
                "SELECT COUNT(DISTINCT beatmap_id) AS n FROM scores
                 WHERE user_id = $1 AND ruleset = $2 AND category = $3
                   AND client_kind = $4 AND competitive = TRUE"
                    .to_owned(),
            ),
            UserScoreKind::Recent => (
                "SELECT * FROM scores
                 WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4
                   AND ($5 OR passed = TRUE)
                 ORDER BY submitted_at DESC, id DESC
                 LIMIT $6 OFFSET $7"
                    .to_owned(),
                "SELECT COUNT(*) AS n FROM scores
                 WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND client_kind = $4
                   AND ($5 OR passed = TRUE)"
                    .to_owned(),
            ),
            UserScoreKind::Firsts => (
                format!(
                    "SELECT * FROM (
                        SELECT scores.*,
                               ROW_NUMBER() OVER (
                                   PARTITION BY beatmap_id ORDER BY {order}
                               ) AS leaderboard_position
                        FROM scores
                        WHERE ruleset = $2 AND category = $3
                          AND client_kind = $4 AND competitive = TRUE
                     ) ranked
                     WHERE user_id = $1 AND leaderboard_position = 1
                     ORDER BY {order}
                     LIMIT $5 OFFSET $6"
                ),
                format!(
                    "SELECT COUNT(*) AS n FROM (
                        SELECT scores.id, scores.user_id,
                               ROW_NUMBER() OVER (
                                   PARTITION BY beatmap_id ORDER BY {order}
                               ) AS leaderboard_position
                        FROM scores
                        WHERE ruleset = $2 AND category = $3
                          AND client_kind = $4 AND competitive = TRUE
                     ) ranked
                     WHERE user_id = $1 AND leaderboard_position = 1"
                ),
            ),
            UserScoreKind::Pinned => (
                "SELECT scores.* FROM score_pins
                 JOIN scores ON scores.id = score_pins.score_id
                 WHERE score_pins.user_id = $1 AND scores.ruleset = $2
                   AND scores.category = $3 AND scores.client_kind = $4
                 ORDER BY score_pins.display_order ASC, scores.id ASC
                 LIMIT $5 OFFSET $6"
                    .to_owned(),
                "SELECT COUNT(*) AS n FROM score_pins
                 JOIN scores ON scores.id = score_pins.score_id
                 WHERE score_pins.user_id = $1 AND scores.ruleset = $2
                   AND scores.category = $3 AND scores.client_kind = $4"
                    .to_owned(),
            ),
        };

        // Recent carries the include_fails flag as $5 (shifting
        // limit/offset to $6/$7); the other kinds bind $5/$6 directly.
        let mut query_builder = sqlx::query(&sql)
            .bind(user_id)
            .bind(ruleset)
            .bind(category)
            .bind(partition);
        let mut count_builder = sqlx::query(&count_sql)
            .bind(user_id)
            .bind(ruleset)
            .bind(category)
            .bind(partition);
        if query.kind == UserScoreKind::Recent {
            query_builder = query_builder.bind(query.include_fails);
            count_builder = count_builder.bind(query.include_fails);
            query_builder = query_builder.bind(limit).bind(offset);
        } else {
            query_builder = query_builder.bind(limit).bind(offset);
        }

        let rows = query_builder
            .fetch_all(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 = count_builder
            .fetch_one(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?
            .try_get("n")
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let items = rows
            .iter()
            .map(map_score_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page::of(items, total as u64, query.page))
    }

    async fn set_score_pinned(
        &self,
        user_id: UserId,
        score_id: ScoreId,
        pinned: bool,
    ) -> Result<bool, StorageError> {
        // Ownership check first: only the score's owner may pin it.
        let owner: Option<i32> = sqlx::query("SELECT user_id FROM scores WHERE id = $1")
            .bind(score_id.0 as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?
            .map(|row| {
                row.try_get("user_id")
                    .map_err(|e| StorageError::Other(e.to_string()))
            })
            .transpose()?;
        if owner != Some(user_id.get()) {
            return Ok(false);
        }
        if pinned {
            // Append after the user's current maximum display order;
            // idempotent on the (user, score) primary key. Concurrent
            // pins may share a display order — listings break ties by
            // score id, so ordering stays deterministic.
            sqlx::query(
                "INSERT INTO score_pins (user_id, score_id, display_order, created_at)
                 SELECT $1, $2,
                        COALESCE((SELECT MAX(display_order) FROM score_pins WHERE user_id = $1), 0) + 1,
                        $3
                 ON CONFLICT (user_id, score_id) DO NOTHING",
            )
            .bind(user_id.get())
            .bind(score_id.0 as i64)
            .bind(Timestamp::now().unix())
            .execute(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        } else {
            sqlx::query("DELETE FROM score_pins WHERE user_id = $1 AND score_id = $2")
                .bind(user_id.get())
                .bind(score_id.0 as i64)
                .execute(self.pool())
                .await
                .map_err(|e| StorageError::Other(e.to_string()))?;
        }
        Ok(true)
    }

    async fn score_pinned(&self, user_id: UserId, score_id: ScoreId) -> Result<bool, StorageError> {
        let pinned: bool = sqlx::query(
            "SELECT EXISTS(SELECT 1 FROM score_pins WHERE user_id = $1 AND score_id = $2) AS p",
        )
        .bind(user_id.get())
        .bind(score_id.0 as i64)
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("p")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(pinned)
    }

    async fn score_position(&self, score_id: ScoreId) -> Result<Option<u32>, StorageError> {
        // Resolve the score's bucket first (the ordering clause depends
        // on its category), then rank it within that bucket.
        let Some(score) = self.find_score(score_id).await? else {
            return Ok(None);
        };
        if !score.competitive {
            return Ok(None);
        }
        let order = score_order_clause(score.ranking_category);
        let partition = nagoya_domain::RankingPartition::of(&score.client_kind);
        let sql = format!(
            "SELECT leaderboard_position FROM (
                SELECT id, ROW_NUMBER() OVER (ORDER BY {order}) AS leaderboard_position
                FROM scores
                WHERE beatmap_id = $2 AND ruleset = $3 AND category = $4
                  AND client_kind = $5 AND competitive = TRUE
             ) ranked
             WHERE id = $1"
        );
        let row = sqlx::query(&sql)
            .bind(score_id.0 as i64)
            .bind(score.beatmap_id.get() as i64)
            .bind(score.ruleset.lazer_short_name())
            .bind(score.ranking_category.as_str())
            .bind(partition.as_str())
            .fetch_optional(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        let Some(row) = row else {
            return Ok(None);
        };
        let position: i64 = row
            .try_get("leaderboard_position")
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(u32::try_from(position).ok())
    }
}

#[async_trait]
impl nagoya_core::FavouriteRepository for PostgresStorage {
    async fn set_favourite(
        &self,
        user_id: UserId,
        set_id: nagoya_domain::BeatmapsetId,
        favourite: bool,
    ) -> Result<(), StorageError> {
        if favourite {
            sqlx::query(
                "INSERT INTO beatmapset_favourites (user_id, beatmapset_id, created_at)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (user_id, beatmapset_id) DO NOTHING",
            )
            .bind(user_id.get())
            .bind(set_id.get() as i64)
            .bind(Timestamp::now().unix())
            .execute(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        } else {
            sqlx::query(
                "DELETE FROM beatmapset_favourites WHERE user_id = $1 AND beatmapset_id = $2",
            )
            .bind(user_id.get())
            .bind(set_id.get() as i64)
            .execute(self.pool())
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        }
        Ok(())
    }

    async fn is_favourite(
        &self,
        user_id: UserId,
        set_id: nagoya_domain::BeatmapsetId,
    ) -> Result<bool, StorageError> {
        let favourite: bool = sqlx::query(
            "SELECT EXISTS(
                SELECT 1 FROM beatmapset_favourites WHERE user_id = $1 AND beatmapset_id = $2
             ) AS f",
        )
        .bind(user_id.get())
        .bind(set_id.get() as i64)
        .fetch_one(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("f")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(favourite)
    }

    async fn favourite_set_ids(
        &self,
        user_id: UserId,
    ) -> Result<Vec<nagoya_domain::BeatmapsetId>, StorageError> {
        let rows = sqlx::query(
            "SELECT beatmapset_id FROM beatmapset_favourites
             WHERE user_id = $1 ORDER BY beatmapset_id ASC",
        )
        .bind(user_id.get())
        .fetch_all(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        rows.iter()
            .map(|row| {
                let id: i64 = row
                    .try_get("beatmapset_id")
                    .map_err(|e| StorageError::Other(e.to_string()))?;
                u64::try_from(id)
                    .ok()
                    .and_then(nagoya_domain::BeatmapsetId::new)
                    .ok_or_else(|| StorageError::Other("invalid beatmapset id".to_owned()))
            })
            .collect()
    }

    async fn favourites_page(
        &self,
        user_id: UserId,
        page: PageRequest,
    ) -> Result<Page<nagoya_domain::BeatmapsetId>, StorageError> {
        let rows = sqlx::query(
            "SELECT beatmapset_id FROM beatmapset_favourites
             WHERE user_id = $1
             ORDER BY created_at ASC, beatmapset_id ASC
             LIMIT $2 OFFSET $3",
        )
        .bind(user_id.get())
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(self.pool())
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 =
            sqlx::query("SELECT COUNT(*) AS n FROM beatmapset_favourites WHERE user_id = $1")
                .bind(user_id.get())
                .fetch_one(self.pool())
                .await
                .map_err(|e| StorageError::Other(e.to_string()))?
                .try_get("n")
                .map_err(|e| StorageError::Other(e.to_string()))?;
        let items = rows
            .iter()
            .map(|row| {
                let id: i64 = row
                    .try_get("beatmapset_id")
                    .map_err(|e| StorageError::Other(e.to_string()))?;
                u64::try_from(id)
                    .ok()
                    .and_then(nagoya_domain::BeatmapsetId::new)
                    .ok_or_else(|| StorageError::Other("invalid beatmapset id".to_owned()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page::of(items, total as u64, page))
    }

    async fn favourite_count(
        &self,
        set_id: nagoya_domain::BeatmapsetId,
    ) -> Result<u64, StorageError> {
        let total: i64 =
            sqlx::query("SELECT COUNT(*) AS n FROM beatmapset_favourites WHERE beatmapset_id = $1")
                .bind(set_id.get() as i64)
                .fetch_one(self.pool())
                .await
                .map_err(|e| StorageError::Other(e.to_string()))?
                .try_get("n")
                .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(total as u64)
    }
}
