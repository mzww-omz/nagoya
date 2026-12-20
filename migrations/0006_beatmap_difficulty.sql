-- Difficulty attributes for cached beatmap metadata (v0.4.0).
-- The lazer client renders these on set panels (APIBeatmap.DrainRate /
-- CircleSize / OverallDifficulty / ApproachRate are non-nullable), so
-- the cache must persist them alongside the rest of the metadata.
-- Defaults match the osu! defaults for rows cached before this migration.
ALTER TABLE beatmap_cache ADD COLUMN hp_drain REAL NOT NULL DEFAULT 5.0;
ALTER TABLE beatmap_cache ADD COLUMN circle_size REAL NOT NULL DEFAULT 5.0;
ALTER TABLE beatmap_cache ADD COLUMN overall_difficulty REAL NOT NULL DEFAULT 5.0;
ALTER TABLE beatmap_cache ADD COLUMN approach_rate REAL NOT NULL DEFAULT 5.0;
