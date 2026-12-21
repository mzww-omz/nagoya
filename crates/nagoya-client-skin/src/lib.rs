//! # nagoya-client-skin
//!
//! Legacy skin package parsing, configuration, asset registry,
//! resolution and the original nagoya! default skin for the nagoya!
//! client foundation.
//!
//! Specification: `docs/research/client/skinning.md` (all sections,
//! especially §2 package/config model, §3 asset naming, §4 SD/HD, §5
//! animations, §6 audio, §7 colors, §8 fallback, §10 import/caching,
//! §11 malformed table, §13 fixture recipes) and
//! `docs/research/client/skin-compatibility.md` §4–§5 (profiles and
//! the F00–F11 fixture tables with expected traces).
//!
//! Evidence labels used throughout (skinning.md §1): **[OBSERVED-PUB]**
//! public osu! wiki documentation, **[OBSERVED-REF]** pinned ppy/osu
//! lazer reference, **[PROPOSED]** original nagoya! requirement,
//! **[UNRESOLVED]** open compatibility question. Nothing in this crate
//! is claimed to be stable-compatible; native behavior is [PROPOSED]
//! until actual-client verification (ADR-0006 evidence levels).
//!
//! Modules:
//!
//! - [`config`]: bounded `skin.ini` parser, typed settings, versions,
//!   diagnostics.
//! - [`package`]: immutable `SkinPackage` import from directories and
//!   `.osk` archives with security/resource limits and an all-entry
//!   content hash.
//! - [`registry`]: independent logical-asset metadata and the sample
//!   filename mapper.
//! - [`resolver`]: provider chain, SD/HD textures, atomic animations,
//!   banked samples, combo colors — with full lookup traces.
//! - [`default_skin`]: the original synthesized default skin
//!   (fallback completeness with zero external assets).
//! - [`manager`]: generation-based skin switching.
//! - [`fixtures`]: deterministic in-code F00–F11 fixture generator
//!   (no binary assets committed; every package carries PROVENANCE).
//!
//! Dependency rule: this crate depends only on
//! `nagoya-client-resources`, `nagoya-domain` (for `Ruleset` only),
//! `thiserror` and `png` (decoder limits always configured). No
//! gameplay/render/UI types, no async, no unsafe.
//!
//! Documented milestone gaps (see also the module docs):
//!
//! - Registry breadth: representative families of skinning.md §3.2
//!   only; the full public wiki catalog audit (SK-F51–SK-F54, SK-F60)
//!   is a milestone exit criterion, not yet met. Old spinner family,
//!   particles, most interface screens, taiko bar/roll breadth, catch
//!   fruit list and mania hold/stage/lighting elements are missing.
//! - Per-element origin/anchor/blend/suggested-size metadata (SK-F60)
//!   and version ranges per element are not yet in [`registry`].
//! - The stable 800-pixel HD threshold and beatmap-local HD exception
//!   (OPEN-05), inline `//` comment stripping (OPEN-02), legacy text
//!   encodings (OPEN-02), exact custom-bank suffix rules (OPEN-07),
//!   mania hold-part config keys (OPEN-08) and stable duplicate-scalar
//!   confirmation (OPEN-03) remain unresolved and are implemented with
//!   the documented reference/strict profiles only.
//! - Lazer serialized layout JSON and editor components are explicitly
//!   out of scope (SK-F74/SK-F75).
//! - Caches (skinning.md §10.3) live in `nagoya-client-resources`;
//!   this crate keys every lookup by package hash/generation so stale
//!   entries are unreachable, but does not itself implement the LRU
//!   caches in this milestone.

pub mod cache;
pub mod config;
pub mod default_skin;
pub mod fixtures;
pub mod image;
pub mod manager;
pub mod package;
pub mod registry;
pub mod resolver;
