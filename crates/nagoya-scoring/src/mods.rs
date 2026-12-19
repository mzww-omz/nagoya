//! Mod validation and ranking-category resolution.
//!
//! Evidence (community-verified): bancho.py @ `f10c03a3`
//! `app/constants/mods.py` — the legacy bit layout, `filter_invalid_combos`
//! (mode-specific mods and conflicting combinations) and the Relax /
//! Autopilot availability rules. Lazer acronyms: ppy/osu @ `88a1332`
//! `osu.Game/Rulesets/Mods/` (primary).
//!
//! Nagoya is **stricter** than bancho.py, which silently removes
//! offending mods: invalid combinations and mode-inappropriate mods are
//! rejected outright, so a stored score always reflects exactly what a
//! client reported.
//!
//! Category support matrix (documented policy):
//!
//! | Category   | Supported rulesets        | Evidence |
//! |------------|---------------------------|----------|
//! | Vanilla    | osu, taiko, catch, mania  | all      |
//! | Relax      | osu, taiko, catch         | bancho.py removes RX for mania only |
//! | Autopilot  | osu                       | bancho.py `OSU_SPECIFIC_MODS` |
//!
//! Autoplay/Cinema submissions are rejected outright: Nagoya does not
//! accept automation-assisted plays.

use nagoya_domain::{legacy_bits, ModConfiguration, RankingCategory, Ruleset};

use crate::validate::ScoreRejection;

/// The legacy bitmask of every mod bit defined by the stable protocol
/// (bancho.py `Mods`, bits 0–30).
pub const KNOWN_STABLE_BITS: u32 = 0x7FFF_FFFF;

/// mania key mods (bancho.py `KEY_MODS`).
const KEY_MOD_BITS: u32 = legacy_bits::KEY4
    | legacy_bits::KEY5
    | legacy_bits::KEY6
    | legacy_bits::KEY7
    | legacy_bits::KEY8
    | legacy_bits::KEY9
    | legacy_bits::KEYCOOP
    | legacy_bits::KEY1
    | legacy_bits::KEY3
    | legacy_bits::KEY2;

/// osu!-specific mods (bancho.py `OSU_SPECIFIC_MODS`).
const OSU_SPECIFIC_BITS: u32 = legacy_bits::AUTOPILOT | legacy_bits::SPUNOUT | legacy_bits::TARGET;

/// mania-specific mods (bancho.py `MANIA_SPECIFIC_MODS`).
const MANIA_SPECIFIC_BITS: u32 =
    legacy_bits::MIRROR | legacy_bits::RANDOM | legacy_bits::FADEIN | KEY_MOD_BITS;

/// Known lazer mod acronyms (allowlist).
///
/// General mods from ppy/osu @ `88a1332` `osu.Game/Rulesets/Mods/`,
/// plus the ruleset-specific acronyms evidenced in this project's
/// references (SO/AP/TP from bancho.py's osu!-specific set; mania key
/// mods and FadeIn from bancho.py's `MANIA_SPECIFIC_MODS`). The list is
/// deliberately fail-closed for *competitive* use: unknown acronyms do
/// not reject the submission but exclude it from competition
/// ([`crate::UnrankedReason::UnsupportedMods`]) until the allowlist is
/// extended.
pub const KNOWN_LAZER_ACRONYMS: &[&str] = &[
    "AC", "AS", "AT", "BR", "CL", "CN", "DA", "DC", "DT", "EZ", "FL", "HD", "HR", "HT", "MR", "MU",
    "NC", "NF", "NS", "PF", "RD", "RX", "SD", "SV2", "SY", "TD", "WD", "WU", // general
    "SO", "AP", "TP", // osu!-specific
    "FI", "COOP", "1K", "2K", "3K", "4K", "5K", "6K", "7K", "8K", "9K", // mania-specific
];

/// The outcome of mod validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModOutcome {
    /// The ranking category these mods imply.
    pub category: RankingCategory,
    /// False when the mods contain values outside the known sets
    /// (lazer acronym allowlist); the score is accepted but excluded
    /// from competition.
    pub known: bool,
}

/// Validate a mod configuration for a ruleset and resolve its ranking
/// category.
pub fn validate_mods(
    mods: &ModConfiguration,
    ruleset: Ruleset,
) -> Result<ModOutcome, ScoreRejection> {
    match mods {
        ModConfiguration::Stable { legacy_bits: bits } => validate_stable(*bits, ruleset),
        ModConfiguration::Lazer { acronyms } => validate_lazer(acronyms, ruleset),
    }
}

