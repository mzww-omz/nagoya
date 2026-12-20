-- Full lazer judgement statistics on scores (milestone: gameplay
-- integrity, v0.4.1).
--
-- Lazer clients submit both `statistics` (achieved results) and
-- `maximum_statistics` (per-judgement maximum results) keyed by
-- HitResult wire names (ppy/osu @ 88a1332 SoloScoreInfo.ForSubmission).
-- Together with the ruleset base-score weights they determine the
-- play's accuracy exactly, so Nagoya persists them as the
-- server-side verification evidence. NULL columns = no lazer
-- statistics (stable submissions, or lazer submissions without
-- statistics). The JSON form is the deterministic all-keys object
-- emitted by nagoya_domain JudgementStatistics::to_json.

ALTER TABLE scores ADD COLUMN statistics_json TEXT;
ALTER TABLE scores ADD COLUMN maximum_statistics_json TEXT;
ALTER TABLE scores ADD COLUMN statistics_complete BOOLEAN;
