//! # nagoya-client-beatmap
//!
//! Bounded `.osu` / `.osz` beatmap parsing for the nagoya! client
//! foundation.
//!
//! Evidence and design contract: `docs/research/client/rulesets.md` §4
//! (beatmap format support) and the binding client-foundation contracts
//! (`nagoya-client-beatmap` section). Format facts are labeled
//! [OBSERVED-PUB] (public osu! wiki documentation); nagoya!-native
//! decisions are [PROPOSED].
//!
//! Implemented here:
//!
//! - [`parse_decimal_ms_to_ns`]: EXACT decimal-millisecond → nanosecond
//!   conversion by decimal string arithmetic (no float round-trip), the
//!   shared helper required by client contracts §2.
//! - [`Beatmap::parse`]: a bounded `.osu` text parser for the
//!   `[General]`, `[Metadata]`, `[Difficulty]`, `[TimingPoints]` and
//!   `[HitObjects]` sections. Circles, sliders, spinners and mania holds
//!   are parsed into the [`HitObject`] enum; UTF-8 BOM is tolerated;
//!   [`ParseLimits`] are enforced while parsing; diagnostics are bounded
//!   and the parser never panics.
//! - [`Beatmap::md5_hex`]: MD5 of the raw `.osu` bytes — the beatmap
//!   identity used for Nagoya server interop
//!   (`nagoya-domain::BeatmapIdentity`; rulesets.md §4 "MD5
//!   preservation"). MD5 is an interop checksum here, never a security
//!   control.
//! - [`extract_osz`]: bounded `.osz` (ZIP) extraction reusing
//!   `nagoya_client_resources::archive::read_zip`, so all archive
//!   security limits (traversal, symlinks, bombs, duplicates) are
//!   enforced by the resources crate.
//!
//! Mode handling ([PROPOSED], client contracts): modes 0–3 (osu!,
//! taiko, catch, mania) parse fully and syntactically; any other `Mode`
//! value is rejected with [`BeatmapError::UnsupportedMode`].
//! Ruleset-specific semantics beyond the shared hit object line format
//! are not interpreted in this crate.
//!
//! Documented gaps for this milestone (client contracts §6):
//!
//! - Slider/spinner/hold *compilation* into gameplay objects is NOT
//!   done here (gameplay crate compiles circles only this milestone).
//! - The `[Events]` section (background, breaks, storyboard) is not
//!   retained; the binding [`Beatmap`] shape has no events field.
//! - `[Colours]` entries are parsed for beatmap-local skins; `[Events]`
//!   storyboards remain ignored. [`BeatmapSkin`] exposes bounded resource
//!   entries/colours/hitsounds as a `SkinProvider` with BMS filtering and
//!   HD/mana config disabled by default; [`extract_osz_bundle`] retains
//!   archive entries for that provider.
//! - Mod application (HR/DT/EZ transforms) is not implemented.
//! - Legacy `.osr` replay parsing lives in a future crate, not here.
//!
//! Dependency rule: this crate depends only on `nagoya-client-resources`
//! plus the approved external crates `thiserror` and `md-5`. No async,
//! no unsafe.

mod beatmap_skin;
mod decimal;
mod model;
mod osz;
mod parser;

pub use beatmap_skin::{BeatmapSkin, BeatmapSkinOptions};
pub use decimal::parse_decimal_ms_to_ns;
pub use model::{
    Beatmap, BeatmapColour, BeatmapError, DifficultySection, GeneralSection, HitObject,
    MetadataSection, ParseLimits, TimingPoint,
};
pub use osz::{extract_osz, extract_osz_bundle, OszBundle};
