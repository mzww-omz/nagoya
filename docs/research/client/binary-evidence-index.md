# Binary evidence index — osu!stable assemblies (Phase II)

Status: research evidence index, 2026-12-21. This document records the
authorized static inspection performed with **REA** as the primary binary
evidence acquisition tool for the Phase II skinning/interaction research
cycle. It contains only independently phrased metadata facts (names,
types, counts, enum members, native-boundary declarations). No decompiled
code, decrypted strings, extracted assets, or binaries are committed;
raw REA evidence was exported to the git-ignored
`tools/client-lab/work/rea-phase2-evidence.json` (10 records, 9.68 MB).

## 1. Evidence classification and source-of-truth policy

The mission labels used in this cycle are:

| Label | Meaning in this document |
|---|---|
| **BINARY-INSPECTED** | Read directly from PE/CLI metadata or CIL structure by REA without loading/executing the target. Equivalent to the earlier `INSPECTED-STABLE` label. |
| **REFERENCE** | Pinned ppy/osu @ `88a1332` source behavior (lazer only, never proof of stable). |
| **DOCUMENTED** | Pinned public osu! wiki snapshot. |
| **RUNTIME-OBSERVED** | Actual-client observation on a stated host; host-specific and not generalized to Windows. |
| **NAGOYA-INSPECTED** | Audited Nagoya source code. |
| **PROPOSED** | Original Nagoya requirement. |

**Source-of-truth policy (Phase II).** Fine-grained osu!stable behavior
can differ between the Windows target and a Wine/macOS laboratory host
(the mission owner explicitly confirmed this observation during Phase II).
Therefore:

1. **Readable reverse-engineered binary evidence is the source of truth
   for stable format/contract facts** where it is available
   (BINARY-INSPECTED). Where the binary's strings/identifiers are
   obfuscated, the fact remains **UNKNOWN** and must not be silently
   replaced by a Wine observation.
2. **macOS/Wine runtime observations are host-specific corroboration**
   (RUNTIME-OBSERVED — macOS Wine 11.19). They are recorded with host,
   build, fixture hash and procedure, and are never promoted to a
   universal stable contract by themselves.
3. **lazer source behavior is REFERENCE only**; it is not proof of stable
   behavior.
4. Public wiki documentation is **DOCUMENTED**, useful for format
   vocabulary but not primary evidence about the closed binary.
5. If binary evidence and a host runtime observation conflict, record the
   conflict explicitly and keep the binary fact as the contract source;
   if the binary fact is not readable, keep the behavior UNKNOWN.

## 2. Environment, tools and providers

| Item | Value |
|---|---|
| Host | MacBook Air Apple M5 (arm64, 10 CPUs), macOS 27.2.1 (build 26B131), 16 GiB |
| Date | 2026-12-21 |
| Primary tool | REA MCP server (`https://github.com/morluto/rea`), managed-artifact tools |
| Provider (`inspect_managed_artifact` / `inspect_managed_members` / `inspect_managed_native_boundaries`) | `rea-dotnet-static` version `1` |
| Analysis-view provider (summary projections) | `rea-analysis-view` version `1` |
| Target runtime family | .NET Framework v4.0.30319, CIL, managed metadata status `complete` |
| Supplementary managed metadata reader | `tools/client-lab/scripts/inspect-managed-metadata.py` (stdlib-only committed reader; used for enum constant values) |
| ILSpy | **Not available this session** (`ilspycmd` not installed; prior cycle used `ilspycmd 11.3.0` and recorded findings in `stable-assembly-inspection.md`). No decompiler output is committed. |
| Target executable | `tools/client-lab/work/macos/prefix/drive_c/osu!/osu!.exe` (git-ignored lab prefix; same SHA-256 as the macOS conformance report) |
| Export | `tools/client-lab/work/rea-phase2-evidence.json` (git-ignored; 10 records, 0 unknowns) |

REA's managed static provider reports that it **does not load the
assembly, resolve dependencies through a CLR, decompile C#, or execute
target code**. Tokens are build-local and bound to the artifact SHA-256
and module MVID.

## 3. Artifact identity

All files were hashed directly and cross-checked against REA's recorded
artifact digest.

