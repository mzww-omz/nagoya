# Skin format compatibility specification

Specification for importing and resolving publicly documented legacy
skin packages in nagoya!. The application UI outside gameplay remains
original; this document covers **gameplay presentation resources**, not
reproduction of an existing client's screens or visual identity.

Status: research specification, not an implementation or a claim of
actual-client compatibility. No proprietary skin assets were copied or
used. The default nagoya! skin must be independently created.

Research cycle 2026-12-20 (branch `research/stable-skinning`): this
document was extended with reference-confirmed semantics (§15), and the
companion documents `skin-resource-catalog.md` (full element catalog),
`skin-behavioral-tests.md` (reproducible procedures),
`skin-implementation-gap-analysis.md` (implementation audit),
`skin-screen-coverage.md`, `skin-screen-compatibility-matrix.md`,
`ux-behavior.md` and `motion-system.md` were added. Stable actual-client
observation remains BLOCKED on the development host (ADR-0012); all
stable-specific claims below stay DOCUMENTED/UNKNOWN until the
procedures in `skin-behavioral-tests.md` §4 run on the macOS lab host.

Research cycle 2026-12-21 Phase II (branch
`research/stable-skinning-phase2`, base `origin/main`): binary evidence
was acquired with REA (see `binary-evidence-index.md`), host-specific
macOS/Wine runtime probes were recorded in
`docs/verification/client-skin-conformance.md` §7, and the normative
decision tables in §16 consolidate the compatibility contract. **Source
of truth policy:** readable reverse-engineered binary evidence is the
source of truth for stable facts; macOS/Wine runtime observations are
host-specific corroboration and are not generalized to Windows; lazer
source remains REFERENCE only; unreadable stable behavior stays UNKNOWN.
No proprietary assets or copied code are committed.

## 1. Evidence and scope

Labels used below:

- **[OBSERVED-PUB]** — public, community-edited osu! wiki documentation.
  Source snapshot: ppy/osu-wiki commit
  `f7a76278011d3de649cf1ccf6b2b0b02a0512669` (2026-12-19), paths and
  sections cited inline. This is public format documentation, not
  primary evidence about the closed stable binary.
- **[OBSERVED-REF]** — pinned open-source lazer reference, ppy/osu @
  `88a1332373e7a2896d0495dd98c402cdc48ddbe5` (MIT), with file and symbol.
  This establishes lazer behavior, not automatically stable behavior.
- **[PROPOSED]** — original nagoya! requirement or design.
- **[UNRESOLVED]** — requires a focused actual-client comparison before
  a compatibility claim.

Mission evidence-scheme mapping (used by the 2026-12-20 companion
documents): OBSERVED-PUB ≡ **DOCUMENTED**, OBSERVED-REF ≡ **REFERENCE**,
UNRESOLVED ≡ **UNKNOWN**/open; additional labels **OBSERVED**
(actual-client), **INSPECTED** (authorized implementation inspection),
**INFERRED**, **CONFLICTING**, **PROPOSED**.

Two related but distinct targets are recognized:

1. **Legacy package compatibility** — `.osk` archives/folders, `skin.ini`,
   conventional image/audio names, versioned semantics, and fallback.
2. **Lazer extensions** — serialized layout JSON and newer skin
   components. These are not required for the first legacy-compatible
   milestone and must not be silently treated as legacy `skin.ini`.

The public element catalogs are the authoritative checklists for asset
coverage: `Skinning/osu!`, `Skinning/osu!taiko`, `Skinning/osu!catch`,
`Skinning/osu!mania`, `Skinning/Interface`, and `Skinning/Sounds`
[OBSERVED-PUB]. Their per-element tables record version applicability,
animatability, beatmap-skin eligibility, blend mode, origin, and
suggested SD dimensions. nagoya! should encode those attributes in an
independent data registry rather than scatter them through render code.

## 2. Package and configuration model

### 2.1 Package forms

**[OBSERVED-PUB]** A skin is a folder of resources, commonly distributed
as an `.osk` archive; `skin.ini` is found in almost every skin folder.
Unused source files may exist during development, but release packages
should omit them. Missing elements are normally supplied by defaults.
**[OBSERVED-REF]** lazer's `SkinImporter` declares `.osk` as its handled
extension (`osu.Game/Skinning/SkinImporter.cs`, `HandledExtensions`).

**[PROPOSED]** nagoya! accepts:

- a directory containing `skin.ini` and resources;
- an `.osk` ZIP archive containing the same logical tree;
- an optional beatmap-local resource set, handled as a separate provider
  rather than merged destructively into the user skin.

Import produces an immutable `SkinPackage` identified by a content hash.
The selected skin is a reference to that immutable package plus explicit
resolver options. Switching skins never mutates the previous package.

### 2.2 `skin.ini` lexical semantics

**[OBSERVED-PUB]** `Skinning/skin.ini` states that commands are case
sensitive and documents five sections: `[General]`, `[Colours]`,
`[Fonts]`, `[CatchTheBeat]`, and `[Mania]`. `[Colours]` must not be
spelled `[Colors]`. Boolean settings use `0` and `1`; numbers may be
integral or decimal; colors are comma-separated 8-bit RGB or RGBA.

**[OBSERVED-REF]** lazer's legacy decoder provides a concrete compatibility
reference:

- parsing starts in `General`; blank lines and lines whose first
  non-whitespace characters are `//` are skipped;
- section headers are bracketed; unknown sections are logged;
- `//` comments are stripped outside metadata;
- key/value pairs split at the first `:` and surrounding whitespace is
  trimmed;
- line-processing exceptions are logged with line number and do not
  abort the entire stream;
- paths receive limited cleanup for doubled backslashes, quotes, and
  path separators.

Citations: `osu.Game/Beatmaps/Formats/LegacyDecoder.cs`,
`ParseStreamInto`, `ShouldSkipLine`, `StripComments`, `SplitKeyVal`,
`CleanFilename`, and `Section`; `osu.Game/Skinning/LegacySkinDecoder.cs`,
`ParseLine`.

**[PROPOSED]** nagoya! uses a bounded, UTF-8-with-BOM-tolerant reader and
preserves the following compatibility rules where confirmed by fixtures:

| Construct | Required behavior |
|---|---|
| Key/value | Split at first `:`; trim key and value; empty values remain distinguishable from absent keys |
| Comments | Support full-line `//`; inline-comment behavior is version/profile-specific and fixture-tested |
| Sections | Case-sensitive known names; unknown sections produce a diagnostic and their keys do not leak into another section |
| Duplicate scalar key | Last successfully parsed value wins within the same configuration object, unless a compatibility fixture proves otherwise |
| Duplicate `[Mania]` keycount | First complete keycount configuration wins in lazer; stable result is [UNRESOLVED] |
| Unknown key | Preserve raw key/value for diagnostics and possible forward compatibility; do not execute it |
| Invalid typed value | Keep prior/default value, emit path+line diagnostic, continue parsing independent lines |
| Invalid color | Reject that color only; do not discard unrelated valid colors |
| Encoding | UTF-8 preferred; legacy code-page fallback is [UNRESOLVED] and must be deterministic if supported |

The duplicate-scalar and encoding rows are deliberately not presented as
stable facts. They are implementation requirements to be confirmed by
the compatibility fixtures in `skin-compatibility.md`.

### 2.3 Version-dependent semantics

**[OBSERVED-PUB]** `Skinning/skin.ini` §Versions defines the following
public compatibility levels:

| Version | Documented semantics that affect resolution/presentation |
|---|---|
| absent `skin.ini` | `latest` |
| present, no `Version` | `1.0` |
| `1.0` | Original 2007–2013 behavior: hit-circle numbers in hit bursts, large hit lighting, old spinner/countdown, older selection/ranking layout, `sliderpoint10/30` |
| `2.0` | `@2x` HD assets, new spinner/countdown, numbers separated from hit bursts, selection/ranking anchor and positioning changes |
| `2.1` | osu!taiko bar/drum positioning changes |
| `2.2` | Thumbnail support, scaled star display, panel alignment changes |
| `2.3` | osu!catch catcher/comboburst changes; `fruit-ryuuta.png` retired; catch no longer uses osu! combobursts |
| `2.4` | osu!mania combo/hit-burst scaling and column-line adjustments; hold-note release tails |
| `2.5` | osu!mania upside-down flipping, hold-body styles, lighting widths |
| `2.6` | `arrow-generic`, `arrow-warning`, `arrow-pause`; deprecates `play-warningarrow` |
| `2.7` | `comboburst-mania.png` |
| `latest` | Resolve to the newest supported version; public documentation warns against distributing skins this way |

