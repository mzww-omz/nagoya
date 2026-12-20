//! Lazer judgement results and statistics.
//!
//! Evidence: ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`
//! (pinned reference, `docs/references.md`):
//!
//! - `osu.Game/Rulesets/Scoring/HitResult.cs` — the `HitResult` enum and
//!   its `EnumMember` wire names, plus `HitResultExtensions`
//!   (`AffectsAccuracy`, `IsScorable`, `IsBonus`, `IsHit`, `IsMiss`,
//!   `AffectsCombo`, `IncreasesCombo`).
//! - `osu.Game/Online/API/Requests/Responses/SoloScoreInfo.cs` —
//!   `ForSubmission` serializes `statistics` (achieved results) and
//!   `maximum_statistics` (per-judgement maximum results) keyed by these
//!   wire names.
//!
//! The semantics implemented here (which results affect accuracy, which
//! are bonus, which hit/miss) mirror the pinned `HitResultExtensions`
//! switches exactly; the numeric base-score weights live in
//! `nagoya-scoring` (they are ruleset-specific).

/// A lazer judgement result kind (`HitResult`, excluding `None` which
/// never appears in submitted statistics).
///
/// Wire names are the `EnumMember` values of the pinned `HitResult`
/// enum; the discriminants mirror the pinned declaration order (they
/// matter for `IsScorable`'s range check, mirrored in
/// [`JudgementResult::is_scorable`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum JudgementResult {
    Miss,
    Meh,
    Ok,
    Good,
    Great,
    Perfect,
    SmallTickMiss,
    SmallTickHit,
    LargeTickMiss,
    LargeTickHit,
    SmallBonus,
    LargeBonus,
    IgnoreMiss,
    IgnoreHit,
    ComboBreak,
    SliderTailHit,
    LegacyComboIncrease,
}

impl JudgementResult {
    /// All result kinds in pinned declaration order.
    pub const ALL: [JudgementResult; 17] = [
        Self::Miss,
        Self::Meh,
        Self::Ok,
        Self::Good,
        Self::Great,
        Self::Perfect,
        Self::SmallTickMiss,
        Self::SmallTickHit,
        Self::LargeTickMiss,
        Self::LargeTickHit,
        Self::SmallBonus,
        Self::LargeBonus,
        Self::IgnoreMiss,
        Self::IgnoreHit,
        Self::ComboBreak,
        Self::SliderTailHit,
        Self::LegacyComboIncrease,
    ];

    /// The `EnumMember` wire name used in lazer JSON statistics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Miss => "miss",
            Self::Meh => "meh",
            Self::Ok => "ok",
            Self::Good => "good",
            Self::Great => "great",
            Self::Perfect => "perfect",
            Self::SmallTickMiss => "small_tick_miss",
            Self::SmallTickHit => "small_tick_hit",
            Self::LargeTickMiss => "large_tick_miss",
            Self::LargeTickHit => "large_tick_hit",
            Self::SmallBonus => "small_bonus",
            Self::LargeBonus => "large_bonus",
            Self::IgnoreMiss => "ignore_miss",
            Self::IgnoreHit => "ignore_hit",
            Self::ComboBreak => "combo_break",
            Self::SliderTailHit => "slider_tail_hit",
            Self::LegacyComboIncrease => "legacy_combo_increase",
        }
    }

    /// Parse a wire name. Returns `None` for unknown names (callers
    /// treat unknown keys as unverifiable evidence, never as known
    /// zero counts).
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|r| r.as_str() == s)
    }

    /// `HitResultExtensions.IsScorable`: `LegacyComboIncrease`,
    /// `ComboBreak`, `SliderTailHit`, or any result declared between
    /// `Miss` and `LargeBonus` inclusive (`IgnoreMiss`/`IgnoreHit` are
    /// excluded — they do not affect score).
    pub fn is_scorable(self) -> bool {
        match self {
            Self::LegacyComboIncrease | Self::ComboBreak | Self::SliderTailHit => true,
            Self::IgnoreMiss | Self::IgnoreHit => false,
            _ => true,
        }
    }

    /// `HitResultExtensions.IsBonus`.
    pub fn is_bonus(self) -> bool {
        matches!(self, Self::SmallBonus | Self::LargeBonus)
    }

    /// `HitResultExtensions.AffectsAccuracy`: scorable and not bonus.
    pub fn affects_accuracy(self) -> bool {
        self.is_scorable() && !self.is_bonus()
    }

    /// `HitResultExtensions.IsHit` (both `IsHit` and `IsMiss` are false
    /// for `None`, which this type cannot represent).
    pub fn is_hit(self) -> bool {
        !matches!(
            self,
            Self::Miss
                | Self::SmallTickMiss
                | Self::LargeTickMiss
                | Self::IgnoreMiss
                | Self::ComboBreak
        )
    }

    /// `HitResultExtensions.IsMiss`.
    pub fn is_miss(self) -> bool {
        matches!(
            self,
            Self::IgnoreMiss
                | Self::Miss
                | Self::SmallTickMiss
                | Self::LargeTickMiss
                | Self::ComboBreak
        )
    }

    /// `HitResultExtensions.AffectsCombo`.
    pub fn affects_combo(self) -> bool {
        matches!(
            self,
            Self::Miss
                | Self::Meh
                | Self::Ok
                | Self::Good
                | Self::Great
                | Self::Perfect
                | Self::LargeTickHit
                | Self::LargeTickMiss
                | Self::LegacyComboIncrease
                | Self::ComboBreak
                | Self::SliderTailHit
        )
    }

    /// `HitResultExtensions.IncreasesCombo`: affects combo and is a hit.
    pub fn increases_combo(self) -> bool {
        self.affects_combo() && self.is_hit()
    }
}

