//! # nagoya-performance
//!
//! Performance point (pp) and difficulty (star rating) calculation for
//! Nagoya, backed by a **pinned** [`rosu-pp`] version (MIT, (c) MaxOhn;
//! pinned reference: `docs/references.md`).
//!
//! Design rules (project requirements §6, §12):
//!
//! - **Independent of network protocols and databases**: this crate is a
//!   pure synchronous calculator over byte input; the application
//!   services decide when and where to call it.
//! - **Bounded workloads**: beatmap input is size-bounded and checked
//!   with rosu-pp's suspicion heuristics (`checked_calculate`) before
//!   any calculation, so malicious maps cannot exhaust memory or CPU.
//! - **Finite-value and range validation**: every result is checked for
//!   finiteness and plausible range before it is returned.
//! - **Algorithm version tracking**: every outcome records the rosu-pp
//!   version and a digest of the normalized calculation inputs, so
//!   scores can be recalculated deterministically after algorithm
//!   migrations and input drift can be detected.
//! - **Client semantics preserved**: stable submissions calculate with
//!   `lazer(false)` (stable scoring), lazer submissions with
//!   `lazer(true)`; the lazer "Classic" mod forces stable semantics.
//! - **Honest compatibility**: all four standard rulesets are supported
//!   through rosu-pp's any-mode API. Relax/Autopilot has **no**
//!   performance model in rosu-pp (or anywhere official); Nagoya does
//!   not invent one — assist-category scores are ranked by total score
//!   in their own partitions instead (see `nagoya-ranking`).
//!
//! Differential testing: expected values in the tests were produced
//! with the pinned rosu-pp 4.0.1 on synthetic beatmaps generated in the
//! test module (no copyrighted beatmap files are redistributed), and
//! cross-checked between rosu-pp's any-mode and mode-specific
//! calculation paths. Regenerating the pinned values: run the test
//! module with `-- --nocapture` and the printed values.

use nagoya_domain::{ClientKind, ModConfiguration, RankingCategory, Ruleset};
use nagoya_scoring::HitCounts;
use rosu_pp::any::ScoreState;
use rosu_pp::model::mods::rosu_mods::GameModsIntermode;
use rosu_pp::{Beatmap, Difficulty, GameMods, Performance};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// The pinned rosu-pp version this crate is built against. Must match
/// the `rosu-pp = "=x.y.z"` requirement in `Cargo.toml`; the exact pin
/// makes silent drift impossible.
pub const ROSU_PP_VERSION: &str = "4.0.1";

/// Maximum accepted beatmap file size (bounded workload).
pub const MAX_BEATMAP_BYTES: usize = 16 * 1024 * 1024;

/// Plausibility bound for a single score's pp.
pub const MAX_PP: f64 = 100_000.0;

/// Plausibility bound for a star rating.
pub const MAX_STARS: f64 = 1_000.0;

/// The normalized calculation input.
#[derive(Debug, Clone)]
pub struct PerformanceRequest<'a> {
    /// The .osu file content (from a permitted, checksum-verified
    /// source).
    pub beatmap_bytes: &'a [u8],
    /// The ruleset of the play; must match the file's mode.
    pub ruleset: Ruleset,
    /// The mods exactly as the client reported them.
    pub mods: &'a ModConfiguration,
    /// Which client submitted the score (selects stable vs lazer
    /// scoring semantics).
    pub client_kind: &'a ClientKind,
    /// Judgement counts (the validated source for accuracy).
    pub counts: HitCounts,
    /// Maximum combo achieved.
    pub max_combo: u32,
    /// Client-reported total score (used as the legacy total score for
    /// stable submissions).
    pub total_score: i64,
    /// Authoritative accuracy in percent (server-computed); recorded in
    /// the inputs digest and range-checked.
    pub accuracy_percent: f64,
}

/// The calculation outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct PerformanceOutcome {
    /// Computed performance points. Never client-provided.
    pub pp: f64,
    /// Computed star rating.
    pub stars: f64,
    /// Identifier of the algorithm version used.
    pub algorithm_version: String,
    /// Digest of the normalized calculation inputs (beatmap content
    /// hash, ruleset, mods, accuracy, combo, counts, client kind), so
    /// recalculation can detect input drift.
    pub inputs_digest: String,
}

