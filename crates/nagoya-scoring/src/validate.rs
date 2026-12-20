//! Submission validation: identity, ownership, statistics and accuracy.

use nagoya_domain::{BeatmapId, BeatmapMetadata, ClientKind, RankingCategory, Ruleset, UserId};
use thiserror::Error;

use crate::lazer::COMBO_INCREASING_RESULTS;
use crate::mods::validate_mods;
use crate::submission::{ScoreSubmission, ValidatedScore};
use nagoya_domain::{AccuracySource, Grade, HitCounts, UnrankedReason};

/// Tolerance for the client-reported vs server-recomputed accuracy
/// cross-check, in percentage points. Lazer reports full-precision
/// accuracy, so the tolerance only absorbs floating-point noise while
/// still catching tampering.
pub const ACCURACY_TOLERANCE_PP: f64 = 0.01;

/// Tolerance for grade-vs-accuracy consistency bounds, in percentage
/// points. Absorbs one-ulp differences between the client's double
/// division and the server's exact rational recomputation at rank
/// cutoff boundaries.
const GRADE_TOLERANCE_PP: f64 = 1e-6;

/// A submission rejection. Every variant is an explicit, logged state;
/// rejected submissions are never persisted.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ScoreRejection {
    #[error("beatmap identity mismatch: client played md5 {submitted_md5}, official metadata has {expected_md5}")]
    BeatmapIdentityMismatch {
        expected_md5: String,
        submitted_md5: String,
    },
    #[error("beatmap ID mismatch: client played {submitted}, official metadata has {expected}")]
    BeatmapIdMismatch {
        expected: BeatmapId,
        submitted: BeatmapId,
    },
    #[error("ruleset mismatch: beatmap is {beatmap:?}, submission claims {submitted:?}")]
    RulesetMismatch {
        beatmap: Ruleset,
        submitted: Ruleset,
    },
    #[error("score ownership mismatch: authenticated user {authenticated}, submission claims {submitted}")]
    OwnershipMismatch {
        authenticated: UserId,
        submitted: UserId,
    },
    #[error("unknown stable mod bits: {0:#x}")]
    UnknownModBits(u32),
    #[error("mods not supported for ruleset {ruleset:?}: {detail}")]
    ModNotSupportedForRuleset {
        ruleset: Ruleset,
        detail: &'static str,
    },
    #[error("conflicting mods: {0}")]
    ConflictingMods(&'static str),
    #[error("automation-assisted mods (autoplay/cinema) are not accepted")]
    NonCompetitiveMods,
    #[error("ranking category {category:?} is not supported for ruleset {ruleset:?}")]
    UnsupportedCategory {
        category: RankingCategory,
        ruleset: Ruleset,
    },
    #[error("passed play has no judgement counts")]
    EmptyStatistics,
    #[error("accuracy mismatch: client reported {client}%, server recomputed {recomputed}%")]
    AccuracyMismatch { client: f64, recomputed: f64 },
    #[error("max combo {combo} exceeds the counted judgements {hits}")]
    ComboExceedsHits { combo: u32, hits: u32 },
    #[error("perfect flag set but the play has misses")]
    PerfectWithMisses,
    #[error("passed play has a non-positive total score")]
    NonPositiveScore,
    #[error("negative total score")]
    NegativeScore,
    #[error("client-reported accuracy outside 0-100: {0}")]
    AccuracyOutOfRange(f64),
    #[error("achieved judgement weight {achieved} exceeds the maximum possible {maximum}")]
    AchievedExceedsMaximum { achieved: u64, maximum: u64 },
    #[error("claimed grade {grade:?} is inconsistent with the recomputed accuracy {accuracy}%")]
    GradeAccuracyMismatch { grade: Grade, accuracy: f64 },
    #[error("judgement statistics are inconsistent: {0}")]
    InconsistentStatistics(&'static str),
}

/// Recompute a play's accuracy (percent) from its judgement counts.
///
/// Formulas are community-verified against bancho.py @ `f10c03a3`
/// `app/objects/score.py` `calculate_accuracy`. Returns `None` when no
/// judgements were counted.
pub fn recompute_accuracy(ruleset: Ruleset, counts: &HitCounts, score_v2: bool) -> Option<f64> {
    let c = counts;
    match ruleset {
        Ruleset::Osu => {
            let total = c.n300 + c.n100 + c.n50 + c.n_miss;
            (total > 0).then(|| {
                100.0
                    * (300.0 * f64::from(c.n300)
                        + 100.0 * f64::from(c.n100)
                        + 50.0 * f64::from(c.n50))
                    / (300.0 * f64::from(total))
            })
        }
        Ruleset::Taiko => {
            let total = c.n300 + c.n100 + c.n_miss;
            (total > 0)
                .then(|| 100.0 * (0.5 * f64::from(c.n100) + f64::from(c.n300)) / f64::from(total))
        }
        Ruleset::Catch => {
            let total = c.n300 + c.n100 + c.n50 + c.n_katu + c.n_miss;
            (total > 0).then(|| 100.0 * f64::from(c.n300 + c.n100 + c.n50) / f64::from(total))
        }
        Ruleset::Mania => {
            let total = c.n300 + c.n100 + c.n50 + c.n_geki + c.n_katu + c.n_miss;
            if total == 0 {
                return None;
            }
            let total = f64::from(total);
            if score_v2 {
                Some(
                    100.0
                        * (50.0 * f64::from(c.n50)
                            + 100.0 * f64::from(c.n100)
                            + 200.0 * f64::from(c.n_katu)
                            + 300.0 * f64::from(c.n300)
                            + 305.0 * f64::from(c.n_geki))
                        / (305.0 * total),
                )
            } else {
                Some(
                    100.0
                        * (50.0 * f64::from(c.n50)
                            + 100.0 * f64::from(c.n100)
                            + 200.0 * f64::from(c.n_katu)
                            + 300.0 * f64::from(c.n300 + c.n_geki))
                        / (300.0 * total),
                )
            }
        }
    }
}

/// True when the mod configuration includes ScoreV2 (affects mania
/// accuracy recomputation).
fn has_score_v2(submission: &ScoreSubmission) -> bool {
    match &submission.mods {
        nagoya_domain::ModConfiguration::Stable { legacy_bits } => {
            legacy_bits & nagoya_domain::legacy_bits::SCOREV2 != 0
        }
        nagoya_domain::ModConfiguration::Lazer { acronyms } => {
            acronyms.iter().any(|a| a == "SV2" || a == "V2")
        }
    }
}

/// Grade-vs-accuracy consistency bounds for lazer submissions.
///
/// Evidence: ppy/osu @ `88a1332` `ScoreProcessor.RankFromScore`
/// (cutoffs X = 100% exactly, S ≥ 95%, A ≥ 90%, B ≥ 80%, C ≥ 70%),
/// `OsuScoreProcessor`/`TaikoScoreProcessor` (S/X downgraded to A when
/// any `miss` result exists), `CatchScoreProcessor` (pure accuracy
/// cutoffs), `ManiaScoreProcessor` (S upgraded to X when no
/// good/ok/meh/miss results exist), and mod `AdjustRank` (Hidden/
/// Flashlight map X→XH, S→SH — silver grades imply the same base
/// rank). Every check is a one-directional bound implied by the pinned
/// rank functions, so an honest client never trips them.
fn check_grade_consistency(
    submission: &ScoreSubmission,
    accuracy_percent: f64,
) -> Result<(), ScoreRejection> {
    let grade = submission.grade;
    let mismatch = || ScoreRejection::GradeAccuracyMismatch {
        grade,
        accuracy: accuracy_percent,
    };
    let acc = accuracy_percent;
    match grade {
        Grade::XH | Grade::X => {
            // X always implies at least the S cutoff.
            if acc < 95.0 - GRADE_TOLERANCE_PP {
                return Err(mismatch());
            }
            match submission.ruleset {
                // osu!/taiko/catch: X requires accuracy == 100%
                // exactly (base RankFromScore); a miss downgrade makes
                // S-with-miss an A, never an X.
                Ruleset::Osu | Ruleset::Taiko | Ruleset::Catch => {
                    if acc < 100.0 - GRADE_TOLERANCE_PP {
                        return Err(mismatch());
                    }
                }
                // mania: S is upgraded to X only when no
                // good/ok/meh/miss results exist.
                Ruleset::Mania => {
                    if let Some(stats) = submission.judgement_stats.filter(|s| s.complete) {
                        let imperfect = stats.statistics.good
                            + stats.statistics.ok
                            + stats.statistics.meh
                            + stats.statistics.miss;
                        if imperfect > 0 {
                            return Err(mismatch());
                        }
                    }
                }
            }
        }
        Grade::SH | Grade::S => {
            if acc < 95.0 - GRADE_TOLERANCE_PP {
                return Err(mismatch());
            }
            // osu!/taiko downgrade S to A when any miss exists, so an
            // honest S/SH carries no miss results.
            if matches!(submission.ruleset, Ruleset::Osu | Ruleset::Taiko) {
                if let Some(stats) = submission.judgement_stats.filter(|s| s.complete) {
                    if stats.statistics.miss > 0 {
                        return Err(mismatch());
                    }
                }
            }
        }
        Grade::A => {
            if acc < 90.0 - GRADE_TOLERANCE_PP {
                return Err(mismatch());
            }
        }
        Grade::B => {
            if acc < 80.0 - GRADE_TOLERANCE_PP {
                return Err(mismatch());
            }
        }
        Grade::C => {
            if acc < 70.0 - GRADE_TOLERANCE_PP {
                return Err(mismatch());
            }
        }
        // D, F, N carry no positive accuracy bound.
        Grade::D | Grade::F | Grade::N => {}
    }
    Ok(())
}

/// Validate a submission against the official beatmap metadata and the
/// authenticated user.
///
/// Returns the validated outcome for accepted submissions (competitive
/// or explicitly unranked) and a [`ScoreRejection`] for rejected ones.
/// Beatmap resolution itself (unknown vs unavailable) happens in the
/// application service before this function is called.
pub fn validate_submission(
    submission: &ScoreSubmission,
    metadata: &BeatmapMetadata,
    authenticated_user: UserId,
) -> Result<ValidatedScore, ScoreRejection> {
    // Score ownership: the submission must come from the authenticated
    // session's user.
    if submission.user_id != authenticated_user {
        return Err(ScoreRejection::OwnershipMismatch {
            authenticated: authenticated_user,
            submitted: submission.user_id,
        });
    }
    // Beatmap identity verification: the client must have played the
    // exact file the official metadata describes.
    if submission.beatmap_id != metadata.beatmap_id {
        return Err(ScoreRejection::BeatmapIdMismatch {
            expected: metadata.beatmap_id,
            submitted: submission.beatmap_id,
        });
    }
    if !submission.beatmap_md5.eq_ignore_ascii_case(&metadata.md5) {
        return Err(ScoreRejection::BeatmapIdentityMismatch {
            expected_md5: metadata.md5.clone(),
            submitted_md5: submission.beatmap_md5.clone(),
        });
    }
    if submission.ruleset != metadata.ruleset {
        return Err(ScoreRejection::RulesetMismatch {
            beatmap: metadata.ruleset,
            submitted: submission.ruleset,
        });
    }

    // Mods: known bits/acronyms, valid combinations, supported category.
    let mod_outcome = validate_mods(&submission.mods, submission.ruleset)?;

    // Statistics sanity.
    if submission.total_score < 0 {
        return Err(ScoreRejection::NegativeScore);
    }
    if submission.passed && submission.total_score == 0 {
        return Err(ScoreRejection::NonPositiveScore);
    }
    if submission.passed && submission.counts.is_empty(submission.ruleset) {
        return Err(ScoreRejection::EmptyStatistics);
    }
    if submission.perfect && submission.counts.n_miss > 0 {
        return Err(ScoreRejection::PerfectWithMisses);
    }
    // Combo bound. With complete lazer statistics the maximum
    // statistics count every combo-increasing judgement exactly (each
    // judgement contributes its maximum result once), giving a hard
    // upper bound. For stable submissions the counted judgements bound
    // the combo (mania combo is not meaningful and not checked). Lazer
    // submissions without complete statistics cannot be combo-verified
    // — the mapped HitCounts bound does not model tick/repeat combo
    // increments and would false-reject honest plays — and are already
    // non-competitive via unverified accuracy.
    // Complete lazer statistics means: all result names known, counts
    // in range, AND a non-empty maximum statistics dictionary (an
    // empty maximum means the client submitted none — no verification
    // evidence, fall back to the unverified path).
    let full_stats = submission
        .judgement_stats
        .filter(|s| s.complete && !s.maximum_statistics.is_empty());
    match full_stats {
        Some(stats) => {
            let bound = stats.maximum_statistics.total_of(COMBO_INCREASING_RESULTS);
            if submission.max_combo > bound {
                return Err(ScoreRejection::ComboExceedsHits {
                    combo: submission.max_combo,
                    hits: bound,
                });
            }
        }
        None => {
            if submission.ruleset != Ruleset::Mania
                && matches!(submission.client_kind, ClientKind::Stable { .. })
            {
                let hits = submission.counts.total(submission.ruleset);
                if submission.max_combo > hits {
                    return Err(ScoreRejection::ComboExceedsHits {
                        combo: submission.max_combo,
                        hits,
                    });
                }
            }
        }
    }

    // Accuracy: recompute server-side whenever the submitted evidence
    // determines it. Complete lazer judgement statistics (achieved +
    // maximum results) determine the accuracy exactly under the pinned
    // judgement-weight model (crate::lazer); otherwise fall back to the
    // mapped-count recomputation, and finally to the client-reported
    // value (recorded as unverified, never competitive).
    let (accuracy_percent, accuracy_source, statistics_conserved) = match full_stats {
        Some(stats) => {
            let (achieved, maximum) = crate::lazer::accuracy_weight_sums(
                submission.ruleset,
                &stats.statistics,
                &stats.maximum_statistics,
            );
            if maximum == 0 {
                // No accuracy-affecting judgements: accuracy is
                // undefined; record the client value as unverified.
                match submission.client_accuracy {
                    Some(client) => {
                        if !(0.0..=100.0).contains(&client) {
                            return Err(ScoreRejection::AccuracyOutOfRange(client));
                        }
                        (client, AccuracySource::ClientReported, false)
                    }
                    None => (0.0, AccuracySource::ClientReported, false),
                }
            } else {
                if achieved > maximum {
                    return Err(ScoreRejection::AchievedExceedsMaximum { achieved, maximum });
                }
                let recomputed = 100.0 * achieved as f64 / maximum as f64;
                let client = submission.client_accuracy.unwrap_or(recomputed);
                if !(0.0..=100.0).contains(&client) {
                    return Err(ScoreRejection::AccuracyOutOfRange(client));
                }
                if (client - recomputed).abs() > ACCURACY_TOLERANCE_PP {
                    return Err(ScoreRejection::AccuracyMismatch { client, recomputed });
                }
                // Judgement conservation: every judgement produces
                // exactly one achieved result and one maximum result,
                // so a passed play's totals must match. A violation is
                // insufficient evidence for competitive verification
                // (never a silent acceptance; documented as
                // inconsistent_statistics).
                let conserved = !submission.passed
                    || stats.statistics.total() == stats.maximum_statistics.total();
                (recomputed, AccuracySource::ServerComputed, conserved)
            }
        }
        None => {
            let recomputed = recompute_accuracy(
                submission.ruleset,
                &submission.counts,
                has_score_v2(submission),
            );
            let (accuracy_percent, accuracy_source) = match (submission.client_accuracy, recomputed)
            {
                (None, computed) => {
                    // Stable submissions carry no accuracy: the server
                    // value is authoritative.
                    (computed.unwrap_or(0.0), AccuracySource::ServerComputed)
                }
                (Some(client), Some(recomputed)) if submission.accuracy_cross_checkable => {
                    if !(0.0..=100.0).contains(&client) {
                        return Err(ScoreRejection::AccuracyOutOfRange(client));
                    }
                    if (client - recomputed).abs() > ACCURACY_TOLERANCE_PP {
                        return Err(ScoreRejection::AccuracyMismatch { client, recomputed });
                    }
                    (recomputed, AccuracySource::ServerComputed)
                }
                (Some(client), _) => {
                    // Counts do not fully determine accuracy: record
                    // the client value, unverified.
                    if !(0.0..=100.0).contains(&client) {
                        return Err(ScoreRejection::AccuracyOutOfRange(client));
                    }
                    (client, AccuracySource::ClientReported)
                }
            };
            (accuracy_percent, accuracy_source, true)
        }
    };
    // Defensive: the authoritative value must be finite and in range.
    if !accuracy_percent.is_finite() || !(0.0..=100.0).contains(&accuracy_percent) {
        return Err(ScoreRejection::AccuracyOutOfRange(accuracy_percent));
    }

    // Grade consistency (lazer only): the claimed grade must be
    // compatible with the server-recomputed accuracy under the pinned
    // rank cutoffs (ppy/osu @ 88a1332 ScoreProcessor.RankFromScore and
    // the ruleset overrides). The checks are one-directional bounds
    // derived from the pinned rank functions, so an honest client can
    // never trip them; inflated grade claims are rejected.
    if submission.passed
        && accuracy_source == AccuracySource::ServerComputed
        && matches!(submission.client_kind, ClientKind::Lazer { .. })
    {
        check_grade_consistency(submission, accuracy_percent)?;
    }

    // Competitive eligibility.
    let mut unranked_reason = None;
    if !submission.passed {
        unranked_reason = Some(UnrankedReason::FailedPlay);
    } else if !metadata.is_ranked_like() {
        unranked_reason = Some(UnrankedReason::UnrankedBeatmap);
    } else if accuracy_source == AccuracySource::ClientReported {
        unranked_reason = Some(UnrankedReason::AccuracyUnverified);
    } else if !statistics_conserved {
        unranked_reason = Some(UnrankedReason::InconsistentStatistics);
    } else if !mod_outcome.known {
        unranked_reason = Some(UnrankedReason::UnsupportedMods);
    }

    Ok(ValidatedScore {
        accuracy_percent,
        accuracy_source,
        ranking_category: mod_outcome.category,
        competitive: unranked_reason.is_none(),
        unranked_reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{
        BeatmapStatus, BeatmapsetId, ClientKind, Grade, ModConfiguration, Timestamp,
    };

    const MD5: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn metadata(status: BeatmapStatus) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(75),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: MD5.to_owned(),
            status,
            ruleset: Ruleset::Osu,
            mapper: "mapper".to_owned(),
            title: "title".to_owned(),
            artist: "artist".to_owned(),
            version: "Extra".to_owned(),
            difficulty_rating: 5.0,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 8.0,
            approach_rate: 9.0,
            bpm: 120.0,
            hit_length_ms: 58_000,
            total_length_ms: 61_000,
            count_circles: 40,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: None,
            ranked_date: None,
        }
    }

    fn submission() -> ScoreSubmission {
        ScoreSubmission {
            submission_key: "key-1".to_owned(),
            user_id: UserId::new_trusted(3),
            beatmap_id: BeatmapId::new_trusted(75),
            beatmap_md5: MD5.to_owned(),
            ruleset: Ruleset::Osu,
            mods: ModConfiguration::stable_nomod(),
            client_kind: ClientKind::Stable {
                version: "b20240101".to_owned(),
            },
            counts: HitCounts {
                n300: 900,
                n100: 80,
                n50: 15,
                n_geki: 0,
                n_katu: 0,
                n_miss: 5,
            },
            judgement_stats: None,
            total_score: 1_000_000,
            max_combo: 500,
            perfect: false,
            passed: true,
            grade: Grade::A,
            client_accuracy: None,
            accuracy_cross_checkable: true,
            submitted_at: Timestamp::from_unix(1_700_000_000),
        }
    }

    fn validate(sub: &ScoreSubmission) -> Result<ValidatedScore, ScoreRejection> {
        validate_submission(
            sub,
            &metadata(BeatmapStatus::Ranked),
            UserId::new_trusted(3),
        )
    }

    #[test]
    fn accuracy_formulas_match_reference_values() {
        // osu!: (300*900 + 100*80 + 50*15) / (300*1000)
        let counts = HitCounts {
            n300: 900,
            n100: 80,
            n50: 15,
            n_geki: 0,
            n_katu: 0,
            n_miss: 5,
        };
        let acc = recompute_accuracy(Ruleset::Osu, &counts, false).unwrap();
        assert!((acc - 92.91666666666667).abs() < 1e-9);

        // taiko: (0.5*100 + 300) / 400 = 87.5
        let taiko = HitCounts {
            n300: 300,
            n100: 100,
            n50: 0,
            n_geki: 0,
            n_katu: 0,
            n_miss: 0,
        };
        let acc = recompute_accuracy(Ruleset::Taiko, &taiko, false).unwrap();
        assert!((acc - 87.5).abs() < 1e-9);

        // catch: (300+100+50) / (300+100+50+10+5)
        let catch = HitCounts {
            n300: 300,
            n100: 100,
            n50: 50,
            n_geki: 0,
            n_katu: 10,
            n_miss: 5,
        };
        let acc = recompute_accuracy(Ruleset::Catch, &catch, false).unwrap();
        assert!((acc - 96.77419354838709).abs() < 1e-9);

        // mania (no V2): geki counts as 300.
        let mania = HitCounts {
            n300: 800,
            n100: 20,
            n50: 10,
            n_geki: 100,
            n_katu: 5,
            n_miss: 65,
        };
        let acc = recompute_accuracy(Ruleset::Mania, &mania, false).unwrap();
        let expected = 100.0 * (500.0 + 2000.0 + 1000.0 + 270000.0) / 300000.0;
        assert!((acc - expected).abs() < 1e-9);

        // mania ScoreV2 weights geki at 305.
        let acc_v2 = recompute_accuracy(Ruleset::Mania, &mania, true).unwrap();
        let expected_v2 = 100.0 * (500.0 + 2000.0 + 1000.0 + 240000.0 + 30500.0) / 305000.0;
        assert!((acc_v2 - expected_v2).abs() < 1e-9);

        // Empty counts recompute to None.
        assert_eq!(
            recompute_accuracy(Ruleset::Osu, &HitCounts::default(), false),
            None
        );
    }

    #[test]
    fn valid_stable_submission_is_competitive() {
        let outcome = validate(&submission()).unwrap();
        assert!(outcome.competitive);
        assert_eq!(outcome.unranked_reason, None);
        assert_eq!(outcome.accuracy_source, AccuracySource::ServerComputed);
        assert_eq!(outcome.ranking_category, RankingCategory::Vanilla);
        assert!((outcome.accuracy_percent - 92.91666666666667).abs() < 1e-9);
    }

    #[test]
    fn ownership_is_enforced() {
        assert!(matches!(
            validate_submission(
                &submission(),
                &metadata(BeatmapStatus::Ranked),
                UserId::new_trusted(4)
            ),
            Err(ScoreRejection::OwnershipMismatch { .. })
        ));
    }

    #[test]
    fn beatmap_identity_is_verified() {
        let mut sub = submission();
        sub.beatmap_md5 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned();
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::BeatmapIdentityMismatch { .. })
        ));

        let mut sub = submission();
        sub.beatmap_id = BeatmapId::new_trusted(76);
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::BeatmapIdMismatch { .. })
        ));

        let mut sub = submission();
        sub.ruleset = Ruleset::Taiko;
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::RulesetMismatch { .. })
        ));
    }

    #[test]
    fn failed_plays_and_unranked_maps_are_accepted_unranked() {
        let mut sub = submission();
        sub.passed = false;
        sub.grade = Grade::F;
        let outcome = validate(&sub).unwrap();
        assert!(!outcome.competitive);
        assert_eq!(outcome.unranked_reason, Some(UnrankedReason::FailedPlay));

        let outcome = validate_submission(
            &submission(),
            &metadata(BeatmapStatus::Pending),
            UserId::new_trusted(3),
        )
        .unwrap();
        assert!(!outcome.competitive);
        assert_eq!(
            outcome.unranked_reason,
            Some(UnrankedReason::UnrankedBeatmap)
        );
    }

    #[test]
    fn statistics_sanity_is_enforced() {
        let mut sub = submission();
        sub.counts = HitCounts::default();
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::EmptyStatistics)
        ));

        let mut sub = submission();
        sub.max_combo = 100_000;
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::ComboExceedsHits { .. })
        ));

        let mut sub = submission();
        sub.perfect = true;
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::PerfectWithMisses)
        ));

        let mut sub = submission();
        sub.total_score = 0;
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::NonPositiveScore)
        ));
    }

    #[test]
    fn lazer_accuracy_is_cross_checked_when_determinable() {
        let mut sub = submission();
        sub.client_kind = ClientKind::Lazer {
            version: "2024.1".to_owned(),
        };
        // Correct value.
        sub.client_accuracy = Some(92.91666666666667);
        let outcome = validate(&sub).unwrap();
        assert_eq!(outcome.accuracy_source, AccuracySource::ServerComputed);
        assert!(outcome.competitive);

        // Tampered value.
        sub.client_accuracy = Some(100.0);
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::AccuracyMismatch { .. })
        ));

        // Out of range.
        sub.client_accuracy = Some(120.0);
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::AccuracyOutOfRange(_))
        ));
    }

    #[test]
    fn unverifiable_lazer_accuracy_is_recorded_but_not_competitive() {
        let mut sub = submission();
        sub.client_kind = ClientKind::Lazer {
            version: "2024.1".to_owned(),
        };
        sub.client_accuracy = Some(98.5);
        sub.accuracy_cross_checkable = false; // slider-tick statistics present
        let outcome = validate(&sub).unwrap();
        assert_eq!(outcome.accuracy_source, AccuracySource::ClientReported);
        assert_eq!(outcome.accuracy_percent, 98.5);
        assert!(!outcome.competitive);
        assert_eq!(
            outcome.unranked_reason,
            Some(UnrankedReason::AccuracyUnverified)
        );
    }

    #[test]
    fn relax_scores_are_competitive_in_their_category() {
        let mut sub = submission();
        sub.mods = ModConfiguration::Stable {
            legacy_bits: nagoya_domain::legacy_bits::RELAX,
        };
        let outcome = validate(&sub).unwrap();
        assert!(outcome.competitive);
        assert_eq!(outcome.ranking_category, RankingCategory::Relax);
    }

    // --- Lazer full-statistics validation (v0.4.1) ---
    //
    // Differential fixtures: expected accuracies are hand-computed from
    // the pinned judgement-weight tables (ppy/osu @ 88a1332
    // ScoreProcessor.GetBaseScoreForResult + ruleset overrides), not
    // from the implementation under test.

    /// `client_accuracy` is in percent (0-100), matching the domain
    /// convention (the gateway converts the client's 0-1 fraction).
    fn lazer_submission(
        statistics: &[(&str, u32)],
        maximum: &[(&str, u32)],
        client_accuracy_percent: f64,
        grade: Grade,
        max_combo: u32,
    ) -> ScoreSubmission {
        use nagoya_domain::{JudgementStatistics, LazerJudgementStats};
        use std::collections::HashMap;
        let to_stats = |pairs: &[(&str, u32)]| {
            let map: HashMap<String, u64> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), u64::from(*v)))
                .collect();
            let (stats, complete) = JudgementStatistics::from_wire_map(&map);
            assert!(complete);
            stats
        };
        let stats = to_stats(statistics);
        let max = to_stats(maximum);
        let mut sub = submission();
        sub.client_kind = ClientKind::Lazer {
            version: "2026.1".to_owned(),
        };
        sub.mods = ModConfiguration::Lazer {
            acronyms: Vec::new(),
        };
        sub.counts = HitCounts {
            n300: stats.great,
            n100: stats.ok,
            n50: stats.meh,
            n_geki: stats.perfect,
            n_katu: stats.good,
            n_miss: stats.miss,
        };
        sub.judgement_stats = Some(LazerJudgementStats {
            statistics: stats,
            maximum_statistics: max,
            complete: true,
        });
        sub.client_accuracy = Some(client_accuracy_percent);
        sub.grade = grade;
        sub.max_combo = max_combo;
        sub
    }

    #[test]
    fn lazer_tick_play_is_server_verified_competitive() {
        // 100 circles + 10 tails + 20 large ticks; achieved 90 great,
        // 10 ok, 8 tails, 15 ticks. Missed tails record as
        // large_tick_miss (pinned ValidateHitResultPair: the only valid
        // minimum for SliderTailHit), so 2 tail misses + 5 tick misses
        // = 7 large_tick_miss.
        // weights: max = 100*300 + 10*150 + 20*30 = 32100
        //          acc = 90*300 + 10*100 + 8*150 + 15*30 = 29650
        let expected = 100.0 * 29650.0 / 32100.0;
        let sub = lazer_submission(
            &[
                ("great", 90),
                ("ok", 10),
                ("slider_tail_hit", 8),
                ("large_tick_hit", 15),
                ("large_tick_miss", 7),
            ],
            &[
                ("great", 100),
                ("slider_tail_hit", 10),
                ("large_tick_hit", 20),
            ],
            expected,
            Grade::A,
            90,
        );
        let outcome = validate(&sub).unwrap();
        assert!(outcome.competitive);
        assert_eq!(outcome.accuracy_source, AccuracySource::ServerComputed);
        assert!((outcome.accuracy_percent - expected).abs() < 1e-9);
    }

    #[test]
    fn lazer_tampered_accuracy_is_rejected() {
        let sub = lazer_submission(
            &[("great", 90), ("ok", 10)],
            &[("great", 100)],
            100.0, // claims 100% but the statistics say 93.33%
            Grade::A,
            90,
        );
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::AccuracyMismatch { .. })
        ));
    }

    #[test]
    fn lazer_achieved_weight_beyond_maximum_is_rejected() {
        // Tick hits the maximum statistics do not contain.
        let sub = lazer_submission(
            &[("great", 100), ("large_tick_hit", 50)],
            &[("great", 100)],
            100.0,
            Grade::X,
            100,
        );
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::AchievedExceedsMaximum { .. })
        ));
    }

    #[test]
    fn lazer_conservation_violation_is_accepted_unranked() {
        // Passed play whose achieved and maximum judgement totals
        // differ: insufficient evidence, never competitive.
        let expected = 100.0 * 90.0 * 300.0 / (100.0 * 300.0);
        let sub = lazer_submission(&[("great", 90)], &[("great", 100)], expected, Grade::A, 90);
        let outcome = validate(&sub).unwrap();
        assert!(!outcome.competitive);
        assert_eq!(
            outcome.unranked_reason,
            Some(UnrankedReason::InconsistentStatistics)
        );
        assert_eq!(outcome.accuracy_source, AccuracySource::ServerComputed);
    }

    #[test]
    fn lazer_inflated_grade_is_rejected() {
        // Claiming SS on osu! with 99% accuracy: the pinned
        // RankFromScore requires exactly 100% for X.
        let honest = 100.0 * (99.0 * 300.0 + 100.0) / (100.0 * 300.0);
        let sub = lazer_submission(
            &[("great", 99), ("ok", 1)],
            &[("great", 100)],
            honest,
            Grade::X,
            99,
        );
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::GradeAccuracyMismatch { .. })
        ));

        // Claiming S with a miss on osu! (pinned downgrade S→A).
        let expected = 100.0 * (99.0 * 300.0) / (100.0 * 300.0);
        let sub = lazer_submission(
            &[("great", 99), ("miss", 1)],
            &[("great", 100)],
            expected,
            Grade::S,
            99,
        );
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::GradeAccuracyMismatch { .. })
        ));

        // The honest rank for that play (A) is accepted.
        let sub = lazer_submission(
            &[("great", 99), ("miss", 1)],
            &[("great", 100)],
            expected,
            Grade::A,
            99,
        );
        assert!(validate(&sub).unwrap().competitive);
    }

    #[test]
    fn lazer_mania_grade_semantics() {
        // Mania X at ~99% with only perfect/great results is honest
        // (pinned ManiaScoreProcessor upgrades S→X without
        // good/ok/meh/miss).
        let mania_metadata = || {
            let mut m = metadata(BeatmapStatus::Ranked);
            m.ruleset = Ruleset::Mania;
            m
        };
        let expected = 100.0 * (50.0 * 305.0 + 50.0 * 300.0) / (100.0 * 305.0);
        let mut sub = lazer_submission(
            &[("perfect", 50), ("great", 50)],
            &[("perfect", 100)],
            expected,
            Grade::X,
            100,
        );
        sub.ruleset = Ruleset::Mania;
        sub.counts.n_geki = 50;
        sub.counts.n300 = 50;
        let outcome = validate_submission(&sub, &mania_metadata(), UserId::new_trusted(3)).unwrap();
        assert!(outcome.competitive, "mania X at {expected}% is honest");

        // Mania X with a good result is dishonest (pinned upgrade
        // requires no good/ok/meh/miss).
        let expected = 100.0 * (50.0 * 305.0 + 49.0 * 300.0 + 200.0) / (100.0 * 305.0);
        let mut sub = lazer_submission(
            &[("perfect", 50), ("great", 49), ("good", 1)],
            &[("perfect", 100)],
            expected,
            Grade::X,
            100,
        );
        sub.ruleset = Ruleset::Mania;
        assert!(matches!(
            validate_submission(&sub, &mania_metadata(), UserId::new_trusted(3)),
            Err(ScoreRejection::GradeAccuracyMismatch { .. })
        ));
    }

    #[test]
    fn lazer_combo_bound_uses_maximum_statistics() {
        // Tick and tail judgements increase the combo in lazer; the
        // bound comes from the maximum statistics, not the mapped
        // circle counts.
        let expected = 100.0 * (100.0 * 300.0 + 20.0 * 30.0 + 10.0 * 150.0)
            / (100.0 * 300.0 + 20.0 * 30.0 + 10.0 * 150.0);
        let sub = lazer_submission(
            &[
                ("great", 100),
                ("large_tick_hit", 20),
                ("slider_tail_hit", 10),
            ],
            &[
                ("great", 100),
                ("large_tick_hit", 20),
                ("slider_tail_hit", 10),
            ],
            expected,
            Grade::X,
            130, // 100 circles + 20 ticks + 10 tails
        );
        assert!(validate(&sub).unwrap().competitive);

        // One more than the combo-increasing judgements is impossible.
        let mut sub = lazer_submission(&[("great", 100)], &[("great", 100)], 100.0, Grade::X, 101);
        sub.judgement_stats.as_mut().unwrap().statistics.great = 100;
        assert!(matches!(
            validate(&sub),
            Err(ScoreRejection::ComboExceedsHits { .. })
        ));
    }

    #[test]
    fn lazer_unknown_statistic_keys_fall_back_to_unverified() {
        use nagoya_domain::{JudgementStatistics, LazerJudgementStats};
        use std::collections::HashMap;
        let mut map = HashMap::new();
        map.insert("great".to_owned(), 100u64);
        map.insert("future_result".to_owned(), 1u64);
        let (statistics, complete) = JudgementStatistics::from_wire_map(&map);
        assert!(!complete);
        let mut max_map = HashMap::new();
        max_map.insert("great".to_owned(), 100u64);
        let (maximum_statistics, _) = JudgementStatistics::from_wire_map(&max_map);
        let mut sub = lazer_submission(&[("great", 100)], &[("great", 100)], 100.0, Grade::X, 100);
        sub.judgement_stats = Some(LazerJudgementStats {
            statistics,
            maximum_statistics,
            complete: false,
        });
        sub.accuracy_cross_checkable = false;
        let outcome = validate(&sub).unwrap();
        assert_eq!(outcome.accuracy_source, AccuracySource::ClientReported);
        assert!(!outcome.competitive);
        assert_eq!(
            outcome.unranked_reason,
            Some(UnrankedReason::AccuracyUnverified)
        );
    }
}
