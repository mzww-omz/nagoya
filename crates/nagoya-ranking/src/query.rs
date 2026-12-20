//! Ranking query types and global aggregation formulas.

use nagoya_domain::{BeatmapId, RankingCategory, RankingPartition, Ruleset};

use crate::page::PageRequest;

/// How many best performances contribute to a player's global totals.
pub const GLOBAL_BEST_LIMIT: usize = 100;

/// A beatmap leaderboard query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaderboardQuery {
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    pub category: RankingCategory,
    pub partition: RankingPartition,
    pub page: PageRequest,
}

impl LeaderboardQuery {
    /// Create a query, rejecting category/ruleset combinations that are
    /// not enabled.
    pub fn new(
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        page: PageRequest,
    ) -> Option<Self> {
        category.supports(ruleset).then_some(Self {
            beatmap_id,
            ruleset,
            category,
            partition,
            page,
        })
    }
}

/// The weighting factor applied to the i-th best performance.
const WEIGHT: f64 = 0.95;

/// The bonus pp coefficient (official-style formula, community-verified
/// via bancho.py `app/services/score_submission.py`).
const BONUS_COEFFICIENT: f64 = 416.6667;

/// The bonus pp decay base.
const BONUS_BASE: f64 = 0.9994;

/// Aggregate a player's global pp from their best performances,
/// ordered by pp descending (at most [`GLOBAL_BEST_LIMIT`] considered).
///
/// Formula (community-verified via bancho.py, mirroring the official
/// weighting): `sum(pp_i * 0.95^i) + 416.6667 * (1 - 0.9994^n)`.
pub fn weighted_pp(best_pps_desc: &[f64]) -> f64 {
    let considered = &best_pps_desc[..best_pps_desc.len().min(GLOBAL_BEST_LIMIT)];
    let weighted: f64 = considered
        .iter()
        .enumerate()
        .map(|(i, pp)| pp * WEIGHT.powi(i as i32))
        .sum();
    let n = considered.len();
    if n == 0 {
        return 0.0;
    }
    let bonus = BONUS_COEFFICIENT * (1.0 - BONUS_BASE.powi(n as i32));
    weighted + bonus
}

/// Aggregate a player's weighted accuracy (percent) from their best
/// performances, ordered by pp descending, paired with their
/// accuracies. Weights match [`weighted_pp`]; the result is normalized
/// by the sum of weights (community-verified via bancho.py).
pub fn weighted_accuracy(best_desc: &[(f64, f64)]) -> f64 {
    let considered = &best_desc[..best_desc.len().min(GLOBAL_BEST_LIMIT)];
    if considered.is_empty() {
        return 0.0;
    }
    let mut weighted_sum = 0.0;
    let mut weight_sum = 0.0;
    for (i, (_, accuracy)) in considered.iter().enumerate() {
        let weight = WEIGHT.powi(i as i32);
        weighted_sum += accuracy * weight;
        weight_sum += weight;
    }
    weighted_sum / weight_sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::BeatmapId;

    #[test]
    fn weighted_pp_matches_reference_formula() {
        // Single score: pp + bonus(1) = pp + 416.6667 * (1 - 0.9994).
        let total = weighted_pp(&[100.0]);
        let expected = 100.0 + 416.6667 * (1.0 - 0.9994f64.powi(1));
        assert!((total - expected).abs() < 1e-9);

        // Two scores: 100 + 200*0.95 + bonus(2).
        let total = weighted_pp(&[200.0, 100.0]);
        let expected = 200.0 + 100.0 * 0.95 + 416.6667 * (1.0 - 0.9994f64.powi(2));
        assert!((total - expected).abs() < 1e-9);

        // Empty input aggregates to zero.
        assert_eq!(weighted_pp(&[]), 0.0);

        // Only the top 100 performances count.
        let many: Vec<f64> = (0..200).map(|i| 1000.0 - i as f64).collect();
        let capped = weighted_pp(&many);
        let manual: f64 = many[..100]
            .iter()
            .enumerate()
            .map(|(i, pp)| pp * 0.95f64.powi(i as i32))
            .sum::<f64>()
            + 416.6667 * (1.0 - 0.9994f64.powi(100));
        assert!((capped - manual).abs() < 1e-6);
    }

    #[test]
    fn weighted_accuracy_is_normalized() {
        // Single score: accuracy unchanged.
        assert!((weighted_accuracy(&[(100.0, 98.5)]) - 98.5).abs() < 1e-9);
        // Two scores: (99*1 + 97*0.95) / (1 + 0.95).
        let acc = weighted_accuracy(&[(200.0, 99.0), (100.0, 97.0)]);
        let expected = (99.0 + 97.0 * 0.95) / (1.0 + 0.95);
        assert!((acc - expected).abs() < 1e-9);
        assert_eq!(weighted_accuracy(&[]), 0.0);
    }

    #[test]
    fn leaderboard_queries_reject_unsupported_categories() {
        let page = PageRequest::first();
        let id = BeatmapId::new_trusted(75);
        assert!(LeaderboardQuery::new(
            id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            page
        )
        .is_some());
        assert!(LeaderboardQuery::new(
            id,
            Ruleset::Osu,
            RankingCategory::Relax,
            RankingPartition::Stable,
            page
        )
        .is_some());
        assert!(LeaderboardQuery::new(
            id,
            Ruleset::Osu,
            RankingCategory::Autopilot,
            RankingPartition::Lazer,
            page
        )
        .is_some());
        // Relax is not enabled for mania; Autopilot only for osu!.
        assert!(LeaderboardQuery::new(
            id,
            Ruleset::Mania,
            RankingCategory::Relax,
            RankingPartition::Stable,
            page
        )
        .is_none());
        assert!(LeaderboardQuery::new(
            id,
            Ruleset::Taiko,
            RankingCategory::Autopilot,
            RankingPartition::Stable,
            page
        )
        .is_none());
    }
}

