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
//! Phase A completion (2026-12-21):
//! - Full public catalog registry (47/32/18/33 gameplay + 161 Interface +
//!   107 concrete sounds) with origin, blend, timing class, loop flag,
//!   formats, version ranges, suggested size and BMS metadata; documented
//!   pippidon/catcher names and cursor family; version gates.
//! - Typed configuration fixes (default overlap −2, combo burst list,
//!   General/Colours keys, full `[Mania]` key set with keyed transforms and
//!   config-path cleaning), explicit compatibility profiles, ordered combo
//!   colour model, malformed-input diagnostics.
//! - Provider chain with format probing, case fallback, root-folder
//!   normalization, per-provider HD gating, transparency/version/invalid
//!   handling, timing classes, sample parity options and bounded
//!   content-keyed caches (decoded textures, negative/plan lookups).
//! - Image decoding covers PNG (interlaced, palette+tRNS, 16-bit) and JPEG
//!   with bounded pixel/byte limits.
//!
//! Remaining documented unknowns ([UNRESOLVED]/UNKNOWN) stay explicit in
//! `docs/research/client/skin-resource-catalog.md` §9 and
//! `skin-implementation-gap-analysis.md`: exact stable-vs-lazer divergences
//! for comments/booleans/version handling, `AllowTransparentColours`,
//! `TriangleColours` diagnostics, custom-bank suffix edge semantics, legacy
//! text encodings and actual-client conformance on Windows targets. No
//! stable-compatibility claim is made without same-hash actual-client
//! evidence (ADR-0006/ADR-0017).
//!
pub mod cache;
pub mod config;
pub mod default_skin;
pub mod fixtures;
pub mod image;
pub mod manager;
pub mod package;
pub mod registry;
pub mod resolver;