**[OBSERVED-REF]** lazer currently sets `SkinConfiguration.LATEST_VERSION`
to `2.7` and parses `Version: latest` specially
(`osu.Game/Skinning/SkinConfiguration.cs`, `LATEST_VERSION`;
`LegacySkinDecoder.cs`, `ParseLine` and `CreateTemplateObject`).

**[PROPOSED]** nagoya! stores both the declared version and a resolved
numeric compatibility version. `latest` resolves at package-load time and
is recorded in diagnostics so a future client upgrade cannot silently
change the meaning of an already validated package. Version gates apply
to *semantics*, not to whether a file may be read. Unknown future
versions produce a warning and use the newest known version only in a
clearly reported compatibility mode.

## 3. Asset naming and lookup

### 3.1 Logical names versus filenames

**[PROPOSED]** Resolution begins with a logical `AssetId`, not a path
supplied by a draw call:

```text
AssetId {
    ruleset: Ruleset,
    category: Gameplay | Interface | Sound | Font,
    name: String,             // e.g. "hitcircle", "normal-hitnormal"
    variant: Option<String>, // e.g. animation frame, column, grade
}
```

The legacy filename mapper converts that ID to documented candidates such
as `hitcircle.png`, `hitcircle@2x.png`, `default-0.png`, or
`normal-hitnormal.wav`. Renderers never construct arbitrary filesystem
paths. This prevents user-controlled mania image names from escaping the
package root.

**[OBSERVED-PUB]** Public catalogs use root-relative filenames and, for
some elements, custom prefixes/paths. The FAQ reserves a case-insensitive
`taiko` folder for osu!taiko overrides. `[Fonts]` defines `HitCirclePrefix`
(default `default`), `ScorePrefix` and `ComboPrefix` (default `score`), with
corresponding overlap values. `[Mania]` defines per-column `KeyImage#`,
`NoteImage#`, hold-part, stage, lighting, warning-arrow, and hit-image
paths.

**[OBSERVED-REF]** lazer attempts both a requested path and its final
path component for samples (`LegacySkin.cs`, `getFallbackSampleNames`),
and normalizes user-influenced texture names before lookup
(`GetTexture`). Its tests cover requests with and without extensions and
with directory components (`LegacySkinTextureFallbackTest.cs`,
`TestFallbackOrder`).

**[UNRESOLVED]** Case sensitivity, duplicate names differing only by
case, and exact stable path normalization vary by host filesystem and
must be tested on Windows, Linux, and macOS. nagoya! will use a
deterministic package-internal namespace independent of host case
sensitivity; ambiguous case-colliding entries are rejected at import
rather than resolved differently per OS.

### 3.2 Representative gameplay namespaces

The complete catalogs remain in the public wiki pages cited in section 1.
The initial nagoya! registry must at least cover these families:

| Ruleset/family | Representative documented logical assets |
|---|---|
| osu! circles | `hitcircle`, `hitcircleoverlay`, `approachcircle`, `hitcircleselect`, `followpoint`, `lighting`, `default-0`…`default-9` |
| osu! sliders | `sliderstartcircle`, `sliderendcircle`, their overlays, `reversearrow`, `sliderfollowcircle`, `sliderb`, `sliderb-nd`, `sliderb-spec`, slider points |
| osu! spinner/judgement | old/new spinner families, `spinner-approachcircle`, `spinner-rpm`, `spinner-clear`, `spinner-spin`, `hit0/50/100/300`, particles |
| osu!taiko | `taikohitcircle`, `taikobigcircle` and overlays, `taiko-hit*`, `taiko-bar-*`, drum inner/outer, roll parts, pippidon states |
| osu!catch | catcher idle/fail/kiai, `fruit-*` and overlays, `comboburst-fruits`, hyper-dash colors |
| osu!mania | `mania-key*`, `mania-note*` and hold head/body/tail parts, `mania-hit*`, stage/hint/light, `lightingN/L`, per-keycount config |
| Shared HUD/fonts | score/combo/default number prefixes, judgement textures, combo bursts, score/health/progress elements listed in `Skinning/Interface` |

**[PROPOSED]** Each registry entry records: logical name, filename
candidates, applicable rulesets, minimum/maximum skin version,
animatable flag and separator, beatmap-skin eligibility, blend mode,
origin/anchor policy, reference SD size, fallback group, and whether the
element is optional. Suggested wiki dimensions are guidance, not validation
requirements; rejecting an asset solely for differing from a suggested
size would break valid skins.

## 4. Standard and high-resolution assets

**[OBSERVED-PUB]** `Skinning/FAQ` §HD images documents `@2x` suffixes,
doubled dimensions, automatic scaling, HD support beginning at 800 pixels
of window height, and two modes:

- low resolution: use SD and ignore HD;
- high resolution: prefer HD and fall back to SD.

Every animation frame may have an HD counterpart.

**[OBSERVED-REF]** lazer's `LegacySkin.GetTexture` removes an existing
`@2x` marker from the requested name, tries the `@2x` candidate first
when high-resolution sprites are allowed, then tries the SD candidate,
and sets `ScaleAdjust` to 2 or 1 respectively. `LegacyBeatmapSkin`
disables high-resolution lookup for beatmap-local resources. See
`LegacySkin.cs`, `GetTexture` and `AllowHighResolutionSprites`;
`LegacyBeatmapSkin.cs`, `AllowHighResolutionSprites`; tests in
`LegacySkinTextureFallbackTest.cs`.

These are related but not identical policies. nagoya! therefore makes
resolution policy explicit:

```text
ResolutionPolicy {
    low_resolution,
    high_resolution,       // prefer @2x, then SD
    stable_compat,         // resolution threshold and beatmap exceptions
                           // confirmed by actual-client fixtures
}
```

**[PROPOSED]** HD selection is per logical asset, never per directory.
The selected texture carries a scale denominator so a 256×256 `@2x`
image occupies the same logical area as a 128×128 SD image. Dimension
mismatch is a validation warning, not a reason to distort the image.
Non-integer scaling uses the same logical-size calculation in every
renderer. HD and SD variants of one animation must not be mixed within a
frame sequence.

## 5. Animation sequences

**[OBSERVED-PUB]** `Skinning/FAQ` §Animations documents frame files named
with an index starting at zero, commonly `name-0.png`, `name-1.png`, but
warns that some elements use another separator. `AnimationFramerate`
controls many, not all, animations; exceptions include circle overlays,
slider ball, pippidon, mania notes, and lighting. Other elements may use
client-defined or BPM-based timing.

**[OBSERVED-REF]** lazer's `LegacySkinExtensions.GetTextures`:

- asks providers for frame zero or the static texture and selects the
  first provider satisfying that lookup;
- reads frames consecutively from zero until the first missing frame;
- falls back to the static texture if animation is disallowed or no
  frames are found;
- uses a default 60 FPS frame duration, or optionally `1000/rate` when
  `AnimationFramerate > 0`; non-positive config values produce one
  second divided across the available frames in that code path.

See `osu.Game/Skinning/LegacySkinExtensions.cs`, `GetAnimation`,
`GetTextures`, `getFrameLength`, and `SIXTY_FRAME_TIME`.
`LegacySkinAnimationTest.cs` separately verifies animation-time-reference
behavior.

**[PROPOSED]** nagoya! animation resolution is atomic per provider:

1. Select a provider using the element's documented static/frame-zero
   precedence.
2. Read `frame[0]`, `frame[1]`, … until the first absent or invalid frame.
3. Never combine frame 0 from one skin with frame 1 from a fallback skin.
4. If no animation exists, resolve the static asset through the normal
   provider chain.
5. Store frame duration as rational milliseconds where possible and
   evaluate frame index from the gameplay/animation clock, not the number
   of rendered frames.

A gap such as frames 0, 1, 3 is therefore a two-frame animation plus a
validation warning, not a three-frame animation with an implicit missing
frame. Whether stable skips gaps instead is **[UNRESOLVED]**.

Animation timing classes are explicit: `fixed_60fps`, `skin_ini_rate`,
`one_second_total`, `element_defined`, `beatmap_bpm`, and
`gameplay_event_driven`. The last two require element-specific tests and
must not be approximated with the global INI rate.

## 6. Audio assets and hit sounds

### 6.1 File and bank lookup

**[OBSERVED-PUB]** `Skinning/FAQ` §Sound format hierarchy gives the order
`.wav`, `.mp3`, `.ogg`. `Skinning/Sounds` documents normal, soft, and drum
banks with `hitnormal`, `hitclap`, `hitfinish`, `hitwhistle`,
`slidertick`, `sliderslide`, and `sliderwhistle` variants, plus taiko-specific
sets. Slider slide/whistle, spinner spin, and pause loop are looping
sounds. Hitsounds should normally have no more than 5 ms intrinsic delay.

