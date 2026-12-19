//! The normalized submission request and validation outcome types.

use nagoya_domain::{
    BeatmapId, ClientKind, Grade, ModConfiguration, RankingCategory, Ruleset, Timestamp, UserId,
};

/// Judgement counts of a play, normalized across clients.
///
/// Stable reports n300/n100/n50/ngeki/nkatu/nmiss directly; lazer
/// statistics are mapped onto these by the gateway (great→n300,
/// ok→n100, meh→n50, miss→n_miss; mania perfect→n_geki, good→n_katu).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HitCounts {
    pub n300: u32,
    pub n100: u32,
    pub n50: u32,
    pub n_geki: u32,
    pub n_katu: u32,
    pub n_miss: u32,
}

impl HitCounts {
    /// Total counted judgements (geki/katu are subsets of 300/100-style
    /// judgements in mania and are counted separately there).
    pub fn total(&self, ruleset: Ruleset) -> u32 {
        match ruleset {
            Ruleset::Osu => self.n300 + self.n100 + self.n50 + self.n_miss,
            Ruleset::Taiko => self.n300 + self.n100 + self.n_miss,
            Ruleset::Catch => self.n300 + self.n100 + self.n50 + self.n_katu + self.n_miss,
            Ruleset::Mania => {
                self.n300 + self.n100 + self.n50 + self.n_geki + self.n_katu + self.n_miss
            }
        }
    }

    /// True when no judgements were counted at all.
    pub fn is_empty(&self, ruleset: Ruleset) -> bool {
        self.total(ruleset) == 0
    }
}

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

/// Where the authoritative accuracy value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccuracySource {
    /// Recomputed server-side from the judgement counts; cross-checked
    /// against the client-reported value when one was sent.
    ServerComputed,
    /// Taken from the client report because the mapped counts do not
    /// fully determine accuracy (lazer slider-tick scoring). Scores
    /// with this source are not competitive.
    ClientReported,
}

/// Why an accepted score is not competitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnrankedReason {
    /// The play was not passed.
    FailedPlay,
    /// The beatmap's official status is not ranked-like.
    UnrankedBeatmap,
    /// Accuracy could not be verified server-side.
    AccuracyUnverified,
    /// The mods contain values outside the known sets (e.g. lazer
    /// acronyms not yet in the allowlist).
    UnsupportedMods,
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