fn validate_stable(bits: u32, ruleset: Ruleset) -> Result<ModOutcome, ScoreRejection> {
    if bits & !KNOWN_STABLE_BITS != 0 {
        return Err(ScoreRejection::UnknownModBits(bits & !KNOWN_STABLE_BITS));
    }
    if bits & (legacy_bits::AUTOPLAY | legacy_bits::CINEMA) != 0 {
        return Err(ScoreRejection::NonCompetitiveMods);
    }
    // Mode-inappropriate mods.
    if ruleset != Ruleset::Osu && bits & OSU_SPECIFIC_BITS != 0 {
        return Err(ScoreRejection::ModNotSupportedForRuleset {
            ruleset,
            detail: "autopilot/spunout/target are osu!-only mods",
        });
    }
    if ruleset != Ruleset::Mania && bits & MANIA_SPECIFIC_BITS != 0 {
        return Err(ScoreRejection::ModNotSupportedForRuleset {
            ruleset,
            detail: "mirror/random/fadein/key mods are mania-only mods",
        });
    }
    // Conflicting combinations (bancho.py `filter_invalid_combos`;
    // Nagoya rejects instead of silently removing).
    let dtnc = bits & (legacy_bits::DOUBLETIME | legacy_bits::NIGHTCORE);
    if dtnc == (legacy_bits::DOUBLETIME | legacy_bits::NIGHTCORE)
        || (dtnc != 0 && bits & legacy_bits::HALFTIME != 0)
    {
        return Err(ScoreRejection::ConflictingMods(
            "double time with nightcore/half time",
        ));
    }
    if bits & legacy_bits::EASY != 0 && bits & legacy_bits::HARDROCK != 0 {
        return Err(ScoreRejection::ConflictingMods("easy with hard rock"));
    }
    if bits & (legacy_bits::NOFAIL | legacy_bits::RELAX | legacy_bits::AUTOPILOT) != 0
        && bits & (legacy_bits::SUDDENDEATH | legacy_bits::PERFECT) != 0
    {
        return Err(ScoreRejection::ConflictingMods(
            "no fail/relax/autopilot with sudden death/perfect",
        ));
    }
    if bits & (legacy_bits::RELAX | legacy_bits::AUTOPILOT) != 0 && bits & legacy_bits::NOFAIL != 0
    {
        return Err(ScoreRejection::ConflictingMods(
            "relax/autopilot with no fail",
        ));
    }
    if bits & legacy_bits::PERFECT != 0 && bits & legacy_bits::SUDDENDEATH != 0 {
        return Err(ScoreRejection::ConflictingMods("perfect with sudden death"));
    }
    if ruleset == Ruleset::Osu
        && bits & legacy_bits::AUTOPILOT != 0
        && bits & (legacy_bits::SPUNOUT | legacy_bits::RELAX) != 0
    {
        return Err(ScoreRejection::ConflictingMods(
            "autopilot with spun out/relax",
        ));
    }
    if ruleset == Ruleset::Mania {
        if bits & legacy_bits::HIDDEN != 0 && bits & legacy_bits::FADEIN != 0 {
            return Err(ScoreRejection::ConflictingMods("hidden with fade in"));
        }
        if (bits & KEY_MOD_BITS).count_ones() > 1 {
            return Err(ScoreRejection::ConflictingMods("multiple key mods"));
        }
    }
    // Category resolution and support matrix.
    if bits & legacy_bits::AUTOPILOT != 0 {
        // Autopilot is osu!-only (checked above).
        Ok(ModOutcome {
            category: RankingCategory::Autopilot,
            known: true,
        })
    } else if bits & legacy_bits::RELAX != 0 {
        if ruleset == Ruleset::Mania {
            return Err(ScoreRejection::UnsupportedCategory {
                category: RankingCategory::Relax,
                ruleset,
            });
        }
        Ok(ModOutcome {
            category: RankingCategory::Relax,
            known: true,
        })
    } else {
        Ok(ModOutcome {
            category: RankingCategory::Vanilla,
            known: true,
        })
    }
}

