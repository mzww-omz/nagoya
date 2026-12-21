# Skin compatibility matrix and conformance plan

Companion to `skinning.md`. This document tracks **research and
verification status**, distinct from implemented support. The headless
nagoya! skin resolver (`nagoya-client-skin`) has partial S1 fixture coverage;
same-fixture comparison against reference clients is pending. An
actual-client **comparison** of original diagnostic fixtures against
osu!stable and osu!lazer was performed 2026-12-20/21 and is recorded
separately in
[`docs/verification/client-skin-conformance.md`](../../verification/client-skin-conformance.md)
(hashes, client builds, procedures, per-fixture PASS/FAIL/BLOCKED/NOT
TESTED). It does not, by itself, promote any nagoya! feature to S2/S3.

The VPS research cycle (2026-12-20) adds the reference-confirmed semantics
in `skinning.md` §15, full element catalog (`skin-resource-catalog.md`),
and implementation audit (`skin-implementation-gap-analysis.md`). Stable
static metadata findings are recorded in `stable-assembly-inspection.md`.
The BT-D procedures in `skin-behavioral-tests.md` §4 remain unexecuted as
written; consult the separate Mac F-series observations below before
selecting follow-up experiments.

## 1. Status model

### 1.1 Evidence status

| Code | Meaning |
|---|---|
| **PUB** | Behavior is described in public osu! wiki documentation at commit `f7a76278011d3de649cf1ccf6b2b0b02a0512669`; stable binary behavior is not independently verified here |
| **REF** | Behavior is identified in pinned ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`; this establishes lazer behavior only |
| **SPEC** | Original nagoya! behavior is fully specified in `skinning.md` |
| **OPEN** | A compatibility question remains unresolved and has a concrete test below |
| **DEFER** | Deliberately outside the first legacy-gameplay-skin milestone |

Mission evidence labels (2026-12-20 cycle, used across the companion
documents): **OBSERVED** (actual client), **INSPECTED** (authorized
implementation inspection), **DOCUMENTED** ≡ PUB above, **REFERENCE** ≡
REF above, **INFERRED**, **UNKNOWN** ≡ OPEN, **CONFLICTING** (sources
disagree), **PROPOSED** ≡ SPEC above.

### 1.2 Conformance levels

Adapted from ADR-0006; a feature occupies only one level at a time.

| Level | Required evidence | Current status |
|---|---|---|
| **S0 — specified** | Public/reference evidence and an original requirement exist | Specified features not yet fixture-tested |
| **S1 — fixture-tested** | Independently generated fixtures pass against nagoya! | **Partial** — F00–F11 core families pass (skin+render 174 tests on 2026-12-20; re-run 2026-12-21 with input/audio: 218 passed across skin/render/input/audio); catalog-breadth, cursor, mania-breadth, taiko-prefix and profile-divergence fixtures NOT yet implemented (see gap analysis) |
| **S2 — cross-client compared** | Same fixture run against nagoya! and a comparison client; logical outcomes recorded | **None yet** (BT-D01–D15 procedures defined; same-fixture Nagoya comparison pending) |
| **S3 — actual-client verified** | Actual stable/lazer client result recorded with version, host, fixture hash, and PASS/FAIL/BLOCKED/NOT TESTED | **Nagoya S3 NOT TESTED**; reference-client comparison recorded 2026-12-20/21 (see [client-skin-conformance.md](../../verification/client-skin-conformance.md)) |

A public wiki statement alone never promotes a feature to S3. “Supported”
may be used for a feature only after its required S1 tests pass;
“stable-compatible” additionally requires the relevant S3 evidence.

## 2. Feature compatibility matrix

The **target** column describes the first nagoya! milestone. It is not a
claim that the feature has been implemented.

| ID | Feature | Evidence | First-milestone target | Status / verification |
|---|---|---|---|---|
| SK-F01 | Directory and `.osk` package input | PUB, REF | Both; immutable content-hash manifest | SPEC; F10/F11 |
| SK-F02 | Missing `skin.ini` → `latest` | PUB, REF | Supported with diagnostic | SPEC; F01 |
| SK-F03 | Present INI without `Version` → 1.0 | PUB, REF | Supported | SPEC; F00 |
| SK-F04 | Versions 1.0, 2.0, 2.1, 2.2 | PUB | Parse and apply documented gates | SPEC; F02 |
| SK-F05 | Versions 2.3, 2.4, 2.5 | PUB | Parse and apply catch/mania gates | SPEC; F02/F07/F12 |
| SK-F06 | Versions 2.6, 2.7, `latest` | PUB, REF | Parse and resolve explicitly | SPEC; F02 |
| SK-F07 | Unknown future version | OPEN | Warn and use declared compatibility profile | OPEN-01 |
| SK-F08 | Case-sensitive keys and `[Colours]` spelling | PUB | Preserve; diagnose unknown variants | SPEC; F09 |
| SK-F09 | First-`:` key/value split and whitespace | REF | Match reference profile | SPEC; F09 |
| SK-F10 | Blank lines and full-line `//` comments | REF | Support with bounded reader | SPEC; F09 |
| SK-F11 | Inline `//` comments | REF | Reference-profile behavior; stable comparison needed | OPEN-02 |
| SK-F12 | Unknown sections and keys | PUB, REF | Warn; isolate from known settings | SPEC; F09 |
| SK-F13 | Duplicate scalar keys | REF | Last parsed dictionary value; test stable | OPEN-03 |
| SK-F14 | Legacy text encoding | OPEN | UTF-8 first; deterministic legacy fallback only if verified | OPEN-02 |
| SK-F15 | Boolean `0`/`1` settings | PUB, REF | Parse and validate strictly | SPEC; F06/F09 |
| SK-F16 | Integer/decimal invariant-culture numbers | PUB, REF | Parse without locale dependence | SPEC; F07/F09 |
| SK-F17 | RGB and RGBA colors | PUB, REF | Per-setting alpha policy; 8-bit channels | SPEC; F06 |
| SK-F18 | Combo colors and index/offset mapping | PUB, REF | Fixture-driven compat profile | OPEN-03 |
| SK-F19 | General cursor/slider/spinner settings | PUB | Data-driven typed settings | SPEC; F02/F06 |
| SK-F20 | Font prefixes and overlap | PUB, REF | `default`/`score` defaults and signed overlap | SPEC; F06 |
| SK-F21 | Root-relative logical asset names | PUB, REF | Independent `AssetId` mapper | SPEC; F03/F12 |
| SK-F22 | Custom font/mania image paths | PUB, REF | Confined package-relative paths only | SPEC; F07/F10 |
| SK-F23 | Host-independent case handling | OPEN | Reject case-colliding packages | OPEN-04; F10 |
| SK-F24 | Reserved `taiko` override folder | PUB | Ruleset-scoped provider | SPEC; F12 |
| SK-F25 | SD PNG assets | PUB | Decode with pixel/byte limits | SPEC; F03 |
| SK-F26 | `@2x` assets and scale denominator | PUB, REF | Prefer/fallback per explicit policy | SPEC; F03 |
| SK-F27 | Stable 800-pixel HD threshold | PUB | Compat profile only after comparison | OPEN-05 |
| SK-F28 | Beatmap-local HD exception | REF | Reference profile; stable comparison needed | OPEN-05 |
| SK-F29 | HD dimension mismatch | OPEN | Warn; preserve logical size, no distortion | SPEC; F03 |
| SK-F30 | Numbered animation frames from zero | PUB, REF | Contiguous prefix from frame zero | SPEC; F04 |
| SK-F31 | Element-specific animation separators | PUB | Registry-driven separator | SPEC; F04 |
| SK-F32 | Animation gaps | REF | Stop at first gap and warn; stable comparison needed | OPEN-06 |
| SK-F33 | Static versus frame-zero precedence | PUB, REF | Element/screen-specific registry rule | OPEN-06 |
| SK-F34 | No cross-provider frame mixing | REF | Required | SPEC; F04/F08 |
| SK-F35 | Default 60 FPS animation timing | REF | Reference profile | SPEC; F04 |
| SK-F36 | `AnimationFramerate` and exceptions | PUB, REF | Explicit timing class per element | SPEC; F04 |
| SK-F37 | BPM/event-driven animation timing | PUB | Element-specific implementation and tests | OPEN-06 |
| SK-F38 | wav/mp3/ogg sample order | PUB, REF | Ordered candidates with trace | SPEC; F05 |
| SK-F39 | Normal/soft/drum hitsound banks | PUB, REF | Bank/suffix-aware resolver | SPEC; F05 |
| SK-F40 | Custom sample-bank suffix rules | REF | Reference profile; stable comparison needed | OPEN-07 |
| SK-F41 | Universal sample last resort | REF | Ordered final candidate | SPEC; F05 |
| SK-F42 | Looping slider/spinner/pause samples | PUB | Explicit start/stop scheduling | SPEC; F05 + gameplay tests |
| SK-F43 | Layered hitsounds and combo-burst sounds | PUB | Typed config plus gameplay scheduling | SPEC; F05 |
| SK-F44 | Nightcore skin-sample behavior | PUB | Skin source retained; rate applied at playback | SPEC; gameplay mod tests |
| SK-F45 | Taiko-specific sample sets | PUB | Ruleset-aware candidates | SPEC; F05/F12 |
| SK-F46 | Transparent-image suppression | PUB | `PresentTransparent` stops fallback | SPEC; F08 |
| SK-F47 | Missing optional asset fallback | PUB, REF | Next provider then original default | SPEC; F00/F08 |
| SK-F48 | Invalid encoded asset fallback | OPEN | Warn and treat as missing; no partial decode | SPEC; F09 |
| SK-F49 | Independent skin/color/hitsound switches | REF | Three independent options | SPEC; F08 |
| SK-F50 | Storyboard sound exception | REF | Keep outside hitsound-disable switch if supported | DEFER pending storyboard scope |
| SK-F51 | osu! circle/slider/spinner element registry | PUB | Full public catalog coverage | SPEC; F12 + catalog audit |
| SK-F52 | osu!taiko element/sample registry | PUB | Full public catalog coverage | SPEC; F05/F12 |
| SK-F53 | osu!catch element/color registry | PUB | Full public catalog coverage | SPEC; F12 |
| SK-F54 | osu!mania element/keycount registry | PUB, REF | Full public catalog and config coverage | SPEC; F07/F12 |
| SK-F55 | Repeated `[Mania]` sections | PUB, REF | Exact keycount selection | SPEC; F07 |
| SK-F56 | Duplicate mania keycount | REF | First wins in reference profile; stable comparison needed | OPEN-08 |
| SK-F57 | Missing/excess mania array entries | PUB, REF | Defaults/diagnostics and hard bounds | SPEC; F07 |
| SK-F58 | Invalid mania array number → zero | REF | Optional reference-compat profile only | OPEN-08 |
| SK-F59 | Mania 480-baseline positions and 1.6 scale | PUB, REF | Element-specific coordinate conversion | SPEC; F07 |
| SK-F60 | Per-element origin/anchor/blend/size metadata | PUB | Independent data registry | SPEC; catalog audit |
| SK-F61 | Straight-alpha internal color representation | SPEC | Convert at renderer boundary | SPEC; F06 |
| SK-F62 | Stable tint/grayscale equations | OPEN | No compatibility claim until measured | OPEN-09 |
| SK-F63 | Beatmap → ruleset → user → default fallback | REF, SPEC | Explicit configurable chain with trace | SPEC; F08 |
| SK-F64 | Lazer special classic fallback | REF | Not required initially; document if emulated | DEFER |
| SK-F65 | Atomic `.osk` import and metadata fallback | REF, SPEC | All-resource content hash; atomic publish | SPEC; F10/F11 |
| SK-F66 | Archive subfolder/root normalization | REF | Deterministic normalized manifest | OPEN-10; F10 |
| SK-F67 | Duplicate/conflicting archive filenames | REF, SPEC | Reject ambiguity; never host-dependent | SPEC; F10 |
| SK-F68 | ZIP traversal/symlink/compression limits | SPEC | Reject before extraction/publication | SPEC; F10 |
| SK-F69 | Image/audio/INI resource limits | SPEC | Bounded incremental decode and parse | SPEC; F09/F10 |
| SK-F70 | Generation-based skin switching | SPEC | Atomic publish; old session retains handles | SPEC; F11 |
| SK-F71 | Mid-gameplay reload behavior | PUB, SPEC | Defer or pause-boundary switch | SPEC; F11 |
| SK-F72 | Byte-bounded LRU caches | SPEC | Parsed/encoded/GPU/PCM/plan caches | SPEC; F11 + soak test |
| SK-F73 | Structured validation report | SPEC | Path/line/asset/severity diagnostics | SPEC; F09/F10 |
| SK-F74 | Lazer serialized layout JSON | REF | Not legacy INI; separate future profile | DEFER |
| SK-F75 | Lazer editor/argon/triangles components | REF | Outside legacy gameplay-skin milestone | DEFER |
| SK-F76 | Original default skin and fixture provenance | SPEC | Synthesized geometry/PCM only | SPEC; all fixtures |
| SK-F77 | Inline `//` comment stripping | REF (established 2026-12-20: `LegacyDecoder.StripComments` cuts at first `//` index>0) | Reference profile strips; strict keeps full-line only; stable comparison BT-D01 | OPEN-02 (stable UNKNOWN); GAP-P01 |
| SK-F78 | Unknown-section fallback | REF (established: unknown section resets to `[General]`, `LegacyDecoder.ParseStreamInto`) | Reference profile parses following keys as General; strict isolates; BT-D02 | OPEN (stable UNKNOWN); GAP-P02 |
| SK-F79 | Boolean integer acceptance | REF (`genericLookup` accepts any int, ppy/osu#18579) vs PUB (0/1 only) — CONFLICTING | Profile-selectable; BT-D03 | CONFLICTING; GAP-P03 |
| SK-F80 | Combo colour list model | REF (append in file order, duplicates accumulate, 0-based modulo) vs nagoya slot model; PUB internally inconsistent — CONFLICTING | Reference profile append-list; BT-D04 | CONFLICTING/OPEN-03; GAP-P04 |
| SK-F81 | Version gates on element semantics | REF (8 gates established, skinning.md §15.2) + PUB (Versions changelog) | Data-driven gates against resolved version | NOT IMPLEMENTED; GAP-R04; BT-D15 |
| SK-F82 | Per-element animation timing classes | REF (judgements 60fps, followpoint config-rate looping, sliderb empty-separator velocity-scaled, mania 20fps/30ms/LightFramePerSecond, catcher config-rate) + PUB (FAQ exceptions) | Registry timing-class metadata | NOT IMPLEMENTED; GAP-R05/R07; BT-D05/D06 |
| SK-F83 | `AnimationFramerate` ≤ 0 semantics | REF (`1000/frameCount`, one second total) + PUB (default −1 = one second) vs nagoya 60 fps default | Profile decision required | Divergence recorded; GAP-P07; BT-D05 |
| SK-F84 | Taiko sample `taiko-` prefix | REF (`LegacyTaikoSampleInfo` inserts prefix into every candidate) | Ruleset-aware candidate generation | NOT IMPLEMENTED; GAP-R07 |
| SK-F85 | Sample basename fallback + `Gameplay/` prefix candidates | REF (`getFallbackSampleNames`, `HitSampleInfo.LookupNames`) | Candidate generation extension | NOT IMPLEMENTED; GAP-R07; stable relevance UNKNOWN |
| SK-F86 | Beatmap-local skin semantics | REF (`LegacyBeatmapSkin`: config from `.osu`, HD disabled, version suppressed, offset-inclusive combo index, custom banks enabled, mania config disabled, 3 independent switches) + PUB (FAQ) | Beatmap provider wiring in `nagoya-client-beatmap` | NOT IMPLEMENTED; GAP-R14; BT-D08 |
| SK-F87 | Cursor family resources | PUB (`Skinning/Interface` cursor section) + REF (`LegacyCursor`/`LegacyCursorTrail`, trail mode by `cursormiddle` provider coherence, ripple frames, `star2` rename) | Registry + resolver + render wiring | NOT IMPLEMENTED; GAP-R02; fixture `cursor` ready |
| SK-F88 | Mania coordinate transforms | REF (×1.6 scale, HitPosition clamp [240,480], ColumnWidth default 48 logical, ColumnLineWidth default 2 unscaled) + PUB (480-baseline) | Transform layer in mania config | NOT IMPLEMENTED; GAP-P11/P12; BT-D12 |
| SK-F89 | Full `[Mania]` key breadth (~55 keys) | PUB (`Skinning/skin.ini` `[Mania]` + Blank templates) + REF (`LegacyManiaSkinDecoder`) | Typed per-keycount config extension | NOT IMPLEMENTED; GAP-P11 |
| SK-F90 | Full element catalog coverage | PUB (osu! 47, taiko 32, catch 18, mania 33, Interface 161, Sounds 107 concrete + 3 templates) | Registry data tables from `skin-resource-catalog.md` | NOT IMPLEMENTED (~60 representative assets); GAP-R01/R19 |
| SK-F91 | Case-insensitive lookup policy | UNKNOWN (host-dependent; stable Windows case-insensitive FS) | Deterministic proposed fallback policy | OPEN-04; GAP-R09; BT-D10 |
| SK-F92 | `.osk` root-folder normalization | UNKNOWN (reference importer behavior not fully determined from pinned tree) | Policy decision after lab evidence | OPEN-10; GAP-R10; BT-D11 |
| SK-F93 | Interlaced/palette/16-bit PNG handling | INSPECTED (nagoya rejects interlaced; palette transparency undetected) | Decoder capability extension | GAP-R11/R12; BT-D13 |
| SK-F94 | `.jpg` element formats | PUB (`menu-background.jpg` jpg-only; pause-overlay/fail-background jpg allowed, png preferred) | Per-element format lists in registry | NOT IMPLEMENTED (png-only candidates); GAP-R13 |
| SK-F95 | Stable skin class hierarchy (base + per-ruleset subclasses) | INSPECTED-STABLE 2026-12-20 (`stable-assembly-inspection.md` §6.1: `Skin`, `SkinOsu`, `SkinFruits`, `SkinMania`) | Mirrors lazer's per-ruleset legacy transformers (structurally convergent) | Evidence recorded; taiko subclass naming UNKNOWN |
| SK-F96 | Stable `[General]`/`[Fonts]`/`[Mania]` configuration metadata | INSPECTED-STABLE 2026-12-20 (§6.2–6.3: readable field names match documented keys) | Corroborates the documented key set; parser acceptance, literal spelling and case sensitivity require observation | Field names verified; parser semantics UNKNOWN (encrypted strings) |
| SK-F97 | Stable mania/style enum numeric values | INSPECTED-STABLE 2026-12-20 (§6.4: `ManiaNoteBodyStyle` Stretch=0/RepeatTop=2/RepeatBottom=3/RepeatTopAndBottom=4, value 1 absent; `ComboBurstStyle` Left=0/Right=1/Both=2; `ManiaSpecialStyle` None=0/Left=1/Right=2; `SampleSet` Normal=1/Soft=2/Drum=3; `Origins` 10 values; `LoopTypes` LoopForever=0/LoopOnce=1) | Convergent with lazer reference enums — use these values in config parsing | **CLOSED for enum values** (convergent REFERENCE+INSPECTED-STABLE); behavioral semantics still OPEN |
| SK-F98 | Stable binary skin field/type metadata | BINARY-INSPECTED Phase II 2026-12-21 (`binary-evidence-index.md` §5, REA `ev_689c3d9e…`/`ev_5ebc2aa3…`): `Skin.AllowTransparentColours`, `SkinOsu.TriangleColours`, `SkinOsu.ComboSoundBursts` generic integer collection, `SkinOsu.Version` r8 + `isLatestVersion`, `SkinFruits` three colour fields, `SkinMania` keyed/optional maps and float collections; 4 skin types, 71 fields, 56 methods, 0 loaded user strings in selected bodies | Corroborates documented vocabulary and flags keyed/optional semantics; INI spellings/behavior for new fields UNKNOWN | BINARY-INSPECTED; gaps GAP-P17–P19 |
| SK-F99 | Host-specific macOS/Wine runtime probes (Phase II) | RUNTIME-OBSERVED 2026-12-21 (`client-skin-conformance.md` §7): F10 combo slot last-wins, F11 inline comment stripped, F12 integer rate 1 ~1 s/frame looping, F13 palette+tRNS suppression, F14 reload chord inconclusive | Host-specific corroboration only; not generalized to Windows target; binary evidence remains source of truth where readable | RUNTIME-OBSERVED (macOS/Wine); Windows contract UNKNOWN |

## 3. Unresolved requirements register

Updated 2026-12-20: several questions now have **established reference
behavior** (REFERENCE, skinning.md §15) — what remains open is the
**stable** side, with a defined differential procedure (BT-D*) in
`skin-behavioral-tests.md` §4 for each. No unresolved item may be
closed by assumption. Close it with a cited public source, a pinned
reference symbol, or an actual-client result.

| ID | Question | Why it matters | Next evidence action |
|---|---|---|---|
| OPEN-01 | How should a version newer than the client supports be handled? | Prevents silent semantic changes after upgrades | Compare one future-version fixture in stable/lazer; record warning and selected semantics |
| OPEN-02 | Exact inline-comment, duplicate-line, and legacy-encoding rules **in stable** | Affects real-world INI parsing and metadata | Reference behavior established (skinning.md §15.1: inline `//` stripped; last-wins duplicates; UTF-8+BOM). Stable side: run BT-D01 (inline comments) and encoding fixtures on the macOS lab |
| OPEN-03 | Duplicate scalar and combo-color ordering/index offsets **in stable** | Changes colors and settings throughout gameplay | Reference model established (append-in-file-order, 0-based modulo; wiki text CONFLICTING). Stable side: BT-D04 ordered colour fixture with distinct channel values |
| OPEN-04 | Case sensitivity and case-colliding resource names | Host-dependent lookup would break determinism/security | Same package on Windows, Linux, macOS; record selected entry or error |
| OPEN-05 | Stable HD threshold and beatmap-local exceptions | Selects different pixels and scale | Reference behavior established (beatmap skins disable HD lookup entirely). Stable side: BT-D07 (800 px threshold) and BT-D08 (beatmap-local order) |
| OPEN-06 | Animation gaps, static/frame-zero precedence, separators, BPM/event timing **in stable** | Changes visible frame sequence and timing | Reference behavior established (§15.4: stop at first gap; per-element timing classes). Stable side: BT-D05 (frame durations), BT-D06 (gap), BT-D15 (version gates) |
| OPEN-07 | Custom sample-bank suffix and universal fallback details **in stable** | Selects wrong hitsound or unintended bank | Reference behavior established (§15.4: LookupNames order, basename fallback, EndsWith filtering, universal last). Stable side: BT-D09 tone-identified capture |
| OPEN-08 | Mania duplicate keycounts, invalid arrays, and missing-keycount fallback **in stable** | Changes stage layout and note images | Reference behavior established (first-wins duplicates; invalid entries read as 0; empty default config synthesized). **Enum-value half CLOSED 2026-12-20**: stable binary metadata confirms `ManiaNoteBodyStyle`/`ComboBurstStyle`/`ManiaSpecialStyle` numeric values identical to the lazer reference (`stable-assembly-inspection.md` §6.4–6.5). Behavioral half (duplicates/arrays/fallback) still open: BT-D12 keycount/array fixture matrix |
| OPEN-09 | Tint, grayscale, blend, and alpha equations | Affects visual conformance without changing logical lookup | Small known RGBA markers; compare numerical output where capture permits |
| OPEN-10 | Archive root/subfolder and conflicting-name normalization | Determines whether valid packages import identically | Sorted ZIP fixtures with root folder, nested entries, duplicates, and case collisions |
| OPEN-11 | Exact fallback order for every element class | A single global chain may be wrong for beatmap colors/samples/layouts | Provider-marker fixture for texture/config/color/sample/drawable lookups |
| OPEN-12 | Invalid image/audio decode recovery | Determines whether one bad asset invalidates package or only itself | Truncated and header-corrupt fixtures; record fallback and diagnostics |

No unresolved item may be closed by assumption. Close it with a cited
public source, a pinned reference symbol, or an actual-client result.

Actual-client comparison evidence (2026-12-20/21, original fixtures; see
[client-skin-conformance.md](../../verification/client-skin-conformance.md)):
OPEN-01 F09 `Version: 9.9` loaded/rendered in both clients (internal
resolution/warning NOT TESTED); OPEN-02/03 F02/F02b showed BOM/comments/
bad-line isolation and last-wins duplicate `Name`, but a cross-client
divergence for duplicate `Combo1` (Stable appears last-wins, Lazer
appends) and first combo index 1 in both; OPEN-05 explicit
`HighResolution` 0/1 selected SD vs `@2x` approach/cursor in Stable and
Lazer always used `@2x` (800-pixel auto-threshold and isolated
`hitcircle@2x` color NOT TESTED); OPEN-06 both clients stop at the first
animation gap (frame 3 unused), static fallback works, decimal
`AnimationFramerate` is warned/rejected by Stable and silently ignored
by Lazer, exact timing NOT TESTED; OPEN-08 mania actual-client gameplay
NOT TESTED; OPEN-12 corrupt PNG fallback/no-crash PASS in both, corrupt
WAV audio BLOCKED/NOT TESTED. OPEN-04/07/09/10/11 remain unmeasured by
this run.

Phase II (2026-12-21) added host-specific macOS/Wine probes (F10–F14)
and REA binary metadata (`binary-evidence-index.md`); the normative
contract is `skinning.md` §16. Results: F10 duplicate/out-of-order combo
observed slot last-wins (green first hit); F11 inline `//` comment on a
colour value observed stripped (Combo2 parsed); F12 integer
`AnimationFramerate: 1` observed cycling 3 contiguous scorebar frames at
~0.9 s sampled per frame; F13 palette+tRNS transparent hitcircle/
approachcircle observed suppressed without fallback; F14 Ctrl+Alt+Shift+S
reload chord delivered at song select produced no visible cursor change
(inconclusive/blocked, not generalized). These are RUNTIME-OBSERVED on
macOS Wine 11.19 only; the stable Windows contract remains UNKNOWN where
binary strings/behavior are encrypted, and binary metadata is the
source of truth where readable. OPEN-04/07/08/09/10/11 and audio/mania/
screen-family verification remain open as tracked below.

## 4. Conformance profiles

A single resolver can support multiple explicitly selected profiles;
results must never be blended silently.

| Profile | Purpose | Rules |
|---|---|---|
| `strict` | nagoya! native packages and security validation | Reject ambiguity and invalid typed values; original defaults; deterministic paths |
| `legacy-public` | Publicly documented legacy packages | Version gates, conventional names, SD/HD, animations, banked audio, provider fallback |
| `lazer-reference` | Match identified ppy/osu @ `88a1332` behavior | Adds reference-specific lookup, parsing, and fallback details cited in `skinning.md` |
| `stable-compat` | Seek stable behavioral equivalence | Enabled per feature only after its OPEN item has actual-client evidence |

A test report must name the profile. Passing `lazer-reference` fixtures
does not prove `stable-compat`.

## 5. Independent fixture manifests and expected traces

All assets are generated from `skinning.md` §13 recipes. Expected values
below are derived independently from the public/reference rules; they are
not captures from a nagoya! encoder or resolver.

### 5.1 Configuration fixtures

| Fixture | Independent input | Expected result |
|---|---|---|
| F00 | Empty INI; one `marker.png` | Version 1.0; default settings/colors; marker resolves; no fatal issue |
| F01 | No INI; `marker.png` | Resolved version equals profile's latest (2.7 for the pinned lazer reference); `missing-ini` info |
| F02a | `Version: 2.0` | Numeric version 2.0; v2.0 semantics enabled |
| F02b | `Version: latest` | Resolved numeric version recorded; `latest` warning retained |
| F06a | `Combo1: 1,2,3,4` in an RGB-only context | Color `(1,2,3,255)`; alpha `4` ignored where the setting is RGB-only |
| F06b | `CursorCentre: 0` | Top-left origin policy; `1` selects center |
| F06c | `HitCirclePrefix: custom` and `HitCircleOverlap: -2` | Font candidates use `custom-0`…; overlap `-2` preserved |
| F07a | `[Mania] Keys: 4`, two column widths | Exact 4K config selected; missing entries use defaults |
| F07b | Width list longer than column count | Excess entries ignored with warning; no out-of-bounds write |
| F07c | Two `Keys: 4` sections | `lazer-reference`: first configuration remains effective; duplicate warning in nagoya! report |
| F09a | Unknown section plus valid setting after it | Unknown-section warning; valid later setting remains isolated and parseable |
| F09b | Invalid color on one line; valid color on next | First color rejected with line number; second color retained |

### 5.2 Texture and animation fixtures

| Fixture | Provider contents | Request/profile | Expected trace |
|---|---|---|---|
| F03a | User has `marker.png` and `marker@2x.png` | `marker`, high-resolution | User `marker@2x.png`, scale denominator 2; SD not consulted |
| F03b | User has only `marker.png` | Same | User `marker.png`, scale denominator 1 |
| F03c | User has only `marker@2x.png` | Same | User HD asset, scale denominator 2 |
| F03d | Same as F03a | Low-resolution | User `marker.png`, scale denominator 1; HD ignored |
| F03e | Beatmap has SD; user has HD | Beatmap-eligible asset | Beatmap SD wins before user HD; provider order is not global “HD first” |
| F04a | Frames 0,1,2 with pixel values 0,1,2 | Animation at controlled times | Exactly three frames from one provider; frame index computed from time |
| F04b | Frames 0,1,3 | Animation | Frames 0,1 only; missing frame 2 stops sequence; frame 3 reported unused |
| F04c | User frame 0; default frames 0,1 | Animation | Entire sequence from user if its sequence is valid; no default frame 1 appended |
| F04d | No frames; static asset present | Animatable request | Static fallback from selected provider |
| F04e | `AnimationFramerate: 20` | Config-driven animation | 50 ms per frame in reference profile; default 16.666… ms otherwise |
| F08a | Beatmap transparent, user opaque | Texture request | `PresentTransparent` from beatmap; user/default not consulted |
| F08b | Beatmap missing, user opaque | Same | User asset selected and traced |

### 5.3 Audio fixtures

| Fixture | Contents | Expected result |
|---|---|---|
| F05a | Same logical sample as wav, mp3, ogg with distinct PCM IDs | wav selected; lookup trace records ordered candidates |
| F05b | Only ogg present | ogg selected after wav/mp3 misses |
| F05c | normal/soft/drum variants with distinct PCM IDs | Requested bank selected; no cross-bank fallback unless explicitly allowed |
| F05d | Custom-bank request with only universal sample | Reference profile tries universal last; trace shows suffix filtering |
| F05e | Beatmap samples disabled; user sample present | Beatmap provider skipped; user sample selected |
| F05f | Looped slider sample | Resolver returns loop metadata; scheduler receives explicit start/stop, not an unbounded loop |

The extensionless candidate shown in lazer's reference test is profile-
specific. The public stable documentation establishes wav/mp3/ogg order,
not every lazer candidate detail.

### 5.4 Security and lifecycle fixtures

| Fixture | Input | Required result |
|---|---|---|
| F10a | `../outside.png` or absolute path | Import rejected; no file read/written outside package root |
| F10b | Symlink entry | Import rejected |
| F10c | `A.png` and `a.png` | Ambiguity rejected before lookup |
| F10d | Duplicate ZIP names | Import rejected; no “last entry wins” ambiguity |
| F10e | Declared tiny ZIP with extreme expansion ratio | Rejected at configured byte/ratio limit |
| F10f | Image header claiming excessive dimensions | Rejected before full allocation/decode |
| F10g | Truncated PNG/WAV | Resource-level warning; package policy applied; no partial resource published |
| F11a | Package A selected, then B with identical filenames | New lookups use B's hash/generation; A remains valid for old session |
| F11b | Reload requested during gameplay | Deferred or pause-boundary switch; no mixed-generation frame |
| F11c | Cache filled beyond byte budget | LRU eviction stays within budget; correct content hash prevents stale hits |

## 6. Test harness contract

**[PROPOSED]** The eventual Rust conformance suite should expose a small
pure interface so expected traces can be reviewed without a renderer:

```rust
struct LookupCase {
    profile: Profile,
    providers: Vec<FixtureProvider>,
    request: LookupRequest,
    expected: LookupOutcome,
}

struct LookupOutcome {
    provider: &'static str,
    candidate: &'static str,
    scale_denominator: u32,
    frames: Vec<u32>,
    sample_pcm_id: Option<u32>,
    diagnostics: Vec<Diagnostic>,
}

fn conformance_case(case: LookupCase) {
    let resolver = Resolver::new(case.profile, case.providers);
    let actual = resolver.resolve_trace(case.request);
    assert_eq!(actual, case.expected);
}
```

Requirements:

- fixture generation and expected-output derivation are independent of
  `Resolver`;
- tests cover exact provider, candidate, scale, frame list, sample identity,
  and diagnostics—not merely “non-null”;
- malformed inputs have panic-free and allocation-bounded tests;
- property tests generate random INI/asset trees within strict bounds and
  assert deterministic repeated results;
- golden packages are reviewed text/recipes, never captured from the
  implementation under test (`tests/README.md` policy);
- actual-client comparisons use the same package hash and record any
  client-side normalization separately.

## 7. Acceptance thresholds

These are **proposed acceptance thresholds**, not measured results.

| Area | Threshold | Evidence required |
|---|---|---|
| Deterministic parser/resolver fixtures | 100% of S1 cases match exact expected outcome and diagnostics | CI test report with fixture manifest hash |
| Repeated resolution | Identical trace on 100 repeated runs and across supported host filesystems | Repeated/property test report |
| Panic safety | 0 panics, aborts, or out-of-bounds accesses in malformed fixture/property suites | CI and fuzz report |
| Security fixtures | 100% of traversal, symlink, collision, bomb, and oversize cases rejected before publication | Security test report |
| Fallback completeness | 0 unresolved required assets after the original default provider | Resolver trace audit |
| Animation integrity | 0 sequences mixing providers or skipping an interior missing frame | F04 trace tests |
| Cache correctness | 0 stale hits after package hash/generation change; byte budget never exceeded | F11 and soak tests |
| Actual-client conformance | Each claimed feature has a same-hash comparison and an explicit PASS/FAIL/BLOCKED/NOT TESTED result | S3 report with client build/host/procedure |
| Compatibility claims | 0 features labeled stable-compatible solely from wiki or lazer evidence | Documentation review |

Performance budgets for import/decode/cache are set only after a reference
host and representative package corpus are recorded. Until then, byte and
count limits are mandatory, but no unmeasured millisecond claim is made.

## 8. Actual-client comparison method

1. Generate a marker package with unique pixel/PCM identities and a
   manifest hash; use only original synthesized assets.
2. Record client build, release stream, OS, host filesystem, resolution,
   skin version, and relevant options.
3. Import the same package independently into each client; do not modify
   client binaries, validation, or integrity checks.
4. Drive one variable at a time: version, resolution, provider, animation
   time, bank, keycount, or malformed input.
5. Capture logical outcome using marker regions, controlled screenshots,
   lookup traces where legally available, and audio event identification.
   Do not compare proprietary screen design; compare format behavior only.
6. Record expected and actual candidate/provider/scale/frame/sample where
   observable. If only visual output is observable, mark the unobserved
   fields **NOT TESTED**, not inferred.
7. Classify each feature PASS/FAIL/BLOCKED/NOT TESTED and store sanitized
   evidence in the git-ignored lab work directory. Commit only the report,
   hashes, and original fixture recipes.

## 9. Initial milestone exit criteria

The first skin milestone is complete only when:

- SK-F01–SK-F06 and the core parsing/lookup/animation/audio/fallback
  fixtures pass at S1;
- all four rulesets have catalog audits and representative gameplay
  fixtures;
- all security fixtures pass;
- the original default skin resolves every required element without any
  external asset;
- every compatibility claim has an evidence level and every OPEN item is
  either closed with evidence or explicitly carried as a limitation;
- no menu/UI reproduction work is used as a substitute for gameplay skin
  conformance.
