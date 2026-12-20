//! Submission validation: identity, ownership, statistics and accuracy.

use nagoya_domain::{BeatmapId, BeatmapMetadata, RankingCategory, Ruleset, UserId};
use thiserror::Error;

use crate::mods::validate_mods;
use crate::submission::{ScoreSubmission, ValidatedScore};
use nagoya_domain::{AccuracySource, HitCounts, UnrankedReason};

/// Tolerance for the client-reported vs server-recomputed accuracy
/// cross-check, in percentage points. Lazer reports full-precision
/// accuracy, so the tolerance only absorbs floating-point noise while
/// still catching tampering.
pub const ACCURACY_TOLERANCE_PP: f64 = 0.01;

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
    // Combo cannot exceed the counted judgements (mania combo is not
    // meaningful and not checked).
    if submission.ruleset != Ruleset::Mania {
        let hits = submission.counts.total(submission.ruleset);
        if submission.max_combo > hits {
            return Err(ScoreRejection::ComboExceedsHits {
                combo: submission.max_combo,
                hits,
            });
        }
    }

    // Accuracy: recompute server-side whenever the counts determine it.
    let recomputed = recompute_accuracy(
        submission.ruleset,
        &submission.counts,
        has_score_v2(submission),
    );
    let (accuracy_percent, accuracy_source) = match (submission.client_accuracy, recomputed) {
        (None, computed) => {
            // Stable submissions carry no accuracy: the server value is
            // authoritative.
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
            // Counts do not fully determine accuracy (lazer slider-tick
            // scoring): record the client value, unverified.
            if !(0.0..=100.0).contains(&client) {
                return Err(ScoreRejection::AccuracyOutOfRange(client));
            }
            (client, AccuracySource::ClientReported)
        }
    };
    // Defensive: the authoritative value must be finite and in range.
    if !accuracy_percent.is_finite() || !(0.0..=100.0).contains(&accuracy_percent) {
        return Err(ScoreRejection::AccuracyOutOfRange(accuracy_percent));
    }

    // Competitive eligibility.
    let mut unranked_reason = None;
    if !submission.passed {
        unranked_reason = Some(UnrankedReason::FailedPlay);
    } else if !metadata.is_ranked_like() {
        unranked_reason = Some(UnrankedReason::UnrankedBeatmap);
    } else if accuracy_source == AccuracySource::ClientReported {
        unranked_reason = Some(UnrankedReason::AccuracyUnverified);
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
}
