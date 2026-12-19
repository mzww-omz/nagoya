//! Gameplay modifier configuration.
//!
//! The original client representation is preserved (project requirements
//! §9: "Do not reduce all client differences to a single legacy mod
//! bitmask"). Stable clients report a legacy u32 bitmask (bit values
//! community-verified in bancho.py `app/constants/mods.py`); lazer clients
//! report mod acronyms. Conversions happen only at gateway boundaries.

use crate::ranking::RankingCategory;

/// Legacy stable mod bit values (bancho.py `app/constants/mods.py`
/// `Mods`, community-verified).
pub mod legacy_bits {
    pub const NOFAIL: u32 = 1 << 0;
    pub const EASY: u32 = 1 << 1;
    pub const TOUCHSCREEN: u32 = 1 << 2;
    pub const HIDDEN: u32 = 1 << 3;
    pub const HARDROCK: u32 = 1 << 4;
    pub const SUDDENDEATH: u32 = 1 << 5;
    pub const DOUBLETIME: u32 = 1 << 6;
    pub const RELAX: u32 = 1 << 7;
    pub const HALFTIME: u32 = 1 << 8;
    pub const NIGHTCORE: u32 = 1 << 9;
    pub const FLASHLIGHT: u32 = 1 << 10;
    pub const AUTOPLAY: u32 = 1 << 11;
    pub const SPUNOUT: u32 = 1 << 12;
    pub const AUTOPILOT: u32 = 1 << 13;
    pub const PERFECT: u32 = 1 << 14;
    pub const KEY4: u32 = 1 << 15;
    pub const KEY5: u32 = 1 << 16;
    pub const KEY6: u32 = 1 << 17;
    pub const KEY7: u32 = 1 << 18;
    pub const KEY8: u32 = 1 << 19;
    pub const FADEIN: u32 = 1 << 20;
    pub const RANDOM: u32 = 1 << 21;
    pub const CINEMA: u32 = 1 << 22;
    pub const TARGET: u32 = 1 << 23;
    pub const KEY9: u32 = 1 << 24;
    pub const KEYCOOP: u32 = 1 << 25;
    pub const KEY1: u32 = 1 << 26;
    pub const KEY3: u32 = 1 << 27;
    pub const KEY2: u32 = 1 << 28;
    pub const SCOREV2: u32 = 1 << 29;
    pub const MIRROR: u32 = 1 << 30;
}

/// A player's mod configuration, preserving the client's original
/// representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModConfiguration {
    /// osu!stable legacy bitmask, exactly as reported on the wire.
    Stable { legacy_bits: u32 },
    /// osu!lazer mod acronyms (e.g. `["HD", "DT"]`), exactly as reported.
    Lazer { acronyms: Vec<String> },
}

impl ModConfiguration {
    /// No mods, in the stable representation.
    pub fn stable_nomod() -> Self {
        Self::Stable { legacy_bits: 0 }
    }

    /// The ranking category implied by these mods.
    ///
    /// Only stable representations carry Relax/Autopilot bits; lazer
    /// acronyms are mapped by name. Autoplay/Cinema are not competitive and
    /// are reported as `None` — such scores must not enter any leaderboard.
    pub fn ranking_category(&self) -> Option<RankingCategory> {
        match self {
            Self::Stable { legacy_bits } => {
                if legacy_bits & (legacy_bits::AUTOPLAY | legacy_bits::CINEMA) != 0 {
                    return None;
                }
                if legacy_bits & legacy_bits::AUTOPILOT != 0 {
                    Some(RankingCategory::Autopilot)
                } else if legacy_bits & legacy_bits::RELAX != 0 {
                    Some(RankingCategory::Relax)
                } else {
                    Some(RankingCategory::Vanilla)
                }
            }
            Self::Lazer { acronyms } => {
                let has = |name: &str| acronyms.iter().any(|a| a == name);
                if has("AT") || has("CN") {
                    return None;
                }
                if has("AP") {
                    Some(RankingCategory::Autopilot)
                } else if has("RX") {
                    Some(RankingCategory::Relax)
                } else {
                    Some(RankingCategory::Vanilla)
                }
            }
        }
    }

    /// The legacy stable bitmask, if this is a stable configuration.
    pub fn stable_bits(&self) -> Option<u32> {
        match self {
            Self::Stable { legacy_bits } => Some(*legacy_bits),
            Self::Lazer { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_bits_map_to_categories() {
        assert_eq!(
            ModConfiguration::Stable { legacy_bits: 0 }.ranking_category(),
            Some(RankingCategory::Vanilla)
        );
        assert_eq!(
            ModConfiguration::Stable {
                legacy_bits: legacy_bits::RELAX
            }
            .ranking_category(),
            Some(RankingCategory::Relax)
        );
        assert_eq!(
            ModConfiguration::Stable {
                legacy_bits: legacy_bits::AUTOPILOT
            }
            .ranking_category(),
            Some(RankingCategory::Autopilot)
        );
        assert_eq!(
            ModConfiguration::Stable {
                legacy_bits: legacy_bits::AUTOPLAY
            }
            .ranking_category(),
            None
        );
    }

    #[test]
    fn lazer_acronyms_map_to_categories() {
        assert_eq!(
            ModConfiguration::Lazer {
                acronyms: vec!["HD".to_owned(), "DT".to_owned()]
            }
            .ranking_category(),
            Some(RankingCategory::Vanilla)
        );
        assert_eq!(
            ModConfiguration::Lazer {
                acronyms: vec!["RX".to_owned()]
            }
            .ranking_category(),
            Some(RankingCategory::Relax)
        );
        assert_eq!(
            ModConfiguration::Lazer {
                acronyms: vec!["AT".to_owned()]
            }
            .ranking_category(),
            None
        );
    }
}