**[OBSERVED-REF]** lazer's `Skin.RecycleSamples` adds extensions in
wav/mp3/ogg order and maintains separate stores for ordinary samples and
hit samples (`osu.Game/Skinning/Skin.cs`). `LegacySkin.GetSample` tries
ordered lookup names, path then basename, applies custom-sample-bank
suffix rules, and finally tries a universal sample name
(`LegacySkin.cs`, `GetSample`, `getLegacyLookupNames`,
`getFallbackSampleNames`). `TestSceneSkinResources.cs`,
`TestSampleRetrievalOrder`, checks extensionless, wav, mp3, then ogg
lookups.

**[PROPOSED]** A hit-sound request contains bank, sample kind, custom bank
index, suffix, volume, and whether beatmap samples are allowed. Resolution
order is:

1. eligible beatmap-local provider, if enabled and requested;
2. ruleset-specific user-skin candidate;
3. generic user-skin candidate;
4. universal/default candidate;
5. nagoya!'s original default sample.

Within each provider, try the documented bank/suffix names, then the
public extension order. A custom-bank request must not accidentally pick
an unrelated bank merely because it exists. All candidates and the chosen
result are recorded in a lookup trace.

### 6.2 Playback properties

**[PROPOSED]** The skin package supplies sample data and loop metadata;
the gameplay audio scheduler supplies start time, rate, pitch, volume,
and stop time. In particular:

- looped slider/spinner/pause samples have explicit start and stop events;
- nightcore and other rate mods affect playback rate at scheduling time,
  not by destructively rewriting cached PCM;
- `LayeredHitSounds` controls whether the normal layer always plays, as
  documented in `[General]` [OBSERVED-PUB];
- `CustomComboBurstSounds` selects combo-burst variants independently of
  combo milestone logic;
- decoded PCM is cached by content hash and source sample rate; playback
  rate and gain remain per-event state.

Sample-accurate scheduling and pause/resume behavior are specified in
`gameplay-engine.md`; skin resolution must never occur on the audio
callback thread.

## 7. Colors, transparency, anchors, and scaling

### 7.1 Colors and alpha

**[OBSERVED-PUB]** `skin.ini` notes define RGB as `R, G, B` and RGBA as
`R, G, B, a`, with omitted alpha defaulting to 255. Many RGB-only settings
ignore a supplied fourth component. `[Colours]` includes combo colors,
slider colors, input-overlay text, and UI colors; `[CatchTheBeat]` defines
hyper-dash colors; `[Mania]` defines lane, lighting, line, barline,
judgement-line, hold, and break colors, some with alpha.

**[OBSERVED-REF]** `LegacyDecoder.HandleColours` parses three or four
8-bit components and only consumes alpha when allowed. Combo keys are
recognized in the range 1–8. `LegacySkin.GetComboColour` selects by index
modulo the available color count (`LegacySkin.cs`). The default combo
list and fallback flag are in `SkinConfiguration.cs`.

**[PROPOSED]** Internally use straight-alpha RGBA8 and convert to the
renderer's required representation at the boundary. Record whether each
setting accepts alpha; do not globally discard or globally honor it.
Combo-color index base, combo offsets, and beatmap-color overrides are
fixture-tested because the public wiki's ordinal description and a simple
zero-based list lookup are not sufficient to prove stable equivalence.

### 7.2 Transparency and deliberate suppression

**[OBSERVED-PUB]** The FAQ instructs skinners to use transparent images to
suppress many elements, while some particles may simply be absent. Missing
ordinary elements otherwise fall back to defaults.

**[PROPOSED]** Distinguish three states:

- `Missing` — continue to the next provider;
- `PresentTransparent` — intentionally render nothing and stop fallback;
- `Invalid` — emit a diagnostic and apply the declared invalid-asset
  policy (normally treat as missing for resilience, but never execute a
  partially decoded resource).

This prevents an intentionally transparent asset from being replaced by
a default image.

### 7.3 Anchors, origins, and scale

**[OBSERVED-PUB]** Every per-element catalog table has `Origin` and
`Suggested SD Size` columns. `CursorCentre` defaults to 1 (center), with
0 selecting top-left. Version 2.0 changes several selection/ranking
anchors. Mania horizontal positioning is documented against a 480-pixel
height baseline.

**[OBSERVED-REF]** lazer defines `STABLE_MAGIC_SCALE_FACTOR = 1.6` for
converting legacy positioning values based in ×480 dimensions to ×768
(`LegacySkin.cs`). `LegacyManiaSkinDecoder.flushPendingLines` applies
position/array scaling and clamps `HitPosition` to 240–480 before
conversion. These are lazer compatibility details, not universal rules
for every element.

**[PROPOSED]** Define anchor (point in the parent) and origin (point in
the asset) separately. The registry stores both plus the coordinate
baseline and scale rule. Layout is computed in logical units and converted
to pixels once. Required tests cover 4:3, 16:9, ultrawide, SD/HD, and
integer/non-integer window scales. No element may acquire a different
hitbox from its visual origin: gameplay hit detection remains in beatmap
coordinates and is independent of skin scaling.

## 8. Missing-asset fallback and provider order

**[OBSERVED-REF]** lazer's `SkinProvidingContainer.FindProvider`,
`GetTexture`, `GetSample`, and `GetConfig` try local sources in order and
then the parent source unless fallback is disabled. `GetTextures` chooses
one provider for an animation rather than mixing frames across providers.
`RulesetSkinProvidingContainer.RefreshSources` transforms sources for the
active ruleset and inserts ruleset resources before the final default
skin. `BeatmapSkinProvidingContainer` independently controls beatmap
skins, colors, and hitsounds; storyboard samples bypass the hitsound
disable switch.

**[PROPOSED]** nagoya!'s default gameplay provider chain is:

```text
beatmap-local resources (if enabled)
  → active-ruleset transformation of beatmap resources
  → active-ruleset transformation of selected user skin
  → selected user skin
  → ruleset-required resources
  → original nagoya! default skin
```

The exact chain is configurable and logged because lazer has additional
special-case classic fallback behavior. A lookup result includes provider,
candidate, status, and reason. Required element groups fail loudly in
validation; optional cosmetic elements may resolve to `PresentTransparent`
or a documented no-op.

Fallback never changes gameplay logic. Colors, skins, and hitsounds have
independent enable switches so disabling beatmap visuals does not
accidentally disable beatmap hitsounds, and vice versa.

## 9. Ruleset-specific support

- **osu!** — versioned circle/slider/spinner families, combo colors,
  number prefixes/overlaps, cursor settings, slider-ball tint/flip, and
  layered hitsounds.
- **osu!taiko** — reserved `taiko` override folder [OBSERVED-PUB], taiko
  asset namespace, version 2.1 positioning, taiko sample banks, and
  grayscale/tint rules where documented. Exact tint equations require
  fixtures before claiming stable equivalence.
- **osu!catch** — catcher states, fruit/overlay families, catch-specific
  combo bursts from version 2.3, and `[CatchTheBeat]` hyper-dash colors.
- **osu!mania** — repeated `[Mania]` sections beginning with `Keys`;
  supported public keycounts 1–10, 12, 14, 16, and 18; per-column arrays,
  images, colors, hold parts, stage splitting, upside-down behavior, and
  version 2.5+ options [OBSERVED-PUB].

**[OBSERVED-REF]** `LegacyManiaSkinDecoder` holds lines until `Keys` is
found, silently ignores duplicate keycount configurations, limits array
writes to the destination length, and parses invalid array entries as
zero for compatibility (`OnBeginNewSection`, `ParseLine`,
`flushPendingLines`, `parseArrayValue`). `LegacyManiaSkinDecoderTest`
covers single/multiple/duplicate configs, extra data, colors, zero minimum
width, and empty array elements.

**[PROPOSED]** Missing array entries use documented defaults; excess
entries are diagnosed and ignored. Invalid numbers are not silently
converted to zero in nagoya!'s strict validation report, although a
stable-compat parsing profile may reproduce that behavior when verified.
Keycount-specific configuration is selected by exact keycount, with an
explicit fallback policy rather than accidental use of the nearest section.

## 10. Import, switching, caching, and validation

### 10.1 Import pipeline

**[PROPOSED]**

```text
archive/directory
  → enforce entry/byte/ratio/path limits
  → normalize package-internal names and reject collisions
  → parse skin.ini with bounded diagnostics
  → validate referenced assets and decode headers
  → compute content hash and immutable manifest
  → atomically publish package
  → optionally make it the selected skin
```

