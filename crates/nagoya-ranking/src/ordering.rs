//! Deterministic score ordering for leaderboards.

use std::cmp::Ordering;

use nagoya_domain::{RankingCategory, Score};

/// Compare two scores for leaderboard ordering (best first).
///
/// The ordering is a **total order** — ties are impossible:
///
/// - **Vanilla**: server-computed pp descending (scores without pp
///   sort last), then total score descending, then accuracy
///   descending, then submission time ascending, then score ID
///   ascending.
/// - **Relax/Autopilot**: no official performance model exists, so
///   these categories order by total score descending, then accuracy
///   descending, then submission time ascending, then score ID
///   ascending. Vanilla pp formulas are never applied to assist
///   categories.
pub fn compare_scores(a: &Score, b: &Score, category: RankingCategory) -> Ordering {
    match category {
        RankingCategory::Vanilla => {
            let pp_a = a.performance.as_ref().map(|p| p.pp);
            let pp_b = b.performance.as_ref().map(|p| p.pp);
            // Scores with pp beat scores without; among pp values,
            // higher first. NaN cannot occur (validated at calculation).
            match (pp_a, pp_b) {
                (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(Ordering::Equal),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
            .then_with(|| b.client_total_score.cmp(&a.client_total_score))
            .then_with(|| {
                b.accuracy_percent
                    .partial_cmp(&a.accuracy_percent)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| a.submitted_at.cmp(&b.submitted_at))
            .then_with(|| a.id.cmp(&b.id))
        }
        RankingCategory::Relax | RankingCategory::Autopilot => b
            .client_total_score
            .cmp(&a.client_total_score)
            .then_with(|| {
                b.accuracy_percent
                    .partial_cmp(&a.accuracy_percent)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| a.submitted_at.cmp(&b.submitted_at))
            .then_with(|| a.id.cmp(&b.id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{
        AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, ModConfiguration,
        PerformanceAttributes, RankingCategory, Ruleset, ScoreId, Timestamp, UserId,
    };

    fn score(id: u64, pp: Option<f64>, total: i64, acc: f64, at: i64) -> Score {
        Score {
            id: ScoreId(id),
            user_id: UserId::new_trusted(3),
            beatmap_id: BeatmapId::new_trusted(75),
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
            client_total_score: total,
            client_accuracy: None,
            client_max_combo: 100,
            accuracy_percent: acc,
            accuracy_source: AccuracySource::ServerComputed,
            competitive: true,
            unranked_reason: None,
            performance: pp.map(|pp| PerformanceAttributes {
                pp,
                algorithm_version: "rosu-pp/4.0.1".to_owned(),
                inputs_digest: "digest".to_owned(),
            }),
            replay: None,
            submitted_at: Timestamp::from_unix(at),
        }
    }

    #[test]
    fn vanilla_orders_by_pp_then_deterministic_ties() {
        let high = score(1, Some(200.0), 1000, 99.0, 100);
        let low = score(2, Some(100.0), 9999, 99.9, 50);
        assert_eq!(
            compare_scores(&high, &low, RankingCategory::Vanilla),
            Ordering::Less
        );

        // Equal pp: higher total score wins.
        let a = score(1, Some(100.0), 2000, 99.0, 100);
        let b = score(2, Some(100.0), 1000, 99.9, 50);
        assert_eq!(
            compare_scores(&a, &b, RankingCategory::Vanilla),
            Ordering::Less
        );

        // Equal pp and total: higher accuracy wins.
        let a = score(1, Some(100.0), 1000, 99.5, 100);
        let b = score(2, Some(100.0), 1000, 99.0, 50);
        assert_eq!(
            compare_scores(&a, &b, RankingCategory::Vanilla),
            Ordering::Less
        );

        // Full tie except time: earlier submission wins.
        let a = score(1, Some(100.0), 1000, 99.0, 100);
        let b = score(2, Some(100.0), 1000, 99.0, 200);
        assert_eq!(
            compare_scores(&a, &b, RankingCategory::Vanilla),
            Ordering::Less
        );

        // Full tie except ID: lower ID wins (total order).
        let a = score(1, Some(100.0), 1000, 99.0, 100);
        let b = score(2, Some(100.0), 1000, 99.0, 100);
        assert_eq!(
            compare_scores(&a, &b, RankingCategory::Vanilla),
            Ordering::Less
        );
        assert_eq!(
            compare_scores(&b, &a, RankingCategory::Vanilla),
            Ordering::Greater
        );

        // Scores without pp sort below scores with pp.
        let with_pp = score(1, Some(1.0), 0, 0.0, 0);
        let without_pp = score(2, None, 999_999, 100.0, 0);
        assert_eq!(
            compare_scores(&with_pp, &without_pp, RankingCategory::Vanilla),
            Ordering::Less
        );
    }

    #[test]
    fn assist_categories_order_by_total_score() {
        // A high-pp vanilla score must not outrank a higher total score
        // in an assist category: pp is ignored there.
        let high_pp = score(1, Some(500.0), 1000, 99.0, 100);
        let high_score = score(2, None, 5000, 90.0, 200);
        assert_eq!(
            compare_scores(&high_score, &high_pp, RankingCategory::Relax),
            Ordering::Less
        );
        assert_eq!(
            compare_scores(&high_score, &high_pp, RankingCategory::Autopilot),
            Ordering::Less
        );
        // Ties break deterministically like vanilla.
        let a = score(1, None, 1000, 99.0, 100);
        let b = score(2, None, 1000, 99.0, 100);
        assert_eq!(
            compare_scores(&a, &b, RankingCategory::Relax),
            Ordering::Less
        );
    }
}
