-- Content statistics for cached beatmap metadata (v0.4.0).
-- The lazer set page renders BPM, drain/total length and hit object
-- counts from non-nullable APIBeatmap fields (BPM, HitLength, Length,
-- CircleCount, SliderCount, SpinnerCount); the cache must persist
-- them alongside the rest of the metadata. Defaults are zero for rows
-- cached before this migration (display-only statistics).
ALTER TABLE beatmap_cache ADD COLUMN bpm DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE beatmap_cache ADD COLUMN hit_length_ms BIGINT NOT NULL DEFAULT 0;
ALTER TABLE beatmap_cache ADD COLUMN total_length_ms BIGINT NOT NULL DEFAULT 0;
ALTER TABLE beatmap_cache ADD COLUMN count_circles INTEGER NOT NULL DEFAULT 0;
ALTER TABLE beatmap_cache ADD COLUMN count_sliders INTEGER NOT NULL DEFAULT 0;
ALTER TABLE beatmap_cache ADD COLUMN count_spinners INTEGER NOT NULL DEFAULT 0;
