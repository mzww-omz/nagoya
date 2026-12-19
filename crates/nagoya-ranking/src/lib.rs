//! # nagoya-ranking
//!
//! Competitive ranking policies for Nagoya (project requirements §7,
//! §12). This crate is **pure logic**: ordering, pagination and
//! aggregation over domain types; the queries themselves are executed
//! by storage adapters behind `nagoya-core` ports.
//!
//! Policies:
//!
//! - **Independent categories** ([`RankingCategory`]): Vanilla, Relax
//!   and Autopilot never share leaderboards. A category is only
//!   enabled for a supported ruleset
//!   ([`RankingCategory::supports`]).
//! - **Separate client partitions** ([`RankingPartition`]): stable and
//!   lazer scores are ranked separately because their scoring semantics
//!   are not demonstrably comparable.
//! - **Category-specific ordering** ([`compare_scores`]): Vanilla
//!   leaderboards order by server-computed pp; Relax/Autopilot have no
//!   official performance model, so they order by total score within
//!   their partition — never by an incompatible Vanilla formula.
//! - **Deterministic tie-breaking**: pp, then total score, then
//!   accuracy, then submission time, then score ID — total order, no
//!   ties.
//! - **Bounded pagination** ([`PageRequest`]).
//! - **Global aggregation** ([`weighted_pp`], [`weighted_accuracy`]):
//!   the official-style 0.95ⁱ weighting over a player's best
//!   performances, community-verified against bancho.py @ `f10c03a3`
//!   (`app/services/score_submission.py`).

mod ordering;
mod page;
mod query;

pub use ordering::compare_scores;
pub use page::{Page, PageError, PageRequest, MAX_PAGE_LIMIT};
pub use query::{
    best_per_beatmap, weighted_accuracy, weighted_pp, LeaderboardQuery, GLOBAL_BEST_LIMIT,
};
