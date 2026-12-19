//! Rulesets, stable wire game modes and ranking categories.

use std::fmt;

use crate::ranking::RankingCategory;

/// A canonical game ruleset. Nagoya supports the four standard modes.
///
/// This is the domain-canonical concept; wire representations (the stable
/// mode byte, lazer ruleset short names) convert at gateway boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ruleset {
    Osu,
    Taiko,
    Catch,
    Mania,
}

impl Ruleset {
    pub const ALL: [Ruleset; 4] = [Self::Osu, Self::Taiko, Self::Catch, Self::Mania];

    /// Lazer ruleset short name (ppy/osu `Ruleset` short names:
    /// "osu", "taiko", "fruits", "mania").
    pub fn lazer_short_name(self) -> &'static str {
        match self {
            Self::Osu => "osu",
            Self::Taiko => "taiko",
            Self::Catch => "fruits",
            Self::Mania => "mania",
        }
    }

    /// Parse a lazer ruleset short name.
    pub fn from_lazer_short_name(s: &str) -> Option<Self> {
        match s {
            "osu" => Some(Self::Osu),
            "taiko" => Some(Self::Taiko),
            "fruits" => Some(Self::Catch),
            "mania" => Some(Self::Mania),
            _ => None,
        }
    }

    /// The stable "vanilla" mode byte (0–3), as used in Bancho packets.
    /// Community-verified values: bancho.py `app/constants/gamemodes.py`.
    pub fn stable_mode_byte(self) -> u8 {
        match self {
            Self::Osu => 0,
            Self::Taiko => 1,
            Self::Catch => 2,
            Self::Mania => 3,
        }
    }

    /// Parse a stable vanilla mode byte (0–3).
    pub fn from_stable_mode_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Osu),
            1 => Some(Self::Taiko),
            2 => Some(Self::Catch),
            3 => Some(Self::Mania),
            _ => None,
        }
    }
}

impl fmt::Display for Ruleset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.lazer_short_name())
    }
}

/// The game mode as reported on the stable wire.
///
/// Stable clients encode Relax/Autopilot by offsetting the mode byte
/// (+4 / +8, community convention verified in bancho.py
/// `app/api/domains/cho.py` `ChangeAction.__init__` and
/// `app/constants/gamemodes.py`). Nagoya's domain model represents these as
/// an explicit [`RankingCategory`] paired with a [`Ruleset`]; this type
/// exists only to model what the wire carried, at the gateway boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameMode {
    /// The raw mode byte as received from / sent to a stable client.
    pub raw_byte: u8,
}

impl GameMode {
    /// Decompose a raw stable mode byte into ruleset + ranking category.
    ///
    /// Returns `None` for bytes outside the community-documented 0–11
    /// range or for unsupported combinations (rx!mania, ap!taiko/catch/
    /// mania — the reference server strips those mod bits instead).
    pub fn decompose(raw_byte: u8) -> Option<(Ruleset, RankingCategory)> {
        let (base, category) = match raw_byte {
            0..=3 => (raw_byte, RankingCategory::Vanilla),
            4..=7 => (raw_byte - 4, RankingCategory::Relax),
            8..=11 => (raw_byte - 8, RankingCategory::Autopilot),
            _ => return None,
        };
        let ruleset = Ruleset::from_stable_mode_byte(base)?;
        let category_supported = match (category, ruleset) {
            (RankingCategory::Vanilla, _) => true,
            // rx!mania does not exist (reference strips the mod bit).
            (RankingCategory::Relax, Ruleset::Mania) => false,
            (RankingCategory::Relax, _) => true,
            // ap!taiko/catch/mania do not exist; only ap!osu does.
            (RankingCategory::Autopilot, Ruleset::Osu) => true,
            (RankingCategory::Autopilot, _) => false,
        };
        category_supported.then_some((ruleset, category))
    }

    /// Compose the raw stable mode byte for a ruleset + category pair.
    ///
    /// Returns `None` for unsupported combinations (see [`Self::decompose`]).
    pub fn compose(ruleset: Ruleset, category: RankingCategory) -> Option<u8> {
        let base = ruleset.stable_mode_byte();
        let raw = match category {
            RankingCategory::Vanilla => base,
            RankingCategory::Relax => base + 4,
            RankingCategory::Autopilot => base + 8,
        };
        Self::decompose(raw).map(|_| raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_byte_round_trips_for_supported_combinations() {
        for ruleset in Ruleset::ALL {
            for category in [
                RankingCategory::Vanilla,
                RankingCategory::Relax,
                RankingCategory::Autopilot,
            ] {
                if let Some(byte) = GameMode::compose(ruleset, category) {
                    assert_eq!(GameMode::decompose(byte), Some((ruleset, category)));
                }
            }
        }
    }

    #[test]
    fn unsupported_combinations_are_rejected() {
        assert_eq!(
            GameMode::compose(Ruleset::Mania, RankingCategory::Relax),
            None
        );
        assert_eq!(
            GameMode::compose(Ruleset::Taiko, RankingCategory::Autopilot),
            None
        );
        assert_eq!(GameMode::decompose(12), None);
        assert_eq!(GameMode::decompose(0xFF), None);
    }

    #[test]
    fn vanilla_bytes_match_community_values() {
        assert_eq!(Ruleset::Osu.stable_mode_byte(), 0);
        assert_eq!(Ruleset::Taiko.stable_mode_byte(), 1);
        assert_eq!(Ruleset::Catch.stable_mode_byte(), 2);
        assert_eq!(Ruleset::Mania.stable_mode_byte(), 3);
        assert_eq!(
            GameMode::compose(Ruleset::Osu, RankingCategory::Relax),
            Some(4)
        );
        assert_eq!(
            GameMode::compose(Ruleset::Osu, RankingCategory::Autopilot),
            Some(8)
        );
    }
}