/// Calculation failures. Every variant is explicit; callers store the
/// score without performance attributes rather than guessing.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum PerformanceError {
    #[error("beatmap file is {size} bytes, exceeding the {max} byte bound")]
    BeatmapTooLarge { size: usize, max: usize },
    #[error("beatmap file could not be parsed: {0}")]
    BeatmapParse(String),
    #[error("beatmap file contains no hit objects")]
    EmptyBeatmap,
    #[error("beatmap file mode {file:?} does not match the submission ruleset {submitted:?}")]
    RulesetMismatch { file: Ruleset, submitted: Ruleset },
    #[error("beatmap is too suspicious for calculation: {0}")]
    SuspiciousBeatmap(String),
    #[error("performance calculation is not supported for category {0:?}")]
    UnsupportedCategory(RankingCategory),
    #[error("mods could not be mapped for calculation: {0}")]
    UnsupportedMods(String),
    #[error("accuracy outside 0-100 or non-finite: {0}")]
    InvalidAccuracy(f64),
    #[error("calculation produced a non-finite or out-of-range result")]
    InvalidResult,
}

/// The performance calculator. Stateless; cheap to construct.
#[derive(Debug, Clone, Copy, Default)]
pub struct PerformanceCalculator;

impl PerformanceCalculator {
    /// Create a calculator.
    pub fn new() -> Self {
        Self
    }

    /// Calculate pp and star rating for a validated score.
    pub fn calculate(
        &self,
        request: &PerformanceRequest<'_>,
    ) -> Result<PerformanceOutcome, PerformanceError> {
        let (map, mods, lazer) = self.prepare(request)?;
        let stars = difficulty_attributes(&map, &mods, lazer)?.stars();

        let state = ScoreState {
            max_combo: request.max_combo,
            osu_large_tick_hits: 0,
            osu_small_tick_hits: 0,
            slider_end_hits: 0,
            n_geki: request.counts.n_geki,
            n_katu: request.counts.n_katu,
            n300: request.counts.n300,
            n100: request.counts.n100,
            n50: request.counts.n50,
            misses: request.counts.n_miss,
            legacy_total_score: if request.client_kind.is_stable() {
                Some(request.total_score.clamp(0, i64::from(u32::MAX)) as u32)
            } else {
                None
            },
        };
        let attrs = Performance::new(&map)
            .mods(mods)
            .lazer(lazer)
            .state(state)
            .checked_calculate()
            .map_err(|e| PerformanceError::SuspiciousBeatmap(e.to_string()))?;
        let pp = attrs.pp();

        validate_result(pp, stars)?;
        Ok(PerformanceOutcome {
            pp,
            stars,
            algorithm_version: format!("rosu-pp/{ROSU_PP_VERSION}"),
            inputs_digest: inputs_digest(request),
        })
    }

    /// Calculate only the star rating (difficulty) of a beatmap under
    /// the given mods.
    pub fn calculate_stars(
        &self,
        beatmap_bytes: &[u8],
        ruleset: Ruleset,
        mods: &ModConfiguration,
        client_kind: &ClientKind,
    ) -> Result<f64, PerformanceError> {
        let request = PerformanceRequest {
            beatmap_bytes,
            ruleset,
            mods,
            client_kind,
            counts: HitCounts::default(),
            max_combo: 0,
            total_score: 0,
            accuracy_percent: 100.0,
        };
        let (map, mods, lazer) = self.prepare(&request)?;
        let stars = difficulty_attributes(&map, &mods, lazer)?.stars();
        if !stars.is_finite() || !(0.0..=MAX_STARS).contains(&stars) {
            return Err(PerformanceError::InvalidResult);
        }
        Ok(stars)
    }