/// Reduce a player's competitive scores to their best per beatmap,
/// ordered best first — the input to global aggregation (a beatmap
/// contributes at most one performance to a player's totals).
pub fn best_per_beatmap(
    mut scores: Vec<nagoya_domain::Score>,
    category: RankingCategory,
) -> Vec<nagoya_domain::Score> {
    scores.sort_by(|a, b| crate::ordering::compare_scores(a, b, category));
    let mut seen = std::collections::HashSet::new();
    scores
        .into_iter()
        .filter(|score| seen.insert(score.beatmap_id))
        .take(GLOBAL_BEST_LIMIT)
        .collect()
}

#[cfg(test)]
mod best_per_beatmap_tests {
    use super::*;
    use nagoya_domain::{
        AccuracySource, ClientKind, Grade, HitCounts, ModConfiguration, PerformanceAttributes,
        Score, ScoreId, Timestamp, UserId,
    };

    fn score(id: u64, beatmap: u64, pp: f64) -> Score {
        Score {
            id: ScoreId(id),
            user_id: UserId::new_trusted(3),
            beatmap_id: BeatmapId::new_trusted(beatmap),
            ruleset: Ruleset::Osu,
            mods: ModConfiguration::stable_nomod(),
            ranking_category: RankingCategory::Vanilla,
            client_kind: ClientKind::Stable {
                version: "b20240101".to_owned(),
            },
            submission_key: format!("key-{id}"),
            counts: HitCounts::default(),
            judgement_stats: None,
            grade: Grade::S,
            passed: true,
            perfect: false,
            client_total_score: 1000,
            client_accuracy: None,
            client_max_combo: 100,
            accuracy_percent: 99.0,
            accuracy_source: AccuracySource::ServerComputed,
            competitive: true,
            unranked_reason: None,
            performance: Some(PerformanceAttributes {
                pp,
                algorithm_version: "rosu-pp/4.0.1".to_owned(),
                inputs_digest: "d".to_owned(),
            }),
            replay: None,
            submitted_at: Timestamp::from_unix(100),
        }
    }

    #[test]
    fn keeps_only_the_best_score_per_beatmap() {
        let scores = vec![
            score(1, 75, 100.0),
            score(2, 75, 250.0), // better score on the same beatmap
            score(3, 76, 150.0),
        ];
        let best = best_per_beatmap(scores, RankingCategory::Vanilla);
        assert_eq!(best.len(), 2);
        assert_eq!(
            best[0].id,
            ScoreId(2),
            "best per beatmap, ordered best first"
        );
        assert_eq!(best[1].id, ScoreId(3));
    }
}
