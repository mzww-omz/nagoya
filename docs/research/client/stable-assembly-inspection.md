# Stable assembly inspection — methods, findings, and blockers

Static inspection of the **actual osu!stable client assemblies** for
skin-format interoperability, configuration parsing, and resource
resolution, conducted 2026-12-20 on the development host within the
research scope of AGENTS.md section 3 and the research-branch mandate.
This document is additive: **all prior research results
(`skinning.md`, `skin-compatibility.md`, `skin-resource-catalog.md`,
`skin-behavioral-tests.md`, `skin-implementation-gap-analysis.md`,
screen/UX documents) are preserved unchanged**; nothing below
downgrades an earlier claim.

## 1. Why this was not done in the first research cycle

1. The Wine **runtime** crash (ADR-0012) was treated as blocking the
   whole stable track instead of separating runtime observation from
   static inspection — an error of method scoping.
2. No installed Stable binaries were known to exist on this host; the
   working installation was assumed to live only on the macOS lab host.
   (In fact a full per-user installation existed under the Wine prefix's
   `users/coder/AppData/Local/osu!/`, missed by an earlier check that
   looked only at `drive_c/osu!`.)
3. Authorization scope was uncertain: AGENTS.md §3 permits ILSpy-style
   inspection only "where permitted by applicable law and applicable
   licenses or terms" and directs that uncertain scope limits research
   to public documentation and permitted external observation. The
   research-branch mandate has now explicitly directed this inspection,
   resolving the project-level authorization question.

## 2. Method, authorization basis, and constraints held

- **Target**: the lawfully obtained official client, installed from the
  official installer (`osu-install.exe`, fetched from ppy.sh per
  `tools/client-lab/scripts/stable-install.sh`) into the isolated,
  git-ignored lab Wine prefix. No binaries were downloaded from
  unofficial sources; nothing was modified.
- **Tooling**: `ilspycmd 11.3.0` (installed into the git-ignored lab
  dir) plus an original minimal ECMA-335 metadata reader,
  `tools/client-lab/scripts/inspect-managed-metadata.py` (committed,
  stdlib-only), used for table/heap/constant reading.
- **Constraints held throughout** (AGENTS.md §3, §12):
  - **no deobfuscation** of any kind (no name recovery, no string
    decryption, no control-flow deobfuscation);
  - **no patching, no execution, no integrity-check bypass**;
  - **no extraction of embedded resources** (the resource DLLs contain
    proprietary default artwork — not touched);
  - **findings-only commits**: no binary, no decompiled code, no
    extracted asset is committed; all raw inspection output stays in
    the git-ignored `tools/client-lab/work/inspect-tools/`;
  - every finding below is **independently phrased functional data**
    (names, numeric enum values, structural facts), not reproduced
    proprietary code, artwork, or screen designs.
- **Evidence label used below**: **INSPECTED-STABLE** — read directly
  from the stable binary's metadata as-is. It is distinct from
  REFERENCE (lazer source) and DOCUMENTED (wiki).

## 3. Target identification

| Item | Value |
|---|---|
| Install root (lab prefix) | `tools/client-lab/work/wineprefix/drive_c/users/coder/AppData/Local/osu!/` (git-ignored) |
| Install date | 2026-12-19; runtime DLLs updated 12:31 same day by the client's own updater; a runtime log shows the client executed 2026-12-19 14:20 (Mesa llvmpipe GL 4.5) |
| `osu!.exe` SHA-256 | `512b7f90b4d8a43e7895a029b36b4d18b34b35c0f66b4c463f8c2a9da37f37e6` (4,541,728 B) |
| `osu!gameplay.dll` SHA-256 | `ba3467a8db908d81a0729f78fdc5c8f1d1595d3da4e5a9a34be9a16e06da9f87` (31,854,304 B) |
| `osu!ui.dll` SHA-256 | `22e041674931161e2c2c15241fb6c5f3125f8d57e4660ef7c0b7fb64449253c7` (26,019,104 B) |
| `osu!seasonal.dll` SHA-256 | `27decc7e0c959078325eb800b04626d6b9498b33cf118850c0e7b78dea470500` (3,714,520 B) |
| `osu!auth.dll` SHA-256 | `dca53d7ee1e1369a5d02063b8cc73811de6dfd2f7aca217bb1bbc1a9595150ba` (13,383,968 B) |
| Version resource | VS_FIXEDFILEINFO states FileVersion/ProductVersion **1.3.3.7** (string table shows 1.3.3.8) — internally inconsistent and evidently **not maintained**; do not use for build identification. The macOS lab client identifies as `b20261118.1` through other channels; this install's exact build tag is **UNKNOWN** from static metadata alone |
| Runtime | .NET Framework v4.0.30319 (all managed assemblies) |