    /// Parse, bound and check the beatmap; resolve mods and scoring
    /// semantics. Shared by both entry points.
    fn prepare<'a>(
        &self,
        request: &PerformanceRequest<'a>,
    ) -> Result<(Beatmap, GameMods, bool), PerformanceError> {
        if request.beatmap_bytes.len() > MAX_BEATMAP_BYTES {
            return Err(PerformanceError::BeatmapTooLarge {
                size: request.beatmap_bytes.len(),
                max: MAX_BEATMAP_BYTES,
            });
        }
        if !request.accuracy_percent.is_finite()
            || !(0.0..=100.0).contains(&request.accuracy_percent)
        {
            return Err(PerformanceError::InvalidAccuracy(request.accuracy_percent));
        }
        // Performance is only defined for the Vanilla category; assist
        // categories use their own (score-based) policy in nagoya-ranking.
        match request.mods.ranking_category() {
            Some(RankingCategory::Vanilla) => {}
            Some(other) => return Err(PerformanceError::UnsupportedCategory(other)),
            None => {
                return Err(PerformanceError::UnsupportedMods(
                    "automation-assisted mods have no performance model".to_owned(),
                ))
            }
        }

        let map = Beatmap::from_bytes(request.beatmap_bytes)
            .map_err(|e| PerformanceError::BeatmapParse(e.to_string()))?;
        if map.hit_objects.is_empty() {
            return Err(PerformanceError::EmptyBeatmap);
        }
        let file_ruleset = match map.mode {
            rosu_pp::model::mode::GameMode::Osu => Ruleset::Osu,
            rosu_pp::model::mode::GameMode::Taiko => Ruleset::Taiko,
            rosu_pp::model::mode::GameMode::Catch => Ruleset::Catch,
            rosu_pp::model::mode::GameMode::Mania => Ruleset::Mania,
        };
        if file_ruleset != request.ruleset {
            return Err(PerformanceError::RulesetMismatch {
                file: file_ruleset,
                submitted: request.ruleset,
            });
        }

        let (mods, classic) = map_mods(request.mods)?;
        // Stable clients calculate with stable scoring semantics; lazer
        // clients with lazer semantics unless the Classic mod forces
        // stable scoring.
        let lazer = request.client_kind.is_lazer() && !classic;
        Ok((map, mods, lazer))
    }
}

fn difficulty_attributes(
    map: &Beatmap,
    mods: &GameMods,
    lazer: bool,
) -> Result<rosu_pp::any::DifficultyAttributes, PerformanceError> {
    Difficulty::new()
        .mods(mods.clone())
        .lazer(lazer)
        .checked_calculate(map)
        .map_err(|e| PerformanceError::SuspiciousBeatmap(e.to_string()))
}

fn validate_result(pp: f64, stars: f64) -> Result<(), PerformanceError> {
    if !pp.is_finite() || !(0.0..=MAX_PP).contains(&pp) {
        return Err(PerformanceError::InvalidResult);
    }
    if !stars.is_finite() || !(0.0..=MAX_STARS).contains(&stars) {
        return Err(PerformanceError::InvalidResult);
    }
    Ok(())
}

/// Map the domain mod configuration to rosu-pp mods.
///
/// Returns the mods and whether the lazer "Classic" mod is present
/// (which forces stable scoring semantics).
fn map_mods(mods: &ModConfiguration) -> Result<(GameMods, bool), PerformanceError> {
    match mods {
        ModConfiguration::Stable { legacy_bits } => Ok((GameMods::from(*legacy_bits), false)),
        ModConfiguration::Lazer { acronyms } => {
            let classic = acronyms.iter().any(|a| a == "CL");
            let joined = acronyms.join("");
            let intermode = GameModsIntermode::try_from_acronyms(&joined).ok_or_else(|| {
                PerformanceError::UnsupportedMods(format!("unknown mod acronyms: {joined}"))
            })?;
            Ok((GameMods::from(intermode), classic))
        }
    }
}

/// The digest of the normalized calculation inputs.
fn inputs_digest(request: &PerformanceRequest<'_>) -> String {
    let map_hash = Sha256::digest(request.beatmap_bytes);
    let mods_repr = match request.mods {
        ModConfiguration::Stable { legacy_bits } => format!("stable:{legacy_bits:#x}"),
        ModConfiguration::Lazer { acronyms } => format!("lazer:{}", acronyms.join(",")),
    };
    let canonical = format!(
        "nagoya-pp-inputs/v1|{}|{:?}|{}|{}|{}|{:?}|{:?}|{}|{:x?}",
        ROSU_PP_VERSION,
        request.ruleset,
        mods_repr,
        request.client_kind,
        request.accuracy_percent.to_bits(),
        request.max_combo,
        request.counts,
        request.total_score,
        map_hash,
    );
    let digest = Sha256::digest(canonical.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