**[OBSERVED-REF]** lazer's importer reads `.osk`, hashes `.ini` and `.json`
files, obtains name/creator metadata from `skin.ini` with archive/folder
fallback, and supports replacing all files during update
(`SkinImporter.cs`, `HandledExtensions`, `HashableFileTypes`,
`ImportAsUpdate`, `checkSkinIniMetadata`). `RealmArchiveModelImporter.cs`
`ComputeHash` defines its content-hash input. These are useful reference
behaviors; nagoya! should hash **all** resource bytes relevant to rendering
so image/audio-only changes cannot reuse a stale cache.

Security and resource limits are original requirements:

- reject absolute paths, `..` traversal, symlinks, and entries escaping
  the package root;
- reject case-insensitive filename collisions and ambiguous duplicate ZIP
  entries;
- bound entry count, uncompressed bytes, per-file bytes, compression ratio,
  INI bytes/line length, image dimensions/pixel count, and audio duration;
- decompress and decode incrementally with byte limits, never trusting ZIP
  or image headers alone;
- perform import off the render/audio threads and publish atomically.

### 10.2 Switching and reload

**[OBSERVED-PUB]** The FAQ documents `Ctrl+Alt+Shift+S` for reloading the
selected skin. Earlier stable research also records that this shortcut is
deferred until returning to song select if pressed during gameplay or at
results [OBSERVED-PUB] `Client/Keyboard_shortcuts`.

**[PROPOSED]** A skin switch increments a generation number. New lookups
use the new generation; existing gameplay keeps its old immutable resource
handles until the play session ends. Reload during active gameplay is
either deferred or performed at an explicitly defined pause boundary—never
halfway through constructing a frame. All lookups and decoded resources
are keyed by package hash and generation policy, so stale entries are
unreachable even before eviction.

### 10.3 Cache design

**[PROPOSED]** Separate caches for:

- parsed immutable configuration (package hash + parser profile/version);
- encoded image bytes (package hash + logical candidate);
- GPU textures (encoded-image hash + renderer + wrap/scale policy);
- decoded PCM (sample-content hash + source format/rate);
- resolved lookup plans (package hashes of the whole provider chain +
  ruleset + options + resolution policy).

Caches are byte-bounded and LRU-evicted. Lookup plans contain no gameplay
timestamps or animation state. Audio callback and render threads only
acquire precomputed handles; a cache miss is resolved before gameplay or
on a worker with a predetermined fallback, never by blocking the audio
callback.

### 10.4 Validation report

**[PROPOSED]** Validation returns structured issues with severity,
package path, INI line where relevant, asset ID, and recommended action:

- `error`: unsafe path, resource-limit violation, ambiguous duplicate,
  unreadable mandatory configuration;
- `warning`: unknown key/section/version, missing optional asset,
  animation gap, HD dimension mismatch, invalid typed value, unused file;
- `info`: fallback used, deprecated element, latest-version resolution.

A package with warnings may load in compatibility mode. A package with
security errors is rejected. Incomplete ordinary skins are valid and use
fallbacks; “incomplete” is not synonymous with “malformed.”

## 11. Malformed and incomplete skins

| Case | Required nagoya! behavior [PROPOSED] | Compatibility status |
|---|---|---|
| No `skin.ini` | Load resources with resolved `latest` semantics and report it | Publicly documented; stable actual-client test pending |
| Empty `skin.ini` | Version 1.0 defaults; default colors/settings; load assets | Reference-tested in lazer; stable test pending |
| Unknown section/key | Diagnostic; preserve unrelated valid settings | Parser behavior reference-documented |
| Invalid boolean/number/color | Default that setting, path+line warning, continue | Exact stable recovery [UNRESOLVED] |
| Missing ordinary image/audio | Next provider, ultimately original default | Publicly documented default fallback |
| Transparent image | Stop fallback and render nothing | Publicly documented for many elements |
| Animation frame gap | Stop at first gap, warn, use contiguous prefix | Lazer reference behavior; stable [UNRESOLVED] |
| HD without SD | Use HD at scale 2 where policy allows | Reference-tested in lazer |
| SD without HD | Use SD at scale 1 | Public/reference behavior |
| Corrupt image/audio | Reject resource, warn, apply missing-asset policy | nagoya! safety policy |
| Duplicate mania keycount | First config in reference profile; report duplicate | Lazer reference; stable [UNRESOLVED] |
| Short/long mania arrays | Defaults for missing, ignore/diagnose excess | Public defaults + reference bounds |
| Case-colliding files | Reject import as ambiguous | nagoya! deterministic safety policy |
| ZIP traversal/symlink/bomb | Reject import before extraction | nagoya! security requirement |
| Skin switch during play | Defer or switch at pause boundary using generations | nagoya! consistency requirement |

## 12. Proposed Rust module boundaries

```text
nagoya-client-skin
  package      immutable manifest, content hash, archive/directory reader
  config       bounded skin.ini lexer/parser, versions, typed diagnostics
  registry     independent logical-asset metadata and filename mapper
  resolver     provider chain, SD/HD, animation, sample and color lookup
  validate     completeness, malformed input, security/resource limits
  cache        byte-bounded parsed/encoded/GPU/PCM/lookup-plan caches
  default      original nagoya! assets and fallback manifest
```

`nagoya-client-skin` has no dependency on a UI framework or ruleset
renderer. Ruleset crates supply element IDs and transformation policy;
the renderer consumes resolved handles. This preserves the Nagoya rule
that domain/format logic remains independent of transport and presentation.

## 13. Original default skin and deterministic fixture design

### 13.1 Original resource policy

**[PROPOSED]** The default nagoya! skin uses original geometric shapes,
original color choices, and synthesized PCM sounds generated from
mathematical formulas. It contains no extracted, traced, or redistributed
third-party assets. Its visual identity is designed independently of any
existing client. Third-party community skins are imported only at the
user's direction and are never bundled.

Fixture assets should be generated at test time or by a reviewed generator,
not downloaded. Each generated package includes a `PROVENANCE` file stating
that its pixels and samples were synthesized by the fixture generator.

### 13.2 Deterministic asset recipes

- **Images:** tiny RGBA PNGs with explicit dimensions and per-pixel values.
  Example SD `hitcircle.png`: 2×2 pixels, red/green/blue/transparent at
  known coordinates. Its `@2x` counterpart is 4×4 with a distinct alpha
  pattern so SD/HD selection is observable without visual comparison.
  Use nearest-neighbor expansion only where the test explicitly expects it.
- **Animation:** frames contain a solid 1×1 grayscale value equal to the
  frame index. This makes selected frame and frame time directly assertable.
- **Audio:** mono signed 16-bit PCM at 8000 Hz. Sample `n` is
  `((n * 37 + bank_id * 101 + kind_id * 17) % 255) - 128`, scaled to i16.
  Each bank/kind therefore has a distinct deterministic waveform. Loop
  fixtures use exactly 80 samples (10 ms); a separate 400-sample fixture
  tests duration limits. No recorded sound is used.
- **Archives:** ZIP entries are emitted in sorted order with fixed
  timestamps and permissions. Malicious fixtures are generated in memory;
  no executable or external payload is included.

Expected parser/resolver outputs are derived from these recipes and the
public rules, never captured from the resolver under test.

### 13.3 Fixture families

| Fixture | Original contents | Primary assertions |
|---|---|---|
| `F00-empty-ini` | Empty `skin.ini`, one SD image | Version 1.0, defaults, successful fallback |
| `F01-no-ini` | Image/audio only | `latest` resolution and diagnostic |
| `F02-versions` | Same logical assets under versions 1.0, 2.0, 2.5, 2.6, 2.7, latest | Correct version-gated element semantics |
| `F03-sd-hd` | Distinct 2×2 SD and 4×4 HD pixels | Preferred candidate, scale denominator, SD fallback, no frame mixing |
| `F04-animations` | Frames 0/1/2, a 0/1/3 gap, static-only, frame-zero-only | Consecutive prefix, static fallback, atomic provider selection, frame timing |
| `F05-audio` | Same logical sample as wav/mp3/ogg plus normal/soft/drum/custom-bank variants | Extension order, bank/suffix selection, universal fallback, loop metadata |
| `F06-colors` | RGB, RGBA, RGB-with-extra-alpha, invalid component, combo indices | Alpha policy, defaults, invalid-line isolation, combo selection |
| `F07-mania` | Repeated keycounts, short/long/invalid arrays, per-column images, duplicate keycount | Exact keycount selection, defaults, bounds, duplicate policy |
| `F08-providers` | Conflicting beatmap/user/default assets and independent option switches | Provider order and independent skin/color/hitsound switches |
| `F09-malformed` | Unknown sections/keys, bad numbers/colors, invalid UTF-8, long lines | Bounded diagnostics and independent-line recovery |
| `F10-archives` | Traversal, absolute path, symlink, duplicate/case collision, compression bomb, corrupt ZIP | Rejection before publication; no filesystem escape or excess allocation |
| `F11-switching` | Two package hashes with identical filenames but different pixels/PCM | Generation isolation, no stale cache hit, atomic reload |
| `F12-rulesets` | Same logical ID with osu!/taiko/catch/mania variants | Ruleset transformation and required-resource fallback |