/// Counts of judgement results, keyed by result kind.
///
/// Mirrors the lazer `Dictionary<HitResult, int>` statistics dictionaries
/// (`SoloScoreInfo.Statistics` / `MaximumStatistics`): the achieved
/// results of a play, or the per-judgement maximum results of the
/// all-max simulation (`ScoreProcessor.MaximumResultCounts`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JudgementStatistics {
    pub miss: u32,
    pub meh: u32,
    pub ok: u32,
    pub good: u32,
    pub great: u32,
    pub perfect: u32,
    pub small_tick_miss: u32,
    pub small_tick_hit: u32,
    pub large_tick_miss: u32,
    pub large_tick_hit: u32,
    pub small_bonus: u32,
    pub large_bonus: u32,
    pub ignore_miss: u32,
    pub ignore_hit: u32,
    pub combo_break: u32,
    pub slider_tail_hit: u32,
    pub legacy_combo_increase: u32,
}

impl JudgementStatistics {
    /// The count of one result kind.
    pub fn get(&self, result: JudgementResult) -> u32 {
        match result {
            JudgementResult::Miss => self.miss,
            JudgementResult::Meh => self.meh,
            JudgementResult::Ok => self.ok,
            JudgementResult::Good => self.good,
            JudgementResult::Great => self.great,
            JudgementResult::Perfect => self.perfect,
            JudgementResult::SmallTickMiss => self.small_tick_miss,
            JudgementResult::SmallTickHit => self.small_tick_hit,
            JudgementResult::LargeTickMiss => self.large_tick_miss,
            JudgementResult::LargeTickHit => self.large_tick_hit,
            JudgementResult::SmallBonus => self.small_bonus,
            JudgementResult::LargeBonus => self.large_bonus,
            JudgementResult::IgnoreMiss => self.ignore_miss,
            JudgementResult::IgnoreHit => self.ignore_hit,
            JudgementResult::ComboBreak => self.combo_break,
            JudgementResult::SliderTailHit => self.slider_tail_hit,
            JudgementResult::LegacyComboIncrease => self.legacy_combo_increase,
        }
    }

    /// Set the count of one result kind.
    pub fn set(&mut self, result: JudgementResult, count: u32) {
        match result {
            JudgementResult::Miss => self.miss = count,
            JudgementResult::Meh => self.meh = count,
            JudgementResult::Ok => self.ok = count,
            JudgementResult::Good => self.good = count,
            JudgementResult::Great => self.great = count,
            JudgementResult::Perfect => self.perfect = count,
            JudgementResult::SmallTickMiss => self.small_tick_miss = count,
            JudgementResult::SmallTickHit => self.small_tick_hit = count,
            JudgementResult::LargeTickMiss => self.large_tick_miss = count,
            JudgementResult::LargeTickHit => self.large_tick_hit = count,
            JudgementResult::SmallBonus => self.small_bonus = count,
            JudgementResult::LargeBonus => self.large_bonus = count,
            JudgementResult::IgnoreMiss => self.ignore_miss = count,
            JudgementResult::IgnoreHit => self.ignore_hit = count,
            JudgementResult::ComboBreak => self.combo_break = count,
            JudgementResult::SliderTailHit => self.slider_tail_hit = count,
            JudgementResult::LegacyComboIncrease => self.legacy_combo_increase = count,
        }
    }

