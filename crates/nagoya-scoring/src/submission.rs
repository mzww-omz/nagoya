//! The normalized submission request and validation outcome types.

use nagoya_domain::{
    AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, LazerJudgementStats, ModConfiguration,
    RankingCategory, Ruleset, Timestamp, UnrankedReason, UserId,
};

/// A normalized score submission from either gateway.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreSubmission {
    /// Idempotency key assigned by the gateway from client-unique data
    /// (stable: the client online checksum; lazer: the server-issued
    /// score token). Unique per user; duplicate keys are rejected by
    /// the storage layer.
    pub submission_key: String,
    /// The submitting user. Must match the authenticated session user
    /// (score ownership validation).
    pub user_id: UserId,
    /// The beatmap the client played, as identified by the client.
    pub beatmap_id: BeatmapId,
    /// The MD5 checksum of the .osu file the client played.
    pub beatmap_md5: String,
    /// The ruleset of the play.
    pub ruleset: Ruleset,
    /// The mods exactly as the client reported them.
    pub mods: ModConfiguration,
    /// Which client submitted the score.
    pub client_kind: ClientKind,
    /// Judgement counts.
    pub counts: HitCounts,
    /// The full lazer judgement statistics (achieved + maximum
    /// results) as submitted by the client, when present. When
    /// complete, these determine the accuracy exactly (see
    /// `nagoya_scoring::lazer`) and are the authoritative verification
    /// evidence for lazer scores. `None` for stable submissions.
    pub judgement_stats: Option<LazerJudgementStats>,
    /// Client-reported total score.
    pub total_score: i64,
    /// Client-reported maximum combo.
    pub max_combo: u32,
    /// Client-reported perfect (full-combo) flag.
    pub perfect: bool,
    /// Whether the play was passed.
    pub passed: bool,
    /// The client-reported grade.
    pub grade: Grade,
    /// Client-reported accuracy in percent (0–100). `None` for stable
    /// submissions, whose wire format carries no accuracy value (the
    /// server always recomputes it).
    pub client_accuracy: Option<f64>,
    /// Whether the client-reported accuracy is fully determined by the
    /// mapped judgement counts. False for lazer osu! scores carrying
    /// slider-tick statistics, whose accuracy also depends on tick
    /// judgements this domain does not model.
    pub accuracy_cross_checkable: bool,
    /// When the client submitted the score.
    pub submitted_at: Timestamp,
}

/// The outcome of validating an accepted submission.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedScore {
    /// Authoritative accuracy in percent (0–100).
    pub accuracy_percent: f64,
    /// Where the accuracy value came from.
    pub accuracy_source: AccuracySource,
    /// The ranking category the score belongs to.
    pub ranking_category: RankingCategory,
    /// True when the score may enter competitive rankings and ranked
    /// statistics.
    pub competitive: bool,
    /// Why the score is not competitive, when it is not.
    pub unranked_reason: Option<UnrankedReason>,
}