fn validate_lazer(acronyms: &[String], ruleset: Ruleset) -> Result<ModOutcome, ScoreRejection> {
    let has = |name: &str| acronyms.iter().any(|a| a == name);
    if has("AT") || has("CN") {
        return Err(ScoreRejection::NonCompetitiveMods);
    }
    // Unknown acronyms: accepted but excluded from competition.
    let known = acronyms
        .iter()
        .all(|a| KNOWN_LAZER_ACRONYMS.contains(&a.as_str()));
    // Mode-inappropriate known mods.
    if ruleset != Ruleset::Osu && (has("AP") || has("SO") || has("TP")) {
        return Err(ScoreRejection::ModNotSupportedForRuleset {
            ruleset,
            detail: "autopilot/spunout/target are osu!-only mods",
        });
    }
    let mania_only = has("MR") || has("RD") || has("FI") || has("COOP") || has_key_mod(acronyms);
    if ruleset != Ruleset::Mania && mania_only {
        return Err(ScoreRejection::ModNotSupportedForRuleset {
            ruleset,
            detail: "mirror/random/fadein/key mods are mania-only mods",
        });
    }
    // Conflicting combinations.
    if (has("DT") && has("NC")) || ((has("DT") || has("NC")) && has("HT") || has("DC")) {
        return Err(ScoreRejection::ConflictingMods(
            "double time with nightcore/half time",
        ));
    }
    if has("EZ") && has("HR") {
        return Err(ScoreRejection::ConflictingMods("easy with hard rock"));
    }
    if (has("NF") || has("RX") || has("AP")) && (has("SD") || has("PF")) {
        return Err(ScoreRejection::ConflictingMods(
            "no fail/relax/autopilot with sudden death/perfect",
        ));
    }
    if (has("RX") || has("AP")) && has("NF") {
        return Err(ScoreRejection::ConflictingMods(
            "relax/autopilot with no fail",
        ));
    }
    if has("PF") && has("SD") {
        return Err(ScoreRejection::ConflictingMods("perfect with sudden death"));
    }
    if ruleset == Ruleset::Osu && has("AP") && (has("SO") || has("RX")) {
        return Err(ScoreRejection::ConflictingMods(
            "autopilot with spun out/relax",
        ));
    }
    if ruleset == Ruleset::Mania {
        if has("HD") && has("FI") {
            return Err(ScoreRejection::ConflictingMods("hidden with fade in"));
        }
        if acronyms.iter().filter(|a| is_key_mod(a)).count() > 1 {
            return Err(ScoreRejection::ConflictingMods("multiple key mods"));
        }
    }
    // Category resolution and support matrix.
    if has("AP") {
        Ok(ModOutcome {
            category: RankingCategory::Autopilot,
            known,
        })
    } else if has("RX") {
        if ruleset == Ruleset::Mania {
            return Err(ScoreRejection::UnsupportedCategory {
                category: RankingCategory::Relax,
                ruleset,
            });
        }
        Ok(ModOutcome {
            category: RankingCategory::Relax,
            known,
        })
    } else {
        Ok(ModOutcome {
            category: RankingCategory::Vanilla,
            known,
        })
    }
}

fn is_key_mod(acronym: &str) -> bool {
    matches!(
        acronym,
        "1K" | "2K" | "3K" | "4K" | "5K" | "6K" | "7K" | "8K" | "9K" | "COOP"
    )
}

