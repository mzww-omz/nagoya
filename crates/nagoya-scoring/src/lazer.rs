//! Lazer judgement-weight accuracy recomputation.
//!
//! Evidence: ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`
//! (pinned reference, `docs/references.md`):
//!
//! - `osu.Game/Rulesets/Scoring/ScoreProcessor.cs`
//!   `GetBaseScoreForResult` — the base score weights;
//!   `ApplyResultInternal`/`updateScore` —
//!   `Accuracy = currentBaseScore / currentMaximumBaseScore`, where the
//!   numerator accumulates `GetBaseScoreForResult(result.Type)` for
//!   every applied result whose type `AffectsAccuracy()`, and the
//!   denominator accumulates `GetBaseScoreForResult(judgement.MaxResult)`
//!   for every judgement whose maximum result affects accuracy.
//! - `osu.Game.Rulesets.Taiko/Scoring/TaikoScoreProcessor.cs`
//!   `GetBaseScoreForResult` — overrides `Ok` to 150.
//! - `osu.Game.Rulesets.Catch/Scoring/CatchScoreProcessor.cs`
//!   `GetBaseScoreForResult` — overrides `Great`, `LargeTickHit`,
//!   `SmallTickHit` to 300 and `LargeBonus` to 200.
//! - `osu.Game.Rulesets.Mania/Scoring/ManiaScoreProcessor.cs`
//!   `GetBaseScoreForResult` — overrides `Perfect` to 305.
//! - `osu.Game/Rulesets/Scoring/HitResult.cs` `HitResultExtensions` —
//!   which results affect accuracy (mirrored in
//!   [`JudgementResult::affects_accuracy`]).
//! - `osu.Game/Online/API/Requests/Responses/SoloScoreInfo.cs`
//!   `ForSubmission` — the client submits both `statistics` (achieved
//!   results) and `maximum_statistics` (the all-max simulation counts,
//!   `ScoreProcessor.MaximumResultCounts`), which together determine
//!   the accuracy exactly:
//!
//!   ```text
//!   accuracy = Σ_r weight(r) · statistics[r]
//!              ─────────────────────────────────────
//!              Σ_r weight(r) · maximum_statistics[r]
//!   ```
//!
//!   summed over accuracy-affecting results `r`.
//!
//! The weights are properties of the ruleset's `ScoreProcessor`, not of
//! the played mods: the pinned mods implementing
//! `IApplicableToScoreProcessor` (`ModHidden`, `ModFlashlight`,
//! `ModNoScope`, `ModMuted`, `ModAccuracyChallenge`) only bind to or
//! observe the processor and adjust ranks — none change base weights.
//! Mod-affected judgement maxima are already reflected in the
//! client-submitted `maximum_statistics`.

use nagoya_domain::{JudgementResult, JudgementStatistics, Ruleset};

/// The base score weight of a judgement result for a ruleset
/// (`ScoreProcessor.GetBaseScoreForResult` plus the ruleset overrides
/// cited above). Results not listed in the pinned switches weigh 0.
pub fn base_score(ruleset: Ruleset, result: JudgementResult) -> u32 {
    // Ruleset-specific overrides first (they shadow the defaults).
    match ruleset {
        Ruleset::Taiko if result == JudgementResult::Ok => return 150,
        Ruleset::Catch
            if matches!(
                result,
                JudgementResult::Great
                    | JudgementResult::LargeTickHit
                    | JudgementResult::SmallTickHit
            ) =>
        {
            return 300;
        }
        Ruleset::Catch if result == JudgementResult::LargeBonus => return 200,
        Ruleset::Mania if result == JudgementResult::Perfect => return 305,
        _ => {}
    }
    // ScoreProcessor.GetBaseScoreForResult defaults.
    match result {
        JudgementResult::SmallTickHit => 10,
        JudgementResult::LargeTickHit => 30,
        JudgementResult::SliderTailHit => 150,
        JudgementResult::Meh => 50,
        JudgementResult::Ok => 100,
        JudgementResult::Good => 200,
        JudgementResult::Great | JudgementResult::Perfect => 300,
        JudgementResult::SmallBonus => 10,
        JudgementResult::LargeBonus => 50,
        _ => 0,
    }
}

/// The weighted base-score sum of a statistics dictionary over
/// accuracy-affecting results.
fn accuracy_weighted_sum(ruleset: Ruleset, stats: &JudgementStatistics) -> u64 {
    JudgementResult::ALL
        .iter()
        .filter(|r| r.affects_accuracy())
        .map(|r| u64::from(base_score(ruleset, *r)) * u64::from(stats.get(*r)))
        .sum()
}