| Artifact | Bytes | SHA-256 | Assembly identity | MVID |
|---|---:|---|---|---|
| `osu!.exe` | 4,541,728 | `512b7f90b4d8a43e7895a029b36b4d18b34b35c0f66b4c463f8c2a9da37f37e6` | `osu!` version `0.0.0.0`, .NETFramework v4.0, CLI flags `il-only, 32-bit-required` | `67034c65-42de-4be7-77c4-7d12e5bd8f6e` |
| `osu!gameplay.dll` | 31,854,304 | `ba3467a8db908d81a0729f78fdc5c8f1d1595d3da4e5a9a34be9a16e06da9f87` | `osu!gameplay` version `1.0.0.0`, .NETFramework v4.0, `il-only` | `f8427e46-0aaf-46c4-ac49-8354e9221824` |
| `osu!ui.dll` | 26,019,104 | `22e041674931161e2c2c15241fb6c5f3125f8d57e4660ef7c0b7fb64449253c7` | not re-inspected with REA this cycle (same digest as prior cycle) | — |
| `osu!seasonal.dll` | 3,714,520 | `27decc7e0c959078325eb800b04626d6b9498b33cf118850c0e7b78dea470500` | not re-inspected with REA this cycle | — |
| `osu!auth.dll` | 13,383,968 | `dca53d7ee1e1369a5d02063b8cc73811de6dfd2f7aca217bb1bbc1a9595150ba` | **not managed**: PE32 x86 with no CLI data directory | — |

The client build tag observed at runtime is `b20261118.1` (macOS lab
report); the PE version resource remains internally inconsistent/stale
as recorded in `stable-assembly-inspection.md` §3.

## 4. REA evidence records

| Evidence ID | Operation / detail | Artifact | Coverage / counts | Key observations | Limitations |
|---|---|---|---|---|---|
| `ev_aa9583c9af1264c2eeadacf268852cac406b9c2bf726b3e4dd4199d6050afb57` | `inspect_managed_artifact` complete (parent) | `osu!.exe` | metadata `complete`; 2,907 TypeDefs, 21,398 MethodDefs, 15,621 Fields, 954 TypeRefs, 5 ManifestResources | Managed .NET Framework 4.0 x86 CIL; 5 embedded resources; 18 assembly refs | Static metadata only; no decompilation/execution; obfuscated identifiers/encrypted strings not recovered |
| `ev_ab842f292f00bd0fb24ae042585376121c96e2587a495af7bf3d8911720f397d` | `inspect_analysis_view` summary of the above | `osu!.exe` | complete-within-view 4,133 rows | PE/CLI identity, metadata table counts, module/assembly identity | Summary view only; same static limitation |
| `ev_689c3d9eb50cda95227ef06c30f046a76372d40bba87c363485c0d1852ead22e` | `inspect_managed_members` complete, selected types `Skin`, `SkinOsu`, `SkinFruits`, `SkinMania` | `osu!.exe` | 4 types, 71 fields, 56 methods, 772 call edges, 270 field accesses, 0 user strings loaded by selected bodies | Readable field/method names and signatures; no `ldstr` literals in selected bodies (strings encrypted/absent) | Selection-scoped; member bodies not semantically decompiled; tokens build-local |
| `ev_8b59b55e3de2c82e7b3a33f930a10368045cf2fa687011211ebf95dfe4c8ab0a` | `inspect_analysis_view` summary of members | `osu!.exe` | complete-within-view 7,876 rows | Same counts as parent | Summary view only |
| `ev_5ebc2aa328e0b0de19ed5768824414346e53cadec4f3551b8fbb40c8d10b15f5` | `inspect_managed_members` complete, selected enums + `Components.Section` | `osu!.exe` | 8 types; all requested type names matched | Enum member names for sample banks, combo burst, mania body/special style, slider style, loop types, origins; Section fields | Enum constants are in the Constant table (values confirmed via supplementary metadata reader, not this member view) |
| `ev_2e274ebbd2e1ab5424f86c77fe5ee41dcc6b7c3abbc61e2578a99957c1b737ad` | `inspect_managed_native_boundaries` | `osu!.exe` | 29 ModuleRefs; managed P/Invoke declarations | Native modules include `bass.dll`, `bass_fx.dll`, `avcodec-51.dll`, `avformat-52.dll`, `avutil-49.dll`, `SDL2.dll`, `winmm.dll`, `user32.dll`, `kernel32`, graphics/OpenGL/EGL/X11/Carbon/AGL names, `hid.dll`, `setupapi.dll`, `crypt32.dll`, `ncrypt.dll`, `wintrust.dll` | Declarations only; does not prove a library/export exists or is used; not runtime behavior |
| `ev_420638fbcb2eee835fd23ff8b74d56f32e0f374422487f96e8d7f929018b1e76` | `inspect_managed_artifact` complete (parent) | `osu!gameplay.dll` | metadata complete; 2 TypeDefs, 2 Fields, 4 Methods, 1 ManifestResource | Auto-generated resource container: `<Module>` + resource-store type; 1 embedded `.resources` manifest resource (31,831,840 resource bytes) | Resource contents deliberately not extracted/inspected (proprietary default assets) |
| `ev_2504655dc9cb1d98f7977e7c16d06c37d6a0f42ef62504eaca30c8100ac49eec` | `inspect_analysis_view` summary of the above | `osu!gameplay.dll` | complete-within-view | Same as parent | Summary view only |
| `ev_eb22aca7901dc0dec0ebba2e80c423319f624a92e15901d5738df91783b61d4e` | `inspect_managed_artifact` complete (parent) | `osu!auth.dll` | metadata unavailable; classification `not-managed` | PE32 x86, 5 sections, no CLI directory | Native/mixed-mode; outside skin scope; not analyzed further |
| `ev_b19c1aa358adeb89b45c12fe173612cc5d87fb82d40da538f1245be6843a15ac` | `inspect_analysis_view` summary of the above | `osu!auth.dll` | complete-within-view 0 rows | `cli-directory-absent` | Same as parent |