    /// Build statistics from a wire-name keyed map.
    ///
    /// Returns the statistics and `false` when any key was not a known
    /// result name or any value did not fit `u32` — callers must treat
    /// such submissions as unverifiable (unknown keys are never
    /// silently ignored, and overflowing counts are never truncated).
    pub fn from_wire_map(map: &std::collections::HashMap<String, u64>) -> (Self, bool) {
        let mut stats = Self::default();
        let mut complete = true;
        for (key, value) in map {
            let Ok(count) = u32::try_from(*value) else {
                complete = false;
                continue;
            };
            match JudgementResult::parse(key) {
                Some(result) => stats.set(result, count),
                None => complete = false,
            }
        }
        (stats, complete)
    }

    /// The total number of counted results (all kinds).
    pub fn total(&self) -> u32 {
        JudgementResult::ALL
            .iter()
            .map(|r| self.get(*r))
            .sum::<u32>()
    }

    /// The total number of results of the given kinds.
    pub fn total_of(&self, kinds: &[JudgementResult]) -> u32 {
        kinds.iter().map(|r| self.get(*r)).sum::<u32>()
    }

    /// Iterate all (result, count) pairs in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = (JudgementResult, u32)> + '_ {
        JudgementResult::ALL.iter().map(|r| (*r, self.get(*r)))
    }

    /// True when no results were counted at all.
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Serialize to the persistent JSON object form: every result kind
    /// in declaration order as `"name":count` pairs (deterministic;
    /// used by the storage adapters for the `statistics_json` columns).
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        for (index, result) in JudgementResult::ALL.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_str(result.as_str());
            out.push_str("\":");
            out.push_str(&self.get(*result).to_string());
        }
        out.push('}');
        out
    }

    /// Parse the JSON object form emitted by [`JudgementStatistics::to_json`].
    ///
    /// Strict by construction: the input must contain every result kind
    /// exactly once with a `u32` decimal count and nothing else.
    /// Returns `None` on any deviation (unknown or duplicate keys,
    /// missing keys, malformed numbers) — stored statistics that do not
    /// parse are treated as absent evidence, never guessed.
    pub fn from_json(input: &str) -> Option<Self> {
        let body = input.trim().strip_prefix('{')?.strip_suffix('}')?;
        let mut stats = Self::default();
        let mut seen = [false; 17];
        if body.trim().is_empty() {
            return None;
        }
        for (index, entry) in body.split(',').enumerate() {
            if index >= 17 {
                return None;
            }
            let (key, value) = entry.split_once(':')?;
            let key = key.trim().strip_prefix('"')?.strip_suffix('"')?;
            let result = JudgementResult::parse(key)?;
            let slot = &mut seen[JudgementResult::ALL.iter().position(|r| *r == result)?];
            if *slot {
                return None;
            }
            *slot = true;
            let count: u32 = value.trim().parse().ok()?;
            stats.set(result, count);
        }
        if seen.iter().any(|s| !s) {
            return None;
        }
        Some(stats)
    }
}

