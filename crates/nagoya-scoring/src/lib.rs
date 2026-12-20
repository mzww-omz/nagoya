//! # nagoya-scoring
//!
//! The score submission domain: typed, client-agnostic submission
//! requests and the validation that decides what happens to them.
//!
//! Stable and Lazer submission contracts are investigated independently
//! (docs/protocol/score-submission.md) and normalized into
//! [`ScoreSubmission`] at the gateway boundaries; all validation logic
//! lives here and is shared by both gateways (project requirements §5,
//! §8).
//!
//! Principles:
//!
//! - **Client-reported vs server-validated values are distinct.**
//!   Accuracy is recomputed server-side from judgement counts when the
//!   counts fully determine it ([`AccuracySource::ServerComputed`]);
//!   when they do not (lazer osu! scores with slider-tick statistics),
//!   the client-reported value is recorded as
//!   [`AccuracySource::ClientReported`] and the score is **not**
//!   competitive — unverified scores are never classified as fully
//!   validated.
//! - **Never trust client-provided derived metrics**: pp, ranking
//!   positions and similar are computed server-side only.
//! - **Explicit states**: every submission ends in exactly one of
//!   validated-competitive, accepted-unranked (with a
//!   [`UnrankedReason`]) or rejected (with a [`ScoreRejection`]).
//! - **Idempotency** is keyed by [`ScoreSubmission::submission_key`]
//!   (stable: the client online checksum; lazer: the server score
//!   token) and enforced by the storage layer.
//!
//! Evidence: accuracy formulas and mod semantics are community-verified
//! against bancho.py @ `f10c03a3` (`app/objects/score.py`
//! `calculate_accuracy`, `app/constants/mods.py`); the lazer contract is
//! primary evidence from ppy/osu @ `88a1332` and ppy/osu-web @ `110e9d0`.

mod lazer;
mod mods;
mod submission;
mod validate;

pub use lazer::{
    accuracy_weight_sums, base_score, recompute_lazer_accuracy, COMBO_INCREASING_RESULTS,
};
pub use mods::{validate_mods, KNOWN_LAZER_ACRONYMS};
pub use nagoya_domain::{AccuracySource, HitCounts, UnrankedReason};
pub use submission::{ScoreSubmission, ValidatedScore};
pub use validate::{
    recompute_accuracy, validate_submission, ScoreRejection, ACCURACY_TOLERANCE_PP,
};