The separate macOS [client skin conformance report](../../verification/client-skin-conformance.md)
identifies Stable build `b20261118.1` with the same `osu!.exe` SHA-256
listed above. That independently recorded build identification and its
partial runtime observations supplement the VPS metadata evidence;
the hash match does not establish untested parser behavior.

## 4. Architecture findings [INSPECTED-STABLE]

1. **`osu!.exe` is the single logic assembly**: 2,907 TypeDefs,
   21,398 MethodDefs, 15,621 Fields; references `osu!gameplay`,
   `osu!ui`, `osu!seasonal` plus framework assemblies (WinForms,
   OpenTK, System.Drawing/Management/Web/Xml, Microsoft.Ink) and
   IL-merged third-party libraries (DiscordRPC, Newtonsoft.Json,
   WiimoteLib, Un4seen.Bass, FFmpeg interop, XNA-style math types).
2. **`osu!gameplay.dll`, `osu!ui.dll`, `osu!seasonal.dll` are
   auto-generated resource containers**: each has exactly 2 TypeDefs
   (`<Module>` + a `ResourcesStore` class), 4 methods, and one
   embedded `.resources` manifest resource (`osu_gameplay.ResourcesStore.resources`
   etc.). Their multi-megabyte size is embedded resource data
   (proprietary default assets — **not extracted, not inspected**).
   Functional consequence: default-element data ships as embedded
   resources served through a generated resource-store class, not as
   loose files in the install root.
3. **`osu!auth.dll` is native/mixed-mode** (no CLI metadata header) —
   not manageable-assembly-inspectable, and outside skin scope; not
   inspected further. (It is also the module implicated in the
   Linux/Wine startup crashes per ADR-0012.)
4. The install root contains `Skins/` (empty), `Songs/`, `Data/`
   (subdirs `a`, `bg`, `r`), `Logs/`, and per-user `osu!.<user>.cfg`
   files — consistent with the publicly documented per-user skin
   folder model [DOCUMENTED wiki `Skinning/FAQ`].

## 5. Protection mechanisms observed [INSPECTED-STABLE] — and the resulting blocker

1. **Identifier obfuscation**: 22,573 of 30,775 #Strings identifiers
   in `osu!.exe` are renamed to `# =q…` / `# =z…` patterns; manifest
   resource names use zero-width Unicode sequences or MD5-hex strings.
2. **String encryption**: the #US (user-string) heap of `osu!.exe`
   contains only **20 entries** — 19 short stub strings plus one
   32-hex-char identifier — for an assembly with 21,398 methods.
   Probing the readable identifier heap found **zero** occurrences of
   `@2x`, `.png`, `.wav`, `.ini`, `.osk`, or any documented resource
   filename. All literal strings (resource filenames, extensions,
   config-key literals, `skin.ini`) are decrypted at runtime.
3. **Mixed-mode native module** (`osu!auth.dll`) with no CLI metadata.