/// The full lazer judgement statistics of a play: the achieved results
/// and the per-judgement maximum results, exactly as the client submits
/// them (`SoloScoreInfo.ForSubmission`: `statistics` +
/// `maximum_statistics`).
///
/// Together with the ruleset base-score weights (nagoya-scoring
/// `lazer` module) these determine the play's accuracy exactly, so
/// scores carrying complete statistics can be verified server-side
/// instead of trusting the client-reported accuracy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LazerJudgementStats {
    /// The achieved judgement results of the play.
    pub statistics: JudgementStatistics,
    /// The maximum achievable results (one maximum result per
    /// judgement; `ScoreProcessor.MaximumResultCounts`).
    pub maximum_statistics: JudgementStatistics,
    /// False when the submitted wire maps contained unknown result
    /// names or counts overflowing `u32`. Incomplete statistics are
    /// preserved for transparency but must not be used for
    /// server-side verification.
    pub complete: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_round_trip() {
        for result in JudgementResult::ALL {
            assert_eq!(JudgementResult::parse(result.as_str()), Some(result));
        }
        assert_eq!(JudgementResult::parse("none"), None);
        assert_eq!(JudgementResult::parse("great "), None);
        assert_eq!(JudgementResult::parse(""), None);
    }

    #[test]
    fn accuracy_semantics_match_pinned_reference() {
        // AffectsAccuracy = IsScorable && !IsBonus (HitResult.cs).
        // Bonus results never affect accuracy.
        assert!(!JudgementResult::SmallBonus.affects_accuracy());
        assert!(!JudgementResult::LargeBonus.affects_accuracy());
        // Ignore results are not scorable.
        assert!(!JudgementResult::IgnoreMiss.affects_accuracy());
        assert!(!JudgementResult::IgnoreHit.affects_accuracy());
        // Basic, tick and tail results do.
        for result in [
            JudgementResult::Miss,
            JudgementResult::Meh,
            JudgementResult::Ok,
            JudgementResult::Good,
            JudgementResult::Great,
            JudgementResult::Perfect,
            JudgementResult::SmallTickMiss,
            JudgementResult::SmallTickHit,
            JudgementResult::LargeTickMiss,
            JudgementResult::LargeTickHit,
            JudgementResult::SliderTailHit,
            JudgementResult::ComboBreak,
            JudgementResult::LegacyComboIncrease,
        ] {
            assert!(
                result.affects_accuracy(),
                "{:?} must affect accuracy",
                result
            );
        }
    }

    #[test]
    fn hit_miss_semantics_match_pinned_reference() {
        assert!(JudgementResult::Great.is_hit());
        assert!(JudgementResult::SliderTailHit.is_hit());
        assert!(JudgementResult::SmallBonus.is_hit());
        assert!(!JudgementResult::Miss.is_hit());
        assert!(!JudgementResult::SmallTickMiss.is_hit());
        assert!(!JudgementResult::ComboBreak.is_hit());
        assert!(JudgementResult::Miss.is_miss());
        assert!(JudgementResult::IgnoreMiss.is_miss());
        assert!(!JudgementResult::IgnoreHit.is_miss());
        assert!(!JudgementResult::Great.is_miss());
    }

    #[test]
    fn combo_semantics_match_pinned_reference() {
        // AffectsCombo list from HitResult.cs.
        assert!(JudgementResult::LargeTickHit.affects_combo());
        assert!(JudgementResult::LargeTickMiss.affects_combo());
        assert!(JudgementResult::SliderTailHit.affects_combo());
        assert!(!JudgementResult::SmallTickHit.affects_combo());
        assert!(!JudgementResult::SmallTickMiss.affects_combo());
        assert!(!JudgementResult::SmallBonus.affects_combo());
        // IncreasesCombo = AffectsCombo && IsHit.
        assert!(JudgementResult::Great.increases_combo());
        assert!(JudgementResult::SliderTailHit.increases_combo());
        assert!(!JudgementResult::LargeTickMiss.increases_combo());
        assert!(!JudgementResult::Miss.increases_combo());
    }

    #[test]
    fn from_wire_map_rejects_unknown_keys_and_overflow() {
        let mut map = std::collections::HashMap::new();
        map.insert("great".to_owned(), 40u64);
        map.insert("slider_tail_hit".to_owned(), 3u64);
        let (stats, complete) = JudgementStatistics::from_wire_map(&map);
        assert!(complete);
        assert_eq!(stats.great, 40);
        assert_eq!(stats.slider_tail_hit, 3);
        assert_eq!(stats.total(), 43);

        map.insert("future_result".to_owned(), 1u64);
        let (_, complete) = JudgementStatistics::from_wire_map(&map);
        assert!(!complete, "unknown keys must mark the map incomplete");

        let mut map = std::collections::HashMap::new();
        map.insert("great".to_owned(), u64::from(u32::MAX) + 1);
        let (_, complete) = JudgementStatistics::from_wire_map(&map);
        assert!(!complete, "overflowing counts must mark the map incomplete");
    }

    #[test]
    fn json_round_trip_is_deterministic() {
        let stats = JudgementStatistics {
            great: 40,
            slider_tail_hit: 3,
            large_tick_miss: 2,
            ..Default::default()
        };
        let json = stats.to_json();
        // Fixed key order, all 17 kinds present.
        assert!(json.starts_with("{\"miss\":0,\"meh\":0,\"ok\":0,\"good\":0,\"great\":40,"));
        assert!(json.contains("\"slider_tail_hit\":3"));
        assert!(json.ends_with("\"legacy_combo_increase\":0}"));
        assert_eq!(JudgementStatistics::from_json(&json), Some(stats));

        // Strict parsing: missing keys, unknown keys, duplicates,
        // malformed values are all rejected.
        assert_eq!(JudgementStatistics::from_json("{}"), None);
        assert_eq!(JudgementStatistics::from_json("{\"great\":1}"), None);
        assert_eq!(
            JudgementStatistics::from_json(
                &json.replace("\"great\":40", "\"great\":40,\"great\":40")
            ),
            None
        );
        assert_eq!(
            JudgementStatistics::from_json(&json.replace("\"great\":40", "\"future\":40")),
            None
        );
        assert_eq!(
            JudgementStatistics::from_json(&json.replace("\"great\":40", "\"great\":-1")),
            None
        );
        assert_eq!(
            JudgementStatistics::from_json(&json.replace("\"great\":40", "\"great\":4.5")),
            None
        );
        assert_eq!(JudgementStatistics::from_json("not json"), None);
    }
}