/// The achieved and maximum accuracy weight sums of a play
/// (`currentBaseScore` and `currentMaximumBaseScore` in the pinned
/// `ScoreProcessor`). The accuracy is `achieved / maximum`; `maximum`
/// is 0 when no accuracy-affecting judgements exist.
pub fn accuracy_weight_sums(
    ruleset: Ruleset,
    statistics: &JudgementStatistics,
    maximum_statistics: &JudgementStatistics,
) -> (u64, u64) {
    (
        accuracy_weighted_sum(ruleset, statistics),
        accuracy_weighted_sum(ruleset, maximum_statistics),
    )
}

/// Recompute a lazer play's accuracy (percent, 0–100) from the
/// submitted achieved and maximum statistics.
///
/// Returns `None` when the maximum statistics carry no accuracy weight
/// (no accuracy-affecting judgements — accuracy is undefined, mirroring
/// the client's `currentMaximumBaseScore > 0 ? … : 1` guard which
/// reports 100% for empty plays; Nagoya refuses to invent a value).
pub fn recompute_lazer_accuracy(
    ruleset: Ruleset,
    statistics: &JudgementStatistics,
    maximum_statistics: &JudgementStatistics,
) -> Option<f64> {
    let (achieved, maximum) = accuracy_weight_sums(ruleset, statistics, maximum_statistics);
    if maximum == 0 {
        return None;
    }
    Some(100.0 * achieved as f64 / maximum as f64)
}

