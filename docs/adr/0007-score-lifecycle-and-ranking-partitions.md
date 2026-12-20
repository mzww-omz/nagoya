# ADR-0007: Score lifecycle, ranking partitions and verification policy

- Status: accepted (v0.2.0)
- Context: project requirements §5–§8, §12; evidence in
  `docs/protocol/score-submission.md`.

## Decision

1. **One shared lifecycle.** Both gateways normalize submissions into
   `nagoya_scoring::ScoreSubmission` and call the same
   `nagoya_core::ScoreService`. No scoring, performance or ranking logic
   is duplicated in gateways.
2. **Explicit validation states.** Every submission ends competitive,
   accepted-unranked (with an `UnrankedReason`), or rejected (with a
   `ScoreRejection`). Unverified scores are never classified as fully
   validated.
3. **Server-computed derived metrics only.** pp is calculated
   server-side with pinned rosu-pp 4.0.1; client-provided pp, ranks and
   positions are never read. Accuracy is recomputed from judgement
   counts when they determine it (cross-checked within 0.01pp against
   the client report); when they do not (lazer slider-tick scoring),
   the client value is recorded as `ClientReported` and the score is
   **not competitive**.
4. **Separate client partitions.** Stable and lazer scores rank in
   separate partitions (`RankingPartition`) because their scoring
   semantics are not demonstrably comparable. A shared partition
   requires a future, evidence-based comparability policy.
5. **Independent categories with honest policies.** Vanilla ranks by
   server-computed pp. Relax/Autopilot have no official performance
   model (rosu-pp does not model them), so they rank by total score
   within their partition and client partition — Vanilla formulas are
   never applied to them. Category support matrix: Vanilla all
   rulesets; Relax osu/taiko/catch; Autopilot osu! only
   (community-verified via bancho.py `app/constants/mods.py`).
6. **Idempotency by client-unique key.** Stable: client online
   checksum; lazer: server score token. Enforced by a UNIQUE
   (user_id, submission_key) index plus a compare-and-set record path;
   concurrent duplicates record exactly once.
7. **Transactional persistence.** Score insert + statistics effects
   commit atomically (`ScoreRepository::record_submission`);
   weighted totals are recomputed from best-per-beatmap performances
   before the record.
8. **Stable submission endpoint blocked on cryptography.** The stable
   client encrypts submissions with Rijndael-256-CBC; no maintained,
   audited Rust implementation exists (re-evaluated 2026-12-20:
   `commonware-cryptography-aes` is an empty placeholder,
   `oqs-native-aes` is encryption-only with no decryption/CBC, and the
   pure-Rust alternatives are unaudited/unmaintained or variable-time)
   and ADR-0005 prohibits hand-rolling. See
   `docs/protocol/score-submission.md`.

## Consequences

- Lazer osu! scores with slider-tick statistics are stored but
  non-competitive until lazer judgement-weight accuracy recomputation
  is implemented (tracked as future work).
- Global ranks refresh on the submitting player's own record; a full
  recalculation pass is future work. Score recalculation after
  algorithm migrations is supported via the recorded
  `algorithm_version` + `inputs_digest`.
- Relax/Autopilot leaderboards are score-ordered, not pp-ordered;
  this is a deliberate, documented policy, not an oversight.