fn has_key_mod(acronyms: &[String]) -> bool {
    acronyms.iter().any(|a| is_key_mod(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stable(bits: u32) -> ModConfiguration {
        ModConfiguration::Stable { legacy_bits: bits }
    }

    fn lazer(acronyms: &[&str]) -> ModConfiguration {
        ModConfiguration::Lazer {
            acronyms: acronyms.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn nomod_is_vanilla_for_all_rulesets() {
        for ruleset in Ruleset::ALL {
            let outcome = validate_mods(&stable(0), ruleset).unwrap();
            assert_eq!(outcome.category, RankingCategory::Vanilla);
            assert!(outcome.known);
        }
    }

    #[test]
    fn unknown_stable_bits_are_rejected() {
        assert!(matches!(
            validate_mods(&stable(1 << 31), Ruleset::Osu),
            Err(ScoreRejection::UnknownModBits(bits)) if bits == 1 << 31
        ));
    }

    #[test]
    fn automation_mods_are_rejected() {
        assert!(matches!(
            validate_mods(&stable(legacy_bits::AUTOPLAY), Ruleset::Osu),
            Err(ScoreRejection::NonCompetitiveMods)
        ));
        assert!(matches!(
            validate_mods(&lazer(&["CN"]), Ruleset::Osu),
            Err(ScoreRejection::NonCompetitiveMods)
        ));
    }

    #[test]
    fn category_support_matrix_is_enforced() {
        // Relax: osu/taiko/catch yes, mania no.
        for ruleset in [Ruleset::Osu, Ruleset::Taiko, Ruleset::Catch] {
            let outcome = validate_mods(&stable(legacy_bits::RELAX), ruleset).unwrap();
            assert_eq!(outcome.category, RankingCategory::Relax);
        }
        assert!(matches!(
            validate_mods(&stable(legacy_bits::RELAX), Ruleset::Mania),
            Err(ScoreRejection::UnsupportedCategory {
                category: RankingCategory::Relax,
                ruleset: Ruleset::Mania
            })
        ));
        // Autopilot: osu only.
        assert_eq!(
            validate_mods(&stable(legacy_bits::AUTOPILOT), Ruleset::Osu)
                .unwrap()
                .category,
            RankingCategory::Autopilot
        );
        assert!(matches!(
            validate_mods(&stable(legacy_bits::AUTOPILOT), Ruleset::Taiko),
            Err(ScoreRejection::ModNotSupportedForRuleset { .. })
        ));
    }

    #[test]
    fn mode_inappropriate_mods_are_rejected() {
        // Key mods outside mania.
        assert!(matches!(
            validate_mods(&stable(legacy_bits::KEY4), Ruleset::Osu),
            Err(ScoreRejection::ModNotSupportedForRuleset { .. })
        ));
        // Mirror outside mania.
        assert!(matches!(
            validate_mods(&lazer(&["MR"]), Ruleset::Catch),
            Err(ScoreRejection::ModNotSupportedForRuleset { .. })
        ));
        // Key mods inside mania are fine.
        assert!(validate_mods(&stable(legacy_bits::KEY4), Ruleset::Mania).is_ok());
        assert!(validate_mods(&lazer(&["4K"]), Ruleset::Mania).is_ok());
    }

    #[test]
    fn conflicting_combinations_are_rejected() {
        let cases: &[(ModConfiguration, Ruleset)] = &[
            (
                stable(legacy_bits::DOUBLETIME | legacy_bits::NIGHTCORE),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::DOUBLETIME | legacy_bits::HALFTIME),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::EASY | legacy_bits::HARDROCK),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::NOFAIL | legacy_bits::SUDDENDEATH),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::RELAX | legacy_bits::NOFAIL),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::PERFECT | legacy_bits::SUDDENDEATH),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::AUTOPILOT | legacy_bits::SPUNOUT),
                Ruleset::Osu,
            ),
            (
                stable(legacy_bits::HIDDEN | legacy_bits::FADEIN),
                Ruleset::Mania,
            ),
            (
                stable(legacy_bits::KEY1 | legacy_bits::KEY2),
                Ruleset::Mania,
            ),
            (lazer(&["DT", "NC"]), Ruleset::Osu),
            (lazer(&["EZ", "HR"]), Ruleset::Taiko),
            (lazer(&["RX", "NF"]), Ruleset::Osu),
            (lazer(&["HD", "FI"]), Ruleset::Mania),
            (lazer(&["3K", "4K"]), Ruleset::Mania),
        ];
        for (mods, ruleset) in cases {
            assert!(
                matches!(
                    validate_mods(mods, *ruleset),
                    Err(ScoreRejection::ConflictingMods(_))
                ),
                "expected conflict for {mods:?} on {ruleset:?}"
            );
        }
    }

    #[test]
    fn unknown_lazer_acronyms_are_soft_fail() {
        let outcome = validate_mods(&lazer(&["HD", "ZZ"]), Ruleset::Osu).unwrap();
        assert_eq!(outcome.category, RankingCategory::Vanilla);
        assert!(!outcome.known, "unknown acronyms exclude from competition");
        // Known acronyms stay fully known.
        let outcome = validate_mods(&lazer(&["HD", "DT"]), Ruleset::Osu).unwrap();
        assert!(outcome.known);
    }

    #[test]
    fn lazer_categories_resolve() {
        assert_eq!(
            validate_mods(&lazer(&["RX"]), Ruleset::Osu)
                .unwrap()
                .category,
            RankingCategory::Relax
        );
        assert_eq!(
            validate_mods(&lazer(&["AP"]), Ruleset::Osu)
                .unwrap()
                .category,
            RankingCategory::Autopilot
        );
        assert!(matches!(
            validate_mods(&lazer(&["RX"]), Ruleset::Mania),
            Err(ScoreRejection::UnsupportedCategory { .. })
        ));
    }
}