Full machine-readable manifests and expected lookup traces belong in
`skin-compatibility.md` §5; the generator must be independent of the
implementation being tested.

## 14. Requirements carried into compatibility verification

- **REQ-SK-01** — Parse all documented sections, data types, defaults,
  and version gates with bounded diagnostics.
- **REQ-SK-02** — Resolve logical assets through an explicit provider
  chain with traceable fallback and no cross-provider animation mixing.
- **REQ-SK-03** — Support SD/HD selection with correct logical scaling.
- **REQ-SK-04** — Resolve contiguous animation sequences and explicit
  timing classes.
- **REQ-SK-05** — Resolve banked hitsounds in wav/mp3/ogg order with
  custom-bank and beatmap-sample rules.
- **REQ-SK-06** — Preserve color alpha policy, origin/anchor, and logical
  scaling independently of gameplay hitboxes.
- **REQ-SK-07** — Support all four rulesets and mania keycount-specific
  configuration.
- **REQ-SK-08** — Import atomically with path, collision, compression,
  image, audio, and parser resource limits.
- **REQ-SK-09** — Switch/reload by immutable generations with bounded
  caches and no stale lookups.
- **REQ-SK-10** — Treat incomplete skins as valid fallback cases and
  malformed/security-violating packages according to an explicit issue
  severity policy.
- **REQ-SK-11** — Ship only original default assets and independently
  generated fixtures with provenance.

Feature-by-feature evidence status, unresolved stable questions, and
conformance cases are maintained in `skin-compatibility.md`.

---

## 15. Reference-confirmed semantics (2026-12-20 research cycle)

This section records what the 2026-12-20 research cycle **established**
by inspecting the pinned ppy/osu @ `88a1332` legacy skin
implementation (REFERENCE — lazer behavior, not automatically stable)
and re-reading the pinned wiki (DOCUMENTED). Every claim below carries
its `file:symbol` or wiki-page citation inline; the curated outputs are
`skin-resource-catalog.md` (which includes a full reference section map
in its §2.2) and `skin-implementation-gap-analysis.md`.
Stable actual-client confirmation for every row below is still required
(procedures BT-D01…BT-D15 in `skin-behavioral-tests.md` §4); rows are
labeled with what is established and what remains UNKNOWN for stable.

### 15.1 Lexical semantics confirmed by reference inspection