**Genuine blocker (policy, not technical):** reading the
parsing/resolution *behavior* (fallback order, duplicate-key handling,
case sensitivity, inline-comment handling, error recovery, HD
selection logic) requires defeating the string encryption and
identifier obfuscation — i.e., circumventing protection mechanisms,
which AGENTS.md §3 prohibits ("Research must not circumvent access
controls, anti-cheat, DRM, authentication, integrity checks, or other
security protections"). **Deobfuscation was therefore not attempted.**
The behavioral questions (OPEN-02, OPEN-03, OPEN-05, OPEN-06, OPEN-07
and the parsing half of OPEN-08) remain obtainable only through
**black-box differential observation** (procedures BT-D01…BT-D15 in
`skin-behavioral-tests.md` §4, executable on the macOS stable lab),
which is explicitly permitted and circumvents nothing.

## 6. Functional findings obtained without circumvention [INSPECTED-STABLE]

All findings below come from plain metadata reading (type/field/enum
names and constant values that the obfuscator preserved — typically
identifiers that must survive for serialization, reflection, or
merged-library interop). No code was decompiled or reproduced.

### 6.1 Skin class hierarchy

The binary contains a base skin class and **ruleset-specific skin
subclasses** (readable type names, namespace `osu.Graphics.Skinning`):

- `Skin` (base; 19 methods),
- `SkinOsu` (osu!; 7 methods),
- `SkinFruits` (osu!catch; 8 methods),
- `SkinMania` (osu!mania; 22 methods).

No separately-named taiko skin subclass appears among the readable
types — taiko skinning is either handled inside `SkinOsu` or by types
whose names are obfuscated. **Caveat**: absence from the *readable*
set is not evidence of absence (see §5).

### 6.2 `SkinOsu` configuration fields (exact readable names)

`Colours`, `TriangleColours`, `CursorCentre`, `CursorExpand`,
`CursorRotate`, `CursorTrailRotate`, `SkinAuthor`, `SkinName`,
`RawName`, `SliderBallFlip`, `SliderBallFrames`, `SliderStyle`,
`FontHitCircle`, `FontScore`, `FontScoreOverlap`, `FontCombo`,
`FontComboOverlap`, `FontHitCircleOverlap`, `OverlayAboveNumber`,
`SpinnerFrequencyModulate`, `LayeredHitSounds`, `SpinnerFadePlayfield`,
`SpinnerNoBlink`, `AnimationFramerate`, `ComboSoundBursts`,
`AllowSliderBallTint`, `ComboBurstRandom`, `Version`.

Mapping to the public `skin.ini` vocabulary [DOCUMENTED wiki
`Skinning/skin.ini`]: **exact-name matches** — `CursorCentre`,
`CursorExpand`, `CursorRotate`, `CursorTrailRotate`, `SliderBallFlip`,
`SpinnerFrequencyModulate`, `SpinnerFadePlayfield`, `SpinnerNoBlink`,
`LayeredHitSounds`, `AnimationFramerate`, `AllowSliderBallTint`,
`ComboBurstRandom`, `Version` — corroborate the documented names at the field-metadata level.
The metadata does not establish literal INI key spelling, case sensitivity,
or parser acceptance.
**Inferred mappings** (field name ≠ ini key spelling; marked
INFERRED) — `OverlayAboveNumber` ↔ `HitCircleOverlayAboveNumber`,
`ComboSoundBursts` ↔ `CustomComboBurstSounds`, `FontHitCircle` /
`FontScore` / `FontCombo` (+`…Overlap`) ↔ `HitCirclePrefix` /
`ScorePrefix` / `ComboPrefix` (+ overlaps), `SkinName`/`SkinAuthor` ↔
`Name`/`Author`. The inferred mappings are consistent with the wiki
semantics but the ini-key spellings themselves are encrypted strings
and were not read.

### 6.3 `SkinMania` configuration fields (exact readable names)

`ColumnLineWidth`, `ColumnSpacing`, `ColumnWidth`, `LightingNWidth`,
`LightingLWidth`, `SpecialStyle`, `ComboBurstStyle`, `BarlineHeight`,
`JudgementLine`, `UpsideDown`, `SeparateScore`, `KeysUnderNotes`,
`splitStages`, `SplitStagesFromSkin`, `ColumnStart`, `ColumnRight`,
`HitPosition`, `LightPosition`, `ComboPosition`, `ScorePosition`,
`StageSeparation`, `WidthForNoteHeightScale`, `Columns`,
`LightFramePerSecond`, `imageMap`.

Exact-name matches with the documented `[Mania]` keys: `ColumnWidth`,
`ColumnSpacing`, `ColumnLineWidth`, `LightingNWidth`, `LightingLWidth`,
`HitPosition`, `LightPosition`, `ComboPosition`, `ScorePosition`,
`BarlineHeight`, `JudgementLine`, `KeysUnderNotes`, `UpsideDown`,
`SeparateScore`, `LightFramePerSecond`, `SpecialStyle`,
`ComboBurstStyle` — plus `ColumnStart`, `ColumnRight`,
`StageSeparation`, `WidthForNoteHeightScale` (all four documented on
the wiki `[Mania]` page) and `SplitStages` (field appears as
`splitStages`/`SplitStagesFromSkin`; exact ini spelling INFERRED).
This corroborates the broad documented `[Mania]` vocabulary at the
field-metadata level, including keys the current nagoya parser does not
yet implement (GAP-P11). Literal spellings, parser acceptance, and case
sensitivity remain unverified by static metadata.

### 6.4 Enum types and numeric values (readable constants)

| Enum (namespace) | Members (name = value) | Notes |
|---|---|---|
| `osu.Audio.SampleSet` | `All=-1, None=0, Normal=1, Soft=2, Drum=3` | Confirms the three documented sample banks as an enumerated set with All/None sentinels |
| `osu.Graphics.Skinning.ComboBurstStyle` | `Left=0, Right=1, Both=2` | `[Mania] ComboBurstStyle` key values |
| `osu.Graphics.Skinning.ManiaNoteBodyStyle` | `Stretch=0, RepeatTop=2, RepeatBottom=3, RepeatTopAndBottom=4` | **Value 1 is absent** — direct stable confirmation of the lazer reference comment that `Repeat=1` does not match stable |
| `osu.Graphics.Skinning.ManiaSpecialStyle` | `None=0, Left=1, Right=2` | `[Mania] SpecialStyle` key values |
| `osu.Graphics.Skinning.SliderStyle` | `MmSliders=2` (only readable member) | Other members not readable; partial evidence only |
| `osu.Graphics.Sprites.LoopTypes` | `LoopForever=0, LoopOnce=1` | Sprite animation looping modelled as a two-value enum |
| `osu.Graphics.Sprites.Origins` | `TopLeft=0, Centre=1, CentreLeft=2, TopRight=3, BottomCentre=4, TopCentre=5, Custom=6, CentreRight=7, BottomLeft=8, BottomRight=9` | Element origin/anchor model with 10 values incl. `Custom` — matches the origin vocabulary used in the public element catalogs |
| (obfuscated type, no namespace) | `Texture2D=0, Texture3D=1, Colour=2, CursorTrail=3, Particle=4, Position=5` | Draw-target classification enum; purpose INFERRED from member names only |

Additional readable identifiers of functional interest: `CursorTrail`,
`SliderBallFrames`, `Taiko`, `TaikoDrum`, `TaikoInnerLeft`,
`TaikoInnerRight`, `TaikoOuterLeft`, `TaikoOuterRight` (taiko drum
input regions), `osu.Graphics.Skinning.Components.Section` (a
skin-component collection type exposing `GetEnumerator` — components
are organized in enumerable sections; exact semantics UNKNOWN), and
`osu.GameplayElements.ConversionMappingHitObjectManager{Osu,Taiko,
Fruits,Mania}` (per-ruleset beatmap conversion mapping classes —
beatmap-format scope, noted for completeness).

### 6.5 Convergence with the lazer reference

The stable metadata **confirms** the pinned lazer reference
(ppy/osu @ `88a1332`) on specific numeric contracts:

| Contract | lazer REFERENCE | stable INSPECTED | Status |
|---|---|---|---|
| `NoteBodyStyle` values | `Stretch=0, RepeatTop=2, RepeatBottom=3, RepeatTopAndBottom=4`; value 1 absent (comment: "seemingly not matching the stable source") | identical, value 1 absent | **CONVERGENT — upgraded to REFERENCE+INSPECTED-STABLE** |
| `ComboBurstStyle` values | `Left=0, Right=1, Both=2` | identical | **CONVERGENT** |
| `SpecialStyle` values | `None=0, Left=1, Right=2` | identical | **CONVERGENT** |
| Sample banks | normal/soft/drum | `Normal=1, Soft=2, Drum=3` (+All/None) | **CONVERGENT** (numeric ids are lazer-internal; stable's ids read here) |
| Ruleset-specific skin classes | `OsuLegacySkinTransformer`, `CatchLegacySkinTransformer`, `ManiaLegacySkinTransformer`, `TaikoLegacySkinTransformer` | `SkinOsu`, `SkinFruits`, `SkinMania` (+ base `Skin`) | **STRUCTURALLY CONVERGENT** (per-ruleset skin specialization exists in both; taiko naming differs/unknown) |

These convergences close the enum-value half of **OPEN-08** and
validate the corresponding rows of `skin-resource-catalog.md` §7
against stable metadata, not just lazer source. They do **not** close
the behavioral half of OPEN-08 (duplicate keycounts, invalid-array
handling, missing-keycount fallback) — those are runtime behaviors
behind encrypted strings (§5).

## 7. What remains UNKNOWN and the lawful path forward

Not obtainable via static inspection without prohibited
circumvention (§5), therefore still **UNKNOWN for stable**:

- all literal strings: resource filenames, file extensions, `@2x`
  marker handling, `skin.ini`/`​.osk` names, `[Colours]` key literals
  (`Combo1`…), `HyperDash*` keys, `NoteImage*`/`KeyImage*`/`Stage*`/
  `Lighting*`/`Colour*` path keys, `HitCirclePrefix` spellings;
- all parsing/resolution behavior: inline comments, duplicate keys,
  unknown sections, case sensitivity, encoding, error recovery,
  fallback/provider order, animation gap handling, HD threshold,
  custom sample-bank suffix rules, combo-colour list model;
- default values (only enum *values* were readable, not ini
  defaults);
- exact client build tag of this install (version resource is
  stale, §3).

**Lawful path**: the black-box differential procedures BT-D01…BT-D15
(`skin-behavioral-tests.md` §4) on the macOS stable lab — synthetic
marker skins, one variable at a time, no binary modification — remain
the designated method for every item above. The fixture toolkit
(`tools/client-lab/scripts/skin-lab.py`) is ready; the mania enum
findings in §6.4 should be encoded as expected values in the BT-D12
mania fixture.

## 8. Reproducible procedure

1. Obtain the official client via the lab's authorized channel
   (`tools/client-lab/scripts/stable-install.sh`; installer from
   ppy.sh) into the isolated git-ignored prefix. Record SHA-256 of
   every assembly (values in §3 for this cycle's install).
2. Run the committed metadata reader (stdlib Python 3, no
   dependencies):
   `python3 tools/client-lab/scripts/inspect-managed-metadata.py <assembly> [--strings|--types|--enums]`
   — reads tables, the #US heap, type/field names, and enum constants
   as-is. Optionally cross-check with `ilspycmd -l c <assembly>`
   (tool install command recorded in the git-ignored lab notes).
3. Record findings as independently phrased functional data with the
   INSPECTED-STABLE label; never commit binaries, decompiler output,
   or extracted resources; keep raw output in the git-ignored lab
   work directory.
4. Do not attempt deobfuscation, decryption, patching, or execution
   (AGENTS.md §3); route behavioral questions to the BT-D procedures.

## 9. Impact on existing research documents

- `skin-compatibility.md`: OPEN-08 annotated — enum-value half now
  convergent-confirmed (this document §6.5); behavioral half unchanged.
  New evidence rows SK-F95…SK-F97 record the INSPECTED-STABLE
  findings.
- `skin-implementation-gap-analysis.md`: GAP-P11 expected behavior
  strengthened — the full `[Mania]` key set and the enum values are
  now stable-confirmed, not only wiki/lazer-documented.
- `skin-resource-catalog.md` §7: mania key rows gain an
  INSPECTED-STABLE confirmation column note (via this document).
- All other documents and findings: **unchanged and preserved**.

---

## 10. Phase II REA corroboration (2026-12-21)

REA (`rea-dotnet-static` v1 / `rea-analysis-view` v1) was used as the
primary binary evidence tool on the same `osu!.exe` SHA-256
(`512b7f90…`), confirming the metadata counts and adding field/type
detail. Full evidence IDs, coverage and limitations are in
`binary-evidence-index.md`.

- Confirmed `osu!gameplay.dll` and `osu!seasonal.dll` metadata shapes
  and that `osu!auth.dll` is not managed (`cli-directory-absent`).
- Confirmed the four readable skin types and added: `Skin.AllowTransparentColours`,
  `SkinOsu.TriangleColours`, `SkinOsu.ComboSoundBursts` (generic integer
  collection), `SkinOsu.Version` (`r8`) + `isLatestVersion`,
  `SkinFruits` three colour fields, and `SkinMania` map/optional fields
  (`SplitStagesFromSkin`, `Columns`, `imageMap`, `colours`, `flip`,
  `noteBodyStyle`, plus generic float collections for widths/spacings).
- Selected skin-type methods load **zero** `#US` string literals in REA's
  decoded view; all literal filenames/extensions/config keys remain
  unavailable without prohibited circumvention.
- `inspect_managed_native_boundaries` listed 29 ModuleRefs including
  BASS, FFmpeg 51-series, SDL2 and platform graphics declarations;
  declarations only, not runtime proof.
- ILSpy was not available in this session; the committed stdlib metadata
  reader remained the supplementary tool for enum constant values.
- **Source-of-truth policy:** readable binary metadata is the contract
  source; macOS/Wine runtime observations are host-specific corroboration
  and are not generalized to the Windows target.