/// The results whose judgements can increase the combo
/// (`HitResultExtensions.IncreasesCombo` kinds). Used for the
/// max-combo upper-bound consistency check: a play's max combo can
/// never exceed the number of combo-increasing judgements, which the
/// maximum statistics count exactly (every judgement contributes its
/// maximum result once).
pub const COMBO_INCREASING_RESULTS: &[JudgementResult] = &[
    JudgementResult::Meh,
    JudgementResult::Ok,
    JudgementResult::Good,
    JudgementResult::Great,
    JudgementResult::Perfect,
    JudgementResult::LargeTickHit,
    JudgementResult::SliderTailHit,
    JudgementResult::LegacyComboIncrease,
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn stats(pairs: &[(&str, u32)]) -> JudgementStatistics {
        let map: HashMap<String, u64> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), u64::from(*v)))
            .collect();
        let (stats, complete) = JudgementStatistics::from_wire_map(&map);
        assert!(complete);
        stats
    }

    #[test]
    fn base_scores_match_pinned_reference() {
        // ScoreProcessor defaults.
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Great), 300);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Perfect), 300);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Ok), 100);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Meh), 50);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Good), 200);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::SmallTickHit), 10);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::LargeTickHit), 30);
        assert_eq!(
            base_score(Ruleset::Osu, JudgementResult::SliderTailHit),
            150
        );
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::Miss), 0);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::SmallTickMiss), 0);
        assert_eq!(base_score(Ruleset::Osu, JudgementResult::LargeTickMiss), 0);
        // Taiko: Ok = 150.
        assert_eq!(base_score(Ruleset::Taiko, JudgementResult::Ok), 150);
        assert_eq!(base_score(Ruleset::Taiko, JudgementResult::Great), 300);
        // Catch: great/large/small tick hits = 300, large bonus = 200.
        assert_eq!(base_score(Ruleset::Catch, JudgementResult::Great), 300);
        assert_eq!(
            base_score(Ruleset::Catch, JudgementResult::LargeTickHit),
            300
        );
        assert_eq!(
            base_score(Ruleset::Catch, JudgementResult::SmallTickHit),
            300
        );
        assert_eq!(base_score(Ruleset::Catch, JudgementResult::LargeBonus), 200);
        assert_eq!(base_score(Ruleset::Catch, JudgementResult::Ok), 100);
        // Mania: Perfect = 305.
        assert_eq!(base_score(Ruleset::Mania, JudgementResult::Perfect), 305);
        assert_eq!(base_score(Ruleset::Mania, JudgementResult::Great), 300);
    }

    #[test]
    fn osu_accuracy_with_slider_ticks() {
        // Synthetic osu! play: 100 circles (great max 300 each),
        // 10 slider tails (slider_tail_hit max 150 each), 20 large
        // ticks (large_tick_hit max 30 each). Achieved: 90 great,
        // 10 ok (circles), 8 tails hit + 2 large tick misses on tails,
        // 15 large ticks hit + 5 missed.
        let maximum = stats(&[
            ("great", 100),
            ("slider_tail_hit", 10),
            ("large_tick_hit", 20),
        ]);
        let achieved = stats(&[
            ("great", 90),
            ("ok", 10),
            ("slider_tail_hit", 8),
            ("large_tick_miss", 2),
            ("large_tick_hit", 15),
            ("large_tick_miss", 5),
        ]);
        // denominator = 100*300 + 10*150 + 20*30 = 30000+1500+600 = 32100
        // numerator   = 90*300 + 10*100 + 8*150 + 15*30 = 27000+1000+1200+450 = 29650
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        let expected = 100.0 * 29650.0 / 32100.0;
        assert!(
            (acc - expected).abs() < 1e-9,
            "acc={acc} expected={expected}"
        );
    }

    #[test]
    fn perfect_play_is_100_percent() {
        let maximum = stats(&[
            ("great", 40),
            ("slider_tail_hit", 5),
            ("large_tick_hit", 12),
        ]);
        let achieved = stats(&[
            ("great", 40),
            ("slider_tail_hit", 5),
            ("large_tick_hit", 12),
        ]);
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        assert!((acc - 100.0).abs() < 1e-9);
    }

    #[test]
    fn all_missed_play_is_zero() {
        let maximum = stats(&[("great", 10)]);
        let achieved = stats(&[("miss", 10)]);
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        assert!((acc - 0.0).abs() < 1e-9);
    }

    #[test]
    fn taiko_ok_weight_applies() {
        // Taiko: great=300, ok=150. 3 great + 1 ok achieved of 4 great max:
        // (3*300 + 1*150) / (4*300) = 1050/1200 = 87.5%
        let maximum = stats(&[("great", 4)]);
        let achieved = stats(&[("great", 3), ("ok", 1)]);
        let acc = recompute_lazer_accuracy(Ruleset::Taiko, &achieved, &maximum).unwrap();
        assert!((acc - 87.5).abs() < 1e-9);
    }

    #[test]
    fn catch_weights_apply() {
        // Catch: great/large_tick_hit/small_tick_hit all weigh 300.
        // max: 2 great + 1 large tick + 1 small tick = 4*300 = 1200
        // achieved: 2 great + 1 large tick hit + 1 small tick miss = 900 → 75%
        let maximum = stats(&[("great", 2), ("large_tick_hit", 1), ("small_tick_hit", 1)]);
        let achieved = stats(&[("great", 2), ("large_tick_hit", 1), ("small_tick_miss", 1)]);
        let acc = recompute_lazer_accuracy(Ruleset::Catch, &achieved, &maximum).unwrap();
        assert!((acc - 75.0).abs() < 1e-9);
    }

    #[test]
    fn mania_perfect_weighs_305() {
        // Mania: perfect=305, great=300. max: 2 perfect = 610.
        // achieved: 1 perfect + 1 great = 605 → 605/610 ≈ 99.1803%
        let maximum = stats(&[("perfect", 2)]);
        let achieved = stats(&[("perfect", 1), ("great", 1)]);
        let acc = recompute_lazer_accuracy(Ruleset::Mania, &achieved, &maximum).unwrap();
        let expected = 100.0 * 605.0 / 610.0;
        assert!((acc - expected).abs() < 1e-9);
    }

    #[test]
    fn bonus_results_do_not_affect_accuracy() {
        // Bonus hits add score but not accuracy weight.
        let maximum = stats(&[("great", 10), ("large_bonus", 5)]);
        let achieved = stats(&[("great", 10), ("large_bonus", 5)]);
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        assert!((acc - 100.0).abs() < 1e-9);

        // Missing a bonus changes nothing either.
        let achieved = stats(&[("great", 10), ("ignore_miss", 5)]);
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        assert!((acc - 100.0).abs() < 1e-9);
    }

    #[test]
    fn empty_maximum_statistics_is_undefined() {
        let maximum = stats(&[]);
        let achieved = stats(&[]);
        assert_eq!(
            recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum),
            None
        );
        // Only non-accuracy results in the maximum (e.g. all bonus).
        let maximum = stats(&[("small_bonus", 3)]);
        assert_eq!(
            recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum),
            None
        );
    }

    #[test]
    fn achieved_cannot_exceed_maximum_weight() {
        // A tampered submission claiming more weighted hits than the
        // maximum yields > 100%; callers must reject it (the function
        // itself reports the raw ratio).
        let maximum = stats(&[("great", 1)]);
        let achieved = stats(&[("great", 2)]);
        let acc = recompute_lazer_accuracy(Ruleset::Osu, &achieved, &maximum).unwrap();
        assert!(acc > 100.0);
    }
}