| Construct | Reference behavior (REFERENCE) | Stable status |
|---|---|---|
| Line skipping | Whitespace-only lines and lines whose left-trimmed form starts with `//` are skipped (`LegacyDecoder.ShouldSkipLine`) | DOCUMENTED-consistent; stable UNKNOWN |
| Inline comments | A line is cut at the first `//` occurring at index > 0 — inline comments **are** stripped for `skin.ini` (`LegacyDecoder.StripComments`) | UNKNOWN — nagoya strict profile does not strip (GAP-P01); procedure BT-D01 |
| Section headers | `[Name]` switches section via enum parse; an **unknown section logs a warning and resets the current section to `[General]`** — following keys parse as General (`LegacyDecoder.ParseStreamInto`) | UNKNOWN — nagoya isolates unknown-section keys (GAP-P02); procedure BT-D02 |
| Key/value split | First `:` only, both parts trimmed; a line without `:` yields an empty value (`LegacyDecoder.SplitKeyVal`) | Consistent with §2.2; stable UNKNOWN |
| Error recovery | Each line parses inside try/catch; a failing line is logged with line number and parsing continues (`LegacyDecoder.ParseStreamInto`) | Consistent with §2.2 |
| Booleans | `true`/`false` strings accepted, else any integer via `Convert.ToInt32` — `2` is true (ppy/osu#18579) (`LegacySkin.genericLookup`) | CONFLICTING with wiki «0/1 only» (GAP-P03); procedure BT-D03 |
| Duplicate scalars | Dictionary last-wins (`SkinConfiguration.ConfigDictionary`) | Consistent with nagoya; stable UNKNOWN (OPEN-03) |
| Duplicate combo colours | **Appended in file order; duplicates accumulate** (`LegacyDecoder.HandleColours` → `CustomComboColours.Add`) | CONFLICTING with nagoya slot model (GAP-P04); wiki ordinal notes internally inconsistent; procedure BT-D04 |
| Combo colour selection | 0-based index modulo list length; ini `Combo1` == index 0 (`LegacySkin.GetComboColour`) | Wiki ordering text CONFLICTING; procedure BT-D04 |
| Version value | Any decimal accepted (gates are numeric comparisons); `latest` → 2.7; unparseable value **silently ignored** → template default 1.0 (`LegacySkinDecoder.ParseLine`) | UNKNOWN (OPEN-01); nagoya reports a compat mode instead (GAP-P05) |
| Absent `skin.ini` | Configuration defaults to `LATEST_VERSION` (2.7) with `IsLatestVersion` (`Skin` ctor) | DOCUMENTED-consistent (§2.3) |
| Beatmap skin version | Beatmap-local skins **never report a version** (`LegacyBeatmapSkin.GetConfig`) | UNKNOWN for stable |
| Filename cleaning | Doubled backslashes collapsed, quotes trimmed, separators standardized (`LegacyDecoder.CleanFilename`, stable-supported user error ppy/osu#21204) | UNKNOWN; nagoya stores paths verbatim (GAP-P14) |
| Encoding | UTF-8 `StreamReader` with BOM detection (`LineBufferedReader`); legacy ANSI behavior UNCLEAR | UNKNOWN (OPEN-02) |
| Mania parsing | Second decoder pass over the same stream; lines buffered until `Keys:` arrives; duplicate keycount: **first config wins**, duplicate section silently discarded (`LegacyManiaSkinDecoder`) | First-wins consistent with nagoya; stable UNKNOWN (OPEN-08) |
| Mania invalid array entries | Unparseable entries read as **0** (ppy/osu#26464, commented as stable parity) | REFERENCE claim of stable parity; nagoya strict diagnoses (GAP-P13) |
| `[CatchTheBeat]` section | **Every** line treated as a colour definition with alpha allowed, regardless of key name (`LegacySkinDecoder.ParseLine`) | Wiki documents 3 keys; stable UNKNOWN (GAP-P16) |
| `[Colours]` alpha | 4-component values accepted; 4th component **silently ignored** (alpha forced 255) | Consistent with nagoya RGB-only policy (§7.1) |

### 15.2 Version gates implemented in the reference

The reference implements these gates as numeric comparisons against the
resolved version (REFERENCE; wiki Versions table is DOCUMENTED but less
specific). Nagoya currently parses the version but applies **no** gates
(GAP-R04):

| Gate | Behavior | Citation |
|---|---|---|
| `< 2.0` | `sliderpoint30`/`sliderpoint10` judgement textures looked up | `OsuLegacySkinTransformer.getSliderPointTexture` |
| `> 1.0` | Hit-circle number fades in ¼ of the normal 240 ms (v2+ behavior) | `LegacyMainCirclePiece.updateStateTransforms` |
| `<= 1` | Reverse arrow rotates+pulses; `> 1` only pulses | `LegacyReverseArrow.load` |
| `> 1` | Ranking screen uses new-layout positions | `LegacySkin.GetDrawableComponent` |
| `< 2.3` | catch old-style catcher (`fruit-ryuuta`) may be used | `CatchLegacySkinTransformer.GetDrawableComponent` |
| `>= 2.1` | taiko input-drum half positions use newer layout constants | `LegacyInputDrum.load` |
| `>= 2.4` | mania right-side column line drawn (unless last column) | `LegacyStageBackground.ColumnBackground.load` |
| `< 2.5` / `>= 2.5` | mania `NoteBodyStyle` default `Stretch` vs `RepeatBottom`; `ExplosionScale`/`HoldNoteLightScale` forced to 1 below 2.5 | `LegacySkin.lookupForMania` |

### 15.3 Configuration key breadth and default mismatches

The complete key catalog (17 `[General]` + 18 `[Colours]` + 6 `[Fonts]`
+ 3 `[CatchTheBeat]` + 59 `[Mania]` keys, with types, defaults and
semantics) is curated in `skin-resource-catalog.md` §7 from
DOCUMENTED `Skinning/skin.ini` (+ Blank templates) and REFERENCE
`SkinConfiguration`/`LegacyManiaSkinConfiguration`. Mismatches between
the current nagoya defaults and the documented/reference defaults
(audited in `skin-implementation-gap-analysis.md` §2):

| Key | Nagoya current | Documented / reference | Class |
|---|---|---|---|
| `HitCircleOverlap` | default 0 | default **−2** | DOCUMENTED + REFERENCE agree — nagoya wrong (GAP-P06) |
| `AnimationFramerate` ≤ 0/absent | 60 FPS frame duration | wiki: default −1 = all frames in one second; reference: `1000/frameCount` for config-rate animations | DOCUMENTED + REFERENCE vs nagoya (GAP-P07) |
| `CustomComboBurstSounds` | bool | comma-split list of positive integers | DOCUMENTED type mismatch (GAP-P08) |
| mania `ColumnWidth` default | 30 (logical) | 30 raw × 1.6 = 48 logical | REFERENCE transform missing (GAP-P12) |
| combo colour default list | original nagoya colours | (255,192,0), (0,202,0), (18,124,255), (242,24,57) | DOCUMENTED + REFERENCE; nagoya original list is PROPOSED for the native default skin only (GAP-R08) |
| missing `[General]` keys | — | `ComboBurstRandom`, `CursorTrailRotate`, `SpinnerFadePlayfield`, `SpinnerFrequencyModulate`, `SpinnerNoBlink` | DOCUMENTED (GAP-P09) |
| missing `[Colours]` keys | — | `InputOverlayText`, `MenuGlow`, `SongSelectActiveText`, `SongSelectInactiveText`, `SpinnerBackground`, `StarBreakAdditive` | DOCUMENTED (GAP-P10) |
| missing `[Mania]` keys | only `Keys`/`ColumnWidth`/`NoteImage{N}`/`KeyImage{N}` | ~55 further keys incl. hold parts `NoteImage#H/L/T`, `KeyImage#D`, stage/lighting images, positions, colours, arrays | DOCUMENTED + REFERENCE (GAP-P11) |

### 15.4 Resolution semantics confirmed by reference inspection

- **Texture candidates** (REFERENCE `LegacySkin.GetTexture`): an
  existing `@2x` marker is stripped from the requested name; the
  `@2x` candidate is tried first when high-resolution sprites are
  allowed (`ScaleAdjust = 2`), then the plain name (`ScaleAdjust = 1`).
  Name remaps exist (e.g. `Menu/fountain-star` → `star2`). Extension
  probing (`.png`/`.jpg`) lives in the framework texture store
  (EXTERNAL to the pinned tree). Beatmap-local skins disable
  high-resolution lookup entirely (`LegacyBeatmapSkin.AllowHighResolutionSprites`
  = false) — the documented «HD exception».
- **Loader-store special cases** (REFERENCE `LegacyTextureLoaderStore`):
  `button-left/middle/right` are spliced into one nine-slice source;
  `taiko-bar-right`, `taikobigcircle`, `taikohitcircle`,
  `taikohitcircleoverlay` are converted to grayscale at load time.
- **Animation** (REFERENCE `LegacySkinExtensions.GetTextures` /
  `GetAnimation` / `getFrameLength`): the first provider with frame 0
  or the static texture is selected; frames enumerate from 0 and stop
  at the first missing index; static fallback when no frames; default
  frame length 1000/60 ms; with config rate > 0 → `1000/rate`; with
  config rate missing/≤ 0 (config-rate animations only) →
  `1000/frameCount` (one second total). Per-element timing classes are
  listed in `skin-implementation-gap-analysis.md` GAP-R05 (judgements
  60 fps; followpoint/sliderfollowcircle config-rate looping; `sliderb`
  empty-separator frames with velocity-scaled delay; `sliderscorepoint`
  static-only; mania judgements 20 fps; hold body 30 ms; column light
  `LightFramePerSecond`; catcher config-rate looping).
- **Samples** (REFERENCE `HitSampleInfo.LookupNames`,
  `LegacySkin.GetSample`/`getFallbackSampleNames`): candidates
  `Gameplay/{bank}-{name}{suffix}`, `Gameplay/{bank}-{name}`,
  `Gameplay/{name}`, each also tried as its basename; custom-bank
  suffix filtering by `EndsWith`; universal bare-name last resort;
  extension order wav → mp3 → ogg (`Skin.RecycleSamples`); taiko
  inserts a `taiko-` prefix into every candidate
  (`LegacyTaikoSampleInfo`); mania suppresses layered samples on
  mania-native maps; `LayeredHitSounds: 0` mutes layered samples
  (`LegacySkinTransformer.GetSample`); looping is a property of the
  consuming sound, not the lookup.
- **Beatmap-local skins** (REFERENCE `LegacyBeatmapSkin`): configuration
  is parsed from the `.osu` file itself; combo colours come from the
  beatmap `[Colours]` with default-fallback disabled; combo selection
  uses the offset-inclusive index (`ComboIndexWithOffsets`); custom
  sample banks enabled; mania config lookups disabled; version
  suppressed; gated by three independent options (skins / colours /
  hitsounds) in `BeatmapSkinProvidingContainer`.
- **Combo colours**: reference default list (255,192,0), (0,202,0),
  (18,124,255), (242,24,57) (`SkinConfiguration.DEFAULT_COMBO_COLOURS`);
  zero-alpha colours are rewritten to alpha 1 and some drawables apply
  doubled alpha (`LegacyColourCompatibility`) — stable quirks noted in
  the reference, stable verification UNKNOWN.
- **Mania coordinate transforms** (REFERENCE `LegacyManiaSkinDecoder` /
  `LegacyManiaSkinConfiguration` / `LegacySkin.lookupForMania`):
  positions are based on a 480-pixel height and converted with
  `STABLE_MAGIC_SCALE_FACTOR = 1.6`; `HitPosition` is clamped to
  [240, 480] before the flip `(480 − v) × 1.6`; `LightPosition`
  unclamped; `ColumnWidth` default 30 × 1.6 = 48; `ColumnLineWidth`
  default 2 (not scaled); per-column lookups `NoteImage{col}`,
  `NoteImage{col}H/T/L`, `KeyImage{col}`, `KeyImage{col}D`; shared
  `LightingN`, `LightingL`, `StageLeft/Right/Bottom/Light/Hint`,
  `Hit0…Hit300g`; missing keycount config → an empty default config is
  synthesized on demand; column indices are absolute across stages.

### 15.5 Profile divergence register

Where the current nagoya implementation deliberately differs from the
reference (each is a selectable-profile decision, never a silent
blend — skin-compatibility.md §4), the full audited list with proposed
changes and regression tests is `skin-implementation-gap-analysis.md`
§2–§4 (GAP-P01…P16, GAP-R01…R19, GAP-V01…V04, GAP-A01…A02, GAP-S01).
Headline divergences: inline-comment stripping, unknown-section reset,
boolean integer acceptance, combo colour list model, version parsing,
`AnimationFramerate` ≤ 0 semantics, mania array read-as-zero,
`[CatchTheBeat]` permissive parsing, case-insensitive lookup policy,
root-folder archive policy, and the original nagoya default combo
colours.

---

## 16. Phase II normative compatibility contract (2026-12-21)

This section consolidates the compatibility contract into explicit
decision tables for implementers. Each row carries the evidence class
defined in `binary-evidence-index.md` §1. Where stable code behavior is
not readable in the binary, the row states the profile behavior and keeps
the stable fact UNKNOWN rather than promoting a lazer or Wine observation.

### 16.1 Package and configuration decision table

| Input/condition | Required resolution (implementation contract) | Evidence / profile |
|---|---|---|
| Directory containing `skin.ini` or resources | Accept as package; normalize to `/`-separated relative entries | DOCUMENTED + PROPOSED |
| `.osk` archive | Accept deterministic ZIP; reject traversal, absolute path, symlink, duplicate/case-colliding entries, compression bombs and oversize entries before publication | PROPOSED security policy; REFERENCE importer |
| Single top-level folder in `.osk` | Normalization policy is **UNKNOWN** for stable; importer may normalize, but `strict` rejects/requires root `skin.ini` unless a profile explicitly enables stripping | UNKNOWN (OPEN-10) |
| Entry encoding/name | Package-internal namespace is case-sensitive; reject case collisions at import; host filesystem never decides resolution | PROPOSED determinism policy; stable Windows case behavior UNKNOWN |
| Text encoding | UTF-8 with optional BOM; invalid UTF-8 deterministic lossy replacement + diagnostic; legacy ANSI/code-page fallback UNKNOWN | DOCUMENTED/REFERENCE; stable UNKNOWN |
| Line comments | Skip whitespace-only and full-line `//`; reference strips inline `//` at first occurrence after index 0; macOS/Wine F11 observed inline comment stripped on a colour value | REFERENCE + RUNTIME-OBSERVED (host-specific) |
| Section headers | Known names case-sensitive; unknown section emits diagnostic; strict profile isolates keys, reference profile resets to `[General]`; stable behavior UNKNOWN | REFERENCE vs PROPOSED |
| Key/value | Split at first `:`; trim both; empty value distinct from absent key; line without `:` is empty value/diagnostic | REFERENCE + DOCUMENTED |
| Duplicate scalar | Last successfully parsed value wins in strict/reference profiles | REFERENCE; stable behavior UNKNOWN |
| Duplicate `ComboN` | `strict`: fixed 8-slot last-wins; `lazer-reference`: append in file order (duplicates accumulate); `stable-compat`: macOS/Wine F10 observed last-wins slot behavior, but Windows/stable contract remains UNKNOWN until binary/Windows evidence | CONFLICTING/REFERENCE + RUNTIME-OBSERVED host-specific |
| Boolean values | Wiki `0`/`1`; reference accepts `true`/`false`/any integer (`2` true); strict accepts `0`/`1` only; stable UNKNOWN | DOCUMENTED vs REFERENCE CONFLICTING |
| Numbers | Invariant-culture integer/decimal; no locale dependence; invalid typed value keeps prior/default and diagnoses line | DOCUMENTED + REFERENCE |
| Colours | 8-bit RGB or RGBA; per-setting alpha policy; `[Colours]` combo/slider colours are RGB-only (fourth component ignored, alpha 255); catch/mania keys that document alpha honour it; invalid line isolated | REFERENCE + DOCUMENTED |
| Version absent (no `skin.ini`) | Resolve `latest` (currently 2.7) with info diagnostic | DOCUMENTED + REFERENCE |
| Present `skin.ini`, no `Version` | Resolve `1.0` | DOCUMENTED + REFERENCE |
| `Version: latest` | Resolve newest supported (2.7) and record declared value | DOCUMENTED + REFERENCE |
| `Version: 1.0`…`2.7` | Parse numeric; apply version gates in §16.4 | DOCUMENTED + REFERENCE |
| Future/unknown `Version` | Warn and use newest known in reported compat mode; reference accepts arbitrary decimals; stable F09 loaded future version but internal resolution NOT TESTED | UNKNOWN (OPEN-01) |
| `[Mania] Keys:N` repeated | First complete config per keycount wins; duplicate diagnosed; stable behavioral half UNKNOWN | REFERENCE; enum values BINARY-INSPECTED |
| Invalid mania array entry | `strict`: diagnose + default; `lazer-reference`: read as 0; stable UNKNOWN | REFERENCE vs PROPOSED |
| `CustomComboBurstSounds` | Comma-split list of positive integers, not boolean; stable field `ComboSoundBursts` is a generic collection of integers (BINARY-INSPECTED) | DOCUMENTED + BINARY-INSPECTED |
| `HitCircleOverlap` absent | Default `-2` | DOCUMENTED + REFERENCE |
| `AnimationFramerate` absent/≤0 | Config-rate elements: one second total (`1000/frame_count`); non-config-rate elements stay 60 FPS; see timing classes §16.5 | REFERENCE + DOCUMENTED; integer positive rate confirmed RUNTIME-OBSERVED (F12) |
| `AllowTransparentColours` | Field exists in stable `Skin` (BINARY-INSPECTED); INI key spelling and semantics UNKNOWN | BINARY-INSPECTED; behavior UNKNOWN |
| `TriangleColours` | Field exists in stable `SkinOsu` (BINARY-INSPECTED); INI spelling/behavior UNKNOWN | BINARY-INSPECTED; behavior UNKNOWN |

### 16.2 Asset resolution decision table

| Request/condition | Decision (ordered) | Evidence |
|---|---|---|
| Logical asset lookup | Always start from `AssetId` (ruleset, category, name, variant); renderers never construct arbitrary paths | PROPOSED |
| Provider order | beatmap-local (if enabled) → ruleset-transformed beatmap → ruleset-transformed user → user → ruleset-required → original Nagoya default; configurable and traced | REFERENCE chain + PROPOSED |
| Provider-major vs HD-major | Provider-major: earlier provider's SD wins over later provider's HD | REFERENCE + PROPOSED (F03e) |
| Texture candidate | Strip any `@2x` from requested logical name; `HighResolution` tries `{name}@2x.png` (scale denominator 2) then `{name}.png` (1); `LowResolution` tries SD only | DOCUMENTED + REFERENCE |
| Beatmap-local HD | Beatmap-local provider never uses `@2x` and never strips `@2x`; version suppressed; mania config disabled; beatmap `.osu` is its config | REFERENCE (F-1/F-2/F-5) |
| Extension probing | `.png` default; documented `.jpg` elements list `.png` then `.jpg` (or `.jpg` only where documented); stable framework-level order partially UNKNOWN | DOCUMENTED + PROPOSED |
| Missing asset | Continue to next provider; ultimately original Nagoya default | DOCUMENTED + PROPOSED |
| Fully transparent asset | `PresentTransparent`: stop fallback, render nothing; palette+tRNS and 16-bit all-alpha-zero must also count (Nagoya gap GAP-R12; macOS/Wine F13 observed palette suppression) | DOCUMENTED + PROPOSED + RUNTIME-OBSERVED |
| Corrupt/undecodable asset | Reject resource, emit warning, treat as missing; never publish/display partial decode; no crash (F07 both clients) | PROPOSED + RUNTIME-OBSERVED |
| Animation frame 0 | Select provider whose frame 0 or static resolves; read frames from 0 until first missing/invalid; no cross-provider or SD/HD frame mixing; static fallback if no frames | REFERENCE + PROPOSED (F04) |
| Animation gap | Stop at first gap; later frames unused; warn (F04/F04b both clients stop at gap) | REFERENCE + RUNTIME-OBSERVED |
| Animation timing | Per-element timing class (fixed 60 FPS, INI rate `1000/rate`, one-second-total, element-defined, BPM/event); positive integer INI rate 1 observed as ~1 s/frame looping for scorebar-colour | REFERENCE + DOCUMENTED + RUNTIME-OBSERVED |
| Sample candidate | Per provider: bank-qualified (`{bank}-{name}{suffix}`, `{bank}-{name}`), generic (`{name}`), each with `Gameplay/` prefix and basename fallback in reference profile; extension order `.wav` → `.mp3` → `.ogg`; universal bare name last | DOCUMENTED + REFERENCE |
| Taiko sample | Reference inserts `taiko-` into every candidate; stable parity UNKNOWN | REFERENCE |
| Custom sample bank | Only beatmap-local provider may supply suffixed custom samples in reference; suffix filtering by `EndsWith`; universal last resort; stable rules UNKNOWN | REFERENCE |
| Looping sample | Loop metadata belongs to consuming sound (slider slide/whistle, spinner, pause loop); scheduler issues explicit start/stop; rate mods applied at playback | DOCUMENTED + PROPOSED |
| Layered hitsounds | Normal layer always plays unless `LayeredHitSounds: 0`; mania-native maps suppress layered samples in reference | DOCUMENTED + REFERENCE |
| Independent switches | Beatmap skins / colours / hitsounds independently enabled; storyboard samples outside hitsound-disable switch | REFERENCE |
| Cache/invalidation | Key parsed config by package hash + parser profile; textures by encoded hash + policy; PCM by sample hash/format/rate; lookup plans by whole provider-chain hashes; generation prevents stale hits | PROPOSED (F11) |
| Skin switch/reload | New lookups use new immutable package generation; old session retains old handles; mid-gameplay reload deferred or pause-boundary; reload scope stable UNKNOWN (F14 host probe inconclusive) | DOCUMENTED + PROPOSED |

### 16.3 Presentation semantics decision table

| Property | Contract | Evidence |
|---|---|---|
| Image dimensions | Suggested SD sizes are guidance, never rejection criteria; dimension mismatch warns; never distort image to fit | DOCUMENTED + PROPOSED |
| Logical scaling | `@2x` carries scale denominator 2; logical size equals SD equivalent; layout computed in logical units then converted once | DOCUMENTED + REFERENCE + PROPOSED |
| Origin/anchor | Each registry entry stores origin and anchor separately plus coordinate baseline (e.g. mania 480-baseline, ×1.6 conversion); `CursorCentre` 0/1 selects origin; suggested size is not origin | DOCUMENTED + REFERENCE |
| Alpha/colour | Internal straight-alpha RGBA8; alpha policy per setting; combo/slider RGB ignores fourth component; combo colour index modulo list length; reference default combo list `(255,192,0),(0,202,0),(18,124,255),(242,24,57)` for compat profiles, original list only for Nagoya default skin | DOCUMENTED + REFERENCE + PROPOSED |
| Blend/additive | Per-element blend metadata (additive where documented); stable tint/grayscale equations UNKNOWN; `taiko-bar-right`, `taikobigcircle`, `taikohitcircle(+overlay)` grayscale conversion is reference loader-store behavior | DOCUMENTED + REFERENCE; equations UNKNOWN |
| Number glyph composition | Font prefix (`default`/`score`) + overlap (default -2 for hit circle; reference `scoreentry` hardcoded); glyph scale 0.8 reference; glyph-run primitive missing in Nagoya render | DOCUMENTED + REFERENCE |
| Animation frame discovery | Registry separator per element (`-` default; `sliderb{n}` and `pippidon*{n}` no hyphen); contiguous from 0; atomic provider | DOCUMENTED + REFERENCE |
| Static fallback | If no animation sequence, resolve static asset through normal provider chain; static texture takes precedence over animation where documented (ranking hierarchy; mania root exception) | DOCUMENTED + REFERENCE |
| Missing animation frames | Gap terminates sequence at first missing index; no implicit frame; warn; stable same in F04/F04b | REFERENCE + RUNTIME-OBSERVED |
| Version gates | Data-driven gates: `<2.0` sliderpoint10/30; `>1.0` number fade 1/4; `<=1` reverse arrow rotate+pulse vs `>1` pulse; `>1` ranking layout; `<2.3` catch old catcher; `>=2.1` taiko drum layout; `>=2.4` mania right column line; `<2.5` vs `>=2.5` mania NoteBodyStyle/explosion scale/hold light scale; `>=2.6` arrow-*; `>=2.7` comboburst-mania | REFERENCE + DOCUMENTED; stable gate set UNKNOWN |
| Mania coordinates | Raw INI positions ×1.6 (`STABLE_MAGIC_SCALE_FACTOR`); `HitPosition` clamped [240,480] then `(480−v)×1.6`; `LightPosition` unclamped; `ColumnWidth` default 30×1.6=48 logical; `ColumnLineWidth` default 2 unscaled | REFERENCE + DOCUMENTED; stable parity of factor UNKNOWN |
| Mania config breadth | Full ~61 keys: arrays (`ColumnSpacing`, `ColumnLineWidth`, `LightingNWidth`, `LightingLWidth`), scalars (`HitPosition`, `LightPosition`, `ComboPosition`, `ScorePosition`, `WidthForNoteHeightScale`, `BarlineHeight`, `JudgementLine`, `KeysUnderNotes`, `UpsideDown`, `SeparateScore`, `SplitStages`, `LightFramePerSecond`, `NoteBodyStyle`, `SpecialStyle`, `ComboBurstStyle`, `ColumnStart`, `ColumnRight`, `StageSeparation`), image paths (`NoteImage#H/L/T`, `KeyImage#D`, `StageLeft/Right/Bottom/Hint/Light`, `LightingN/L`, `WarningArrow`, `Hit0…Hit300g`), flip/style/colour keys; BINARY-INSPECTED fields confirm names and map/optional types | DOCUMENTED + REFERENCE + BINARY-INSPECTED |

### 16.4 Ruleset coverage decision table

| Ruleset | Asset families | Configuration/selection rules | Status in Nagoya | Evidence |
|---|---|---|---|---|
| osu! | circles, sliders, spinners (old/new exclusive), judgements, particles, combo bursts, HUD/fonts, cursor, hitsound banks | `[General]`/`[Colours]`/`[Fonts]`; spinner old family if `spinner-background` exists else new; slider circle overlay/priority prefix rules; `sliderb-nd/spec` conditional; particles require corresponding hit image; version gates | Registry representative only; renderer maps hitcircle/approachcircle; many P0 gaps | DOCUMENTED + REFERENCE + NAGOYA-INSPECTED |
| osu!taiko | taiko circles/overlays, bars/drum/slider/flower, pippidon, roll/shaker, taiko sample prefix | Reserved `taiko` folder; `>=2.1` drum layout; big→normal circle fallback; `taiko-` sample prefix reference; grayscale/tint equations UNKNOWN | Registry name defects (pippidon, bars); no taiko render path | DOCUMENTED + REFERENCE + NAGOYA-INSPECTED |
| osu!catch | catcher old/new, fruit family+overlays, comboburst-fruits, hyper-dash colours | `<2.3` old catcher `fruit-ryuuta`; `>=2.3` new `fruit-catcher-*`, catch comboburst from 2.3; fail overrides kiai; `[CatchTheBeat]` three colour keys (reference permissive); hit explosions reference uses default classic skin | Registry name mismatches (`catcher-*`, `hyperdash*`); no catch render path | DOCUMENTED + REFERENCE + NAGOYA-INSPECTED |
| osu!mania | keys/notes/holds (1/2/S families), stage/lighting/judgements/comboburst-mania | Repeated `[Mania] Keys:N` (1–10,12,14,16,18); first duplicate wins reference; 480-baseline ×1.6 transforms; hold tail→head→note fallback; default config synthesized; `>=2.4`/`>=2.5`/`>=2.7` gates; `LightFramePerSecond`; root-directory ranking exception | Only Keys/ColumnWidth/NoteImage/KeyImage parsed; ~55 keys missing; no mania render path | DOCUMENTED + REFERENCE + BINARY-INSPECTED + NAGOYA-INSPECTED |

### 16.5 Animation timing classes (normative registry metadata)

Every animatable registry entry carries one timing class; a global
`AnimationFramerate` never overrides an element with a non-config class.

| Timing class | Duration rule | Examples (reference) | Stable status |
|---|---|---|---|
| `fixed_60fps` | 1000/60 ms per frame | judgements, hit bursts | DOCUMENTED/REFERENCE; stable UNKNOWN |
| `skin_ini_rate` | `AnimationFramerate > 0` → 1000/rate ms; absent/≤0 → 1000/frame_count total | followpoint, sliderfollowcircle, scorebar-colour, catcher | F12 observed integer rate 1 ≈ 1 s/frame (host-specific); non-positive reference semantics UNKNOWN |
| `one_second_total` | 1000/frame_count ms regardless of INI | config-rate animations with absent/≤0 rate in reference | REFERENCE |
| `element_defined` | fixed element constant | mania judgements 20 fps, hold body 30 ms, column light `LightFramePerSecond` (default 60, ≤0→24 reference) | REFERENCE; stable UNKNOWN |
| `beatmap_bpm` / `event_driven` | beatmap timing or gameplay event state | pippidon, slider ball velocity-scaled delay, lighting | DOCUMENTED; stable UNKNOWN |

### 16.6 Screen customization coverage summary

The per-screen element contracts are in `skin-screen-coverage.md` and the
implementation matrix in `skin-screen-compatibility-matrix.md` (53 rows,
161 Interface elements). Nagoya integration points are independent:
each screen asks the shared resolver for logical assets and applies its
own original layout/presentation; no existing client's screen
composition, coordinates, or visual identity is reproduced. The matrix
tracks each element's role, customization, resource requirements,
fallback, and honest verification status (PART/NT/BLK). Startup, menu,
song select, pause/fail, ranking, replay, multiplayer, notifications and
global UI resources remain largely unverified with actual clients; the
Phase II runtime probes cover only the isolated format contracts listed
in `docs/verification/client-skin-conformance.md` §7.

### 16.7 Culture-preservation classification

| Category | Examples in this contract | Rule |
|---|---|---|
| **Preserve** | Legacy package import, `skin.ini` vocabulary/version gates, conventional filenames, SD/HD `@2x`, animation frame discovery/timing, sample extension order/banks, transparent suppression, per-ruleset element families, mania keycount config | Required for existing community content to render/behave as intended; never silently changed |
| **Adapt** | Profile selection (`strict` / `legacy-public` / `lazer-reference` / `stable-compat`), host-independent case namespace, provider chain, coordinate transforms, safe decode limits, generation switching, structured diagnostics | Compatibility requirements translated into Nagoya's independent architecture |
| **Innovate** | Nagoya motion system, interaction feedback, accessibility, performance budgets, original default skin, independent screen layouts, cache/telemetry, diagnostics UI | Original design that improves usability/performance without damaging content compatibility |

The governing ADR is `docs/adr/0017-culture-preservation-and-independent-design.md`.