Evidence records are retained in the REA session and exported to the
git-ignored path in §2. The parent complete records are the authoritative
ones; summary-view IDs are derived projections.

## 5. BINARY-INSPECTED findings (independently phrased)

### 5.1 Skin class hierarchy and fields

REA `ev_689c3d9e…` confirms the four readable skin types and adds field
detail beyond the Phase I metadata summary (`stable-assembly-inspection.md`
§6):

- `osu.Graphics.Skinning.Skin` — readable fields include `ManiaSkins`,
  `fruitsSkin`, `Filename`, `sections`, `currentSection`, `defaultSkin`,
  `defaultProperties`, `defaultFields`, and `AllowTransparentColours`
  (`bool`). The type exposes section/default lookups and parsing helpers
  (mostly obfuscated method names).
- `osu.Graphics.Skinning.SkinOsu` — readable fields include `Colours`,
  `TriangleColours`, an additional private colour dictionary,
  `CursorCentre`, `CursorExpand`, `CursorRotate`,
  `CursorTrailRotate`, `SkinAuthor`, `SkinName`, `RawName`,
  `SliderBallFlip`, `SliderBallFrames`, `FontHitCircle`, `FontScore`,
  `FontScoreOverlap`, `FontCombo`, `FontComboOverlap`,
  `FontHitCircleOverlap`, `OverlayAboveNumber`,
  `SpinnerFrequencyModulate`, `LayeredHitSounds`,
  `SpinnerFadePlayfield`, `SpinnerNoBlink`, `AnimationFramerate`,
  `ComboSoundBursts` (a generic collection of `i4`, not a boolean),
  `SliderStyle` (enum), `AllowSliderBallTint`, `ComboBurstRandom`,
  `isLatestVersion` (`bool`), `Version` (`r8`/double).
- `osu.Graphics.Skinning.SkinFruits` — readable fields
  `ColourHyperDash`, `colourHyperDashAfterImage` (generic nullable/optional
  wrapper), `colourHyperDashFruit` (same wrapper).
- `osu.Graphics.Skinning.SkinMania` — readable fields include
  `ColumnLineWidth`, `ColumnSpacing`, `ColumnWidth`, `LightingNWidth`,
  `LightingLWidth` (generic collections of `r4`/float), `SpecialStyle`,
  `ComboBurstStyle`, `BarlineHeight`, `JudgementLine`, `UpsideDown`,
  `SeparateScore`, `KeysUnderNotes`, `splitStages`, `SplitStagesFromSkin`
  (generic optional `bool`), `ColumnStart`, `ColumnRight`, `HitPosition`,
  `LightPosition`, `ComboPosition`, `ScorePosition`, `StageSeparation`,
  `WidthForNoteHeightScale`, `Columns`, `LightFramePerSecond`,
  `imageMap` (string map), `colours` (colour map), `flip` (optional-bool
  map), `noteBodyStyle` (optional enum map).

These are field names and declared types only. They corroborate the
documented configuration vocabulary, show that several settings are
keyed/optional collections rather than flat scalars, and confirm that
`AllowTransparentColours` and `TriangleColours` exist in the stable
assembly (their exact INI spelling and behavior remain UNKNOWN because
strings are encrypted). They also confirm `Version` is numeric
(`r8`/double) with a separate `isLatestVersion` flag.

### 5.2 Enums and component types

REA `ev_5ebc2aa3…` matched all eight requested type names and returned
their member names:

- `osu.Audio.SampleSet`: `All`, `None`, `Normal`, `Soft`, `Drum`.
- `osu.Graphics.Skinning.ComboBurstStyle`: `Left`, `Right`, `Both`.
- `osu.Graphics.Skinning.ManiaNoteBodyStyle`: `Stretch`, `RepeatTop`,
  `RepeatBottom`, `RepeatTopAndBottom` (no `Repeat`/value-1 member name).
- `osu.Graphics.Skinning.ManiaSpecialStyle`: `None`, `Left`, `Right`.
- `osu.Graphics.Skinning.SliderStyle`: readable member `MmSliders` only.
- `osu.Graphics.Sprites.LoopTypes`: `LoopForever`, `LoopOnce`.
- `osu.Graphics.Sprites.Origins`: ten members `TopLeft`, `Centre`,
  `CentreLeft`, `TopRight`, `BottomCentre`, `TopCentre`, `Custom`,
  `CentreRight`, `BottomLeft`, `BottomRight`.
- `osu.Graphics.Skinning.Components.Section`: four fields (including a
  string and string map) representing a skin component section.

Numeric values were confirmed with the supplementary metadata reader and
match `stable-assembly-inspection.md` §6.4 (`ManiaNoteBodyStyle` 0/2/3/4,
`ComboBurstStyle` 0/1/2, `ManiaSpecialStyle` 0/1/2, `SampleSet`
All=-1/None=0/Normal=1/Soft=2/Drum=3, `LoopTypes` 0/1, `Origins` 0..9).
REA's member view returns names/flags/signatures, not the Constant-table
values; the two tools are complementary.

### 5.3 Native boundaries

REA `ev_2e274ebb…` lists the managed P/Invoke/ModuleRef declarations.
The presence of `bass.dll`/`bass_fx.dll`, FFmpeg 51-series libraries,
`SDL2.dll`, and platform graphics/windowing declarations is consistent
with the known architecture (BASS audio, FFmpeg media, OpenGL/OpenTK-era
window stack). It does **not** establish runtime loading, versions, or
behavior; those remain RUNTIME-OBSERVED at best.

### 5.4 Protection and unresolved symbols

- `osu!.exe` still has 22,573 obfuscated `#Strings` identifiers and an
  encrypted/absent user-string set: the selected skin-type methods load
  **zero** `#US` literals in REA's decoded view. Literal filenames,
  extensions, `@2x`, `skin.ini` keys, and fallback rules are not readable
  without circumventing protections, which is prohibited.
- `osu!gameplay.dll` is a resource container with proprietary default
  assets; its embedded resource was not extracted or inspected.
- `osu!auth.dll` is not managed and is outside skin scope.
- Unresolved symbols: obfuscated method names in `Skin`, `SkinOsu`,
  `SkinFruits`, `SkinMania`; exact INI key spellings for
  `AllowTransparentColours`/`TriangleColours`; `ComboSoundBursts` generic
  collection concrete type name; semantics of optional maps in
  `SkinMania`; all parser/resolution behavior behind encrypted strings.

## 6. Reproduction procedure

```sh
# REA MCP (same session; evidence IDs are session-local)
#   inspect_managed_artifact(path=".../osu!.exe", detail="summary")
#   inspect_managed_members(path=".../osu!.exe", detail="complete",
#     type_names=["osu.Graphics.Skinning.Skin",
#                  "osu.Graphics.Skinning.SkinOsu",
#                  "osu.Graphics.Skinning.SkinFruits",
#                  "osu.Graphics.Skinning.SkinMania"])
#   inspect_managed_native_boundaries(path=".../osu!.exe")
#   export_evidence_bundle(path="tools/client-lab/work/rea-phase2-evidence.json")

# Supplementary metadata reader (stdlib Python 3; committed)
python3 tools/client-lab/scripts/inspect-managed-metadata.py \
  tools/client-lab/work/macos/prefix/drive_c/osu!/osu!.exe --types
python3 tools/client-lab/scripts/inspect-managed-metadata.py \
  tools/client-lab/work/macos/prefix/drive_c/osu!/osu!.exe --enums

# Re-hash the target artifacts
shasum -a 256 tools/client-lab/work/macos/prefix/drive_c/osu!/osu!*.{exe,dll}
```

Rules: do not deobfuscate, decrypt strings, patch, execute under inspection,
extract proprietary resources, or commit binaries/decompiler output. Keep
raw output under the git-ignored lab work directory; commit only
independently phrased facts, hashes, evidence IDs and limitations.
