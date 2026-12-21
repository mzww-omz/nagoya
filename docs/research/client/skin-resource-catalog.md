# Legacy skin resource catalog

Authoritative resource catalog for the legacy (osu!stable-format) skin system, written for the
nagoya! client (AGPL-3.0). It enumerates every documented skin resource — element filenames,
supported formats, configuration dependencies, and fallback contracts — across all four rulesets
(osu!, osu!taiko, osu!catch, osu!mania), the shared Interface elements, and the skinnable sounds.

> **Status: research catalog.** This document records what the pinned public wiki documents and
> what the pinned open-source reference implements. It is **not** a claim of nagoya!
> implementation support, and it contains **no new actual-client observations**. Stable
> actual-client verification is **BLOCKED on the Linux dev host** (ADR-0012: Wine AccessViolation
> crashes); the working stable lab is a separate macOS host. Existing lab evidence lives in
> `docs/verification/actual-client-report.md` and `docs/verification/macos-stable-environment.md`;
> nothing in this document is labeled OBSERVED. macOS lab procedures for future verification are
> referenced in `stable-behavioral-study.md` §9.

## 1. Evidence scheme, sources, and verified counts

### 1.1 Evidence labels (scheme aligned with `skin-implementation-gap-analysis.md` §1)

| Label | Meaning |
|---|---|
| **DOCUMENTED** | Stated in the pinned public osu! wiki (community-edited; not primary-source verification of the closed-source stable client). Cited by wiki page path. |
| **REFERENCE** | Identified in the pinned open-source reference ppy/osu @ `88a1332` (lazer). Establishes **lazer** behavior only, not automatically stable. Cited by `file:symbol`; the `REF:§n` shorthand used in table cells resolves through the section map in §2.2 below. |
| **OBSERVED** | Actual-client laboratory observation. **Not used in this document** (stable observation blocked on this host; see status note). |
| **INSPECTED** | Authorized inspection of the nagoya! implementation (`crates/nagoya-client-skin/src/*.rs`); the audited state summary is the committed `skin-implementation-gap-analysis.md`. |
| **INFERRED** | Reasoned conclusion from labeled evidence; never presented as verified. |
| **UNKNOWN** | Evidence insufficient; resolution path given in §9. |
| **CONFLICTING** | Sources disagree; both positions described. |

Existing repo labels map: OBSERVED-PUB → DOCUMENTED, OBSERVED-REF → REFERENCE, UNRESOLVED → UNKNOWN/OPEN.

### 1.2 Source citations

- **Wiki (DOCUMENTED):** pinned clone of ppy/osu-wiki at commit
  `f7a76278011d3de649cf1ccf6b2b0b02a0512669` (lab clone under the
  git-ignored `tools/client-lab/work/wiki/`). Page paths cited below are
  relative to the clone root, e.g. `wiki/Skinning/osu!/en.md`.
- **Reference (REFERENCE):** ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`
  (MIT), pinned clone under the git-ignored `references/osu/`; every
  REFERENCE claim carries a `file:symbol` citation inline or via the
  §2.2 section map. The curated reference findings are also committed in
  `skinning.md` §15 and `skin-implementation-gap-analysis.md`.
- **Implementation (INSPECTED):** `crates/nagoya-client-skin/src/{config,package,registry,resolver,default_skin,manager,image}.rs`,
  `crates/nagoya-client-render/src/*.rs`; audited state in the committed
  `skin-implementation-gap-analysis.md`.

Structured extraction working notes (wiki table extraction, reference
inspection notes, audit context) live in the git-ignored lab directory
`tools/client-lab/work/research-notes/` and are **not** committed; this
document is self-contained — every substantive claim carries its primary
citation inline.

### 1.3 Verified element counts

Counts below were verified for this document by direct count of the pinned wiki pages (ground
truth) and cross-checked against the git-ignored structured extraction used during research.
An earlier working count of the Interface page (158) did not survive verification and is
registered in §9 (item C-1); the pinned wiki page is ground truth.

| Catalog | Rows in this document | Direct count of pinned wiki page | Status |
|---|:-:|:-:|---|
| osu! elements (§4.1) | 47 | 47 (45 element headings + `sliderendmiss`/`slidertickmiss` in an alternate table format) | match |
| osu!taiko elements (§4.2) | 32 | 32 (31 headings + `taiko-barline` in a `####` infobox block) | match |
| osu!catch elements (§4.3) | 18 | 18 | match |
| osu!mania elements (§4.4) | 33 | 33 (32 headings + `mania-noteSH`, whose heading omits `.png`) | match |
| Interface elements (§5) | **161** | **161** element headings (32 mod icons) | **CONFLICTING** with the earlier working count of 158 (its breakdown sums to 160 and counts 31 mod icons) — §9 C-1; pinned page is ground truth |
| Sound files (§6) | 110 rows = **107 concrete** unique filenames + 3 templates | 110 unique mentioned names, of which 107 concrete | match on the concrete count (107); the 3 templates are additional — §9 C-2 wording note |
| skin.ini keys (§7) | 104 = 17 `[General]` + 17 `[Colours]` + 6 `[Fonts]` + 3 `[CatchTheBeat]` + 61 `[Mania]` | 17 + 17 + 6 + 3 + 61 | **CONFLICTING** with the earlier working count for `[Colours]` (17, not 18) and `[Mania]` (61, not 59) — §9 C-3, C-4 |

---

## 2. How to read the tables

### 2.1 Column legend

| Column | Meaning |
|---|---|
| **Element/file** | Resource filename as documented. The extension is part of the name and carries the **Formats** information: every image element is `.png` (with an optional `@2x` HD variant, §3.2) unless the cell shows another extension — `menu-background.jpg` is `.jpg`-only; sounds are `.wav`/`.mp3`/`.ogg` probed in the order in §3.4. |
| **Versions** | Skin versions (`Version:` in `skin.ini`) for which the element is active, as documented. `All` = every version; `1.0`/`2.0+` etc. = version-gated. |
| **Animated + frame naming** | Whether the element can be animated and the frame filename pattern (`{name}-{n}.png` default; exceptions noted). `No (frame 0 only)` = animation files are accepted but only frame 0 is used. |
| **Looped** | Looping behaviour **as documented**. `n/d` = not documented on the source page (do not assume). |
| **Beatmap-skinnable (BMS)** | Whether a beatmap-local skin may provide the element. `No*` = wiki marks "No" but flags the status as *suspected to be a bug* — treated as **CONFLICTING/ambiguous** (§9). `Yes*` = conditional (condition in the row). |
| **Blend** | Documented blend mode (Normal / Multiplicative / Additive). `(Varies)` = depends on use, detailed in the row. |
| **Origin** | Documented anchor/origin. `(Varies)` = depends on screen/state. |
| **Suggested SD size** | Documented suggested standard-definition pixel size; `-` = none given; `n/d` = not documented. |
| **Config dependencies** | `skin.ini` keys (and Options settings) that affect the element, from the wiki `skin.ini` page (DOCUMENTED) and the pinned ppy/osu reference (REFERENCE, §2.2 map). |
| **Fallback contract** | What happens when the element is missing or suppressed: default-skin fallback, transparent-image suppression, version-gated absence, Lazer-only no-effect-in-stable, element-specific substitution rules. |
| **Evidence** | Label(s) for the row's claims, using the abbreviations in §1.2. |

### 2.2 Evidence abbreviations used in table cells

| Abbrev | Label | Citation |
|---|---|---|
| `DOC:INI` | DOCUMENTED | `wiki/Skinning/skin.ini/en.md` |
| `DOC:INI-B` | DOCUMENTED | `wiki/Skinning/skin.ini/Blank/en.md` |
| `DOC:OSU` | DOCUMENTED | `wiki/Skinning/osu!/en.md` |
| `DOC:TAI` | DOCUMENTED | `wiki/Skinning/osu!taiko/en.md` |
| `DOC:CAT` | DOCUMENTED | `wiki/Skinning/osu!catch/en.md` |
| `DOC:MAN` | DOCUMENTED | `wiki/Skinning/osu!mania/en.md` |
| `DOC:IF` | DOCUMENTED | `wiki/Skinning/Interface/en.md` |
| `DOC:SND` | DOCUMENTED | `wiki/Skinning/Sounds/en.md` |
| `DOC:FAQ` | DOCUMENTED | `wiki/Skinning/FAQ/en.md` |
| `DOC:HIST` | DOCUMENTED | `wiki/Skinning/History/en.md` |
| `DOC:OV` | DOCUMENTED | `wiki/Skinning/en.md` |
| `REF:§n` | REFERENCE | section `n` of the reference inspection, resolved by the map below (ppy/osu @ `88a1332`; key `file:symbol` citations also named inline in cells) |
| `INS:file` | INSPECTED | nagoya! source file under `crates/nagoya-client-skin/src/` (audited state: `skin-implementation-gap-analysis.md`) |
| `INF` / `UNK` / `CON` | INFERRED / UNKNOWN / CONFLICTING | see §9 register |

A parenthesised `(§n)` after a `DOC:` citation is a navigational reference to
the section numbering of the source wiki page's table structure (the
structured extraction lives in git-ignored lab notes); every substantive
value is inline in this document's rows. References like "registered §9 U-5"
point to this document's own §9 register.

**`REF:§n` section map** (ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`):

| § | Area | Primary files/symbols |
|---|---|---|
| §1 | skin.ini parsing semantics | `osu.Game/Beatmaps/Formats/LegacyDecoder.cs` (`ParseStreamInto`, `ShouldSkipLine`, `StripComments`, `SplitKeyVal`, `CleanFilename`, `HandleColours`); `osu.Game/Skinning/LegacySkinDecoder.cs` (`ParseLine`); `osu.Game/Skinning/LegacyManiaSkinDecoder.cs` |
| §2 | Version handling | `osu.Game/Skinning/SkinConfiguration.cs` (`LATEST_VERSION`); `LegacySkinDecoder.cs`; `osu.Game/Skinning/Skin.cs` ctor; `osu.Game/Skinning/LegacyBeatmapSkin.cs` (`GetConfig`) |
| §3 | Configuration keys/defaults | `SkinConfiguration.cs`; `osu.Game/Skinning/LegacySkin.cs` (`genericLookup`, `legacySettingLookup`); `osu.Game/Skinning/LegacySkinExtensions.cs` (`GetFontPrefix`/`GetFontOverlap`); ruleset `*SkinConfiguration.cs` |
| §4 | Texture lookup | `LegacySkin.cs` (`GetTexture`); `osu.Game/Skinning/LegacyTextureLoaderStore.cs`; `LegacyBeatmapSkin.cs` (`AllowHighResolutionSprites`); `osu.Game/Skinning/Skin.cs` (`CreateTextureLoaderStore`) |
| §5 | Animation | `osu.Game/Skinning/LegacySkinExtensions.cs` (`GetTextures`, `GetAnimation`, `getFrameLength`, `SIXTY_FRAME_TIME`); ruleset `Legacy/` pieces (`LegacySliderBall.cs`, `LegacyBodyPiece.cs`, `LegacyColumnBackground.cs`, …) |
| §6 | Sample lookup | `osu.Game/Audio/HitSampleInfo.cs` (`LookupNames`); `LegacySkin.cs` (`GetSample`, `getLegacyLookupNames`, `getFallbackSampleNames`); `Skin.cs` (`RecycleSamples`); `osu.Game.Rulesets.Taiko/Skinning/Legacy/TaikoLegacySkinTransformer.cs`; `osu.Game.Rulesets.Mania/Skinning/Legacy/ManiaLegacySkinTransformer.cs` |
| §7 | Colours | `LegacyDecoder.cs` (`HandleColours`, `MAX_COMBO_COLOUR_COUNT`); `LegacySkin.cs` (`GetComboColour`); `SkinConfiguration.cs` (`DEFAULT_COMBO_COLOURS`); `osu.Game/Skinning/LegacyColourCompatibility.cs` |
| §8 | Mania config | `LegacyManiaSkinDecoder.cs` (`flushPendingLines`, `parseArrayValue`); `osu.Game/Skinning/LegacyManiaSkinConfiguration.cs`; `LegacySkin.cs` (`lookupForMania`); `osu.Game/Skinning/LegacyManiaSkinConfigurationLookup.cs` |
| §9 | Ruleset element lists | `osu.Game.Rulesets.Osu/Skinning/Legacy/` (`OsuLegacySkinTransformer.cs`, `LegacyMainCirclePiece.cs`, `LegacyCursor.cs`, `LegacyCursorTrail.cs`, `LegacyOldStyleSpinner.cs`, `LegacyNewStyleSpinner.cs`, …); `osu.Game.Rulesets.Taiko/Skinning/Legacy/`; `osu.Game.Rulesets.Catch/Skinning/Legacy/`; `osu.Game.Rulesets.Mania/Skinning/Legacy/` |
| §10 | Wiki conflicts | divergences noted inline in the ruleset `Legacy/` files (comments referencing stable behavior and ppy/osu issues) |
| App. | `.osk` importer | `osu.Game/Skinning/SkinImporter.cs` (`HandledExtensions`, `HashableFileTypes`, `checkSkinIniMetadata`); `osu.Game/Skinning/DefaultLegacySkin.cs` |

`n/d` in any cell reproduces the source catalog's "not documented" marker — no value may be
assumed. Wiki yes/no badges are rendered as Yes/No; the wiki's "unknown" as **unknown**.

---

## 3. Package-level resource rules

### 3.1 Package forms and `skin.ini` location

| Rule | Evidence |
|---|---|
| A skin is distributed either as a folder or as an `.osk` archive (ZIP). Export is via Options → "Export as .osk". | DOC:FAQ (§9.1); DOC:OV |
| `skin.ini` is an initialization file found in almost every skin folder; it defines how the client displays certain skin elements. Exactly five sections exist: `[General]`, `[Colours]`, `[Fonts]`, `[CatchTheBeat]`, `[Mania]`. | DOC:INI |
| nagoya! accepts `.osk` ZIP + directory import with security limits (traversal/absolute/symlink/duplicate/case-collision/compression-bomb/oversize rejected); `skin.ini` must be at package **root** — no root-folder stripping. | INS:package.rs |
| The lazer importer handles `.osk` archives only, deletes the archive after import, and normalizes the package layout (root-folder stripping) — nagoya!'s root requirement therefore differs from the reference importer. | REF:Appendix (`osu.Game/Skinning/SkinImporter.cs`); CON with INS:package.rs — registered §9 U-14 |
| Skinning sets (ranking criteria): for **beatmap skins only**, if a beatmap skin contains a single element of a listed set, it must contain all other elements of that set. | DOC:OV (§1) |
| osu!taiko playfield parts can be overridden by a folder called `taiko` inside the skin folder (case-insensitive per FAQ); the user must explicitly enable "Use Taiko skin for Taiko mode" in Options, otherwise default skin elements are used. | DOC:TAI (page rule); DOC:FAQ (§9.1) |
| Missing elements fall back to default images; 200+ skinnable elements exist, not counting animation frames. Skin reload shortcut: `Ctrl`+`Alt`+`Shift`+`S`. | DOC:FAQ (§9.1) |

### 3.2 `@2x` SD/HD rules

| Rule | Evidence |
|---|---|
| HD images carry the `@2x` suffix (e.g. `cursor@2x.png`) and have **doubled dimensions** (e.g. `hitcircle.png` 128x128 → `hitcircle@2x.png` 256x256). Every sprite has an HD counterpart, including every animation frame. | DOC:FAQ (§9.5) |
| **Documented stable threshold: resolutions supporting HD images begin at a minimum of 800 pixels in height.** Two resolution modes: LowResolution (ignores HD) and HighResolution (prefers HD, falls back to SD). | DOC:FAQ (§9.5) |
| Lazer reference: `AllowHighResolutionSprites` (default `true`) strips `@2x` from the requested name, then tries `{name}@2x{ext}` (ScaleAdjust = 2) before the plain `{name}` (ScaleAdjust = 1). | REF:§4.1 (`osu.Game/Skinning/LegacySkin.cs`, `GetTexture`) |
| **Beatmap-skin HD exception:** `LegacyBeatmapSkin.AllowHighResolutionSprites => false` — beatmap-local skins never use `@2x` candidates and never strip `@2x` (code comment: "matching stable"). | REF:§4.3 (`osu.Game/Skinning/LegacyBeatmapSkin.cs`) |
| The 800px height threshold has **no counterpart in the pinned lazer tree** (any resolution gate lives in osu.Framework — EXTERNAL). Stable threshold is DOCUMENTED only; lazer-side equivalent UNKNOWN. | DOC:FAQ (§9.5) vs REF:§4.1 — CON/UNK, registered §9 U-5 |
| nagoya! resolver: strips `@2x`, tries `{name}@2x.png` then `{name}.png` **per provider** (provider-major: a beatmap SD texture beats a user-skin HD texture); HD/SD are never mixed within an animation sequence. | INS:resolver.rs |
| HighResolution mode prefers HD and falls back to SD when no HD sprite is available (documented stable mode semantics). | DOC:FAQ (§9.5) |

### 3.3 Animation frame naming rules

| Rule | Evidence |
|---|---|
| Default frame naming: element name + hyphen + index starting at 0 (e.g. `scorebar-colour-0.png`, `scorebar-colour-1.png`, …). Not all elements use a hyphen — check the per-element listing. | DOC:FAQ (§9.7) |
| **Empty-separator exceptions:** `sliderb{n}.png` (osu! slider ball) and `pippidon{n}.png` family (osu!taiko) use **no hyphen** before the frame number. | DOC:OSU (§3.4); DOC:TAI (§4.1); DOC:FAQ (§9.7) |
| Lazer reference frame enumeration: separator default `"-"`; `sliderb` uses separator `""` (`sliderb0`, `sliderb1`, …); frames enumerated from 0 and the sequence **stops at the first missing index** (gaps terminate; later frames unreachable); if no frames are found the single static `{name}` texture is used; the first provider in the chain having frame 0 (when animatable) or the static texture is the retrieval source (no cross-provider frame mixing). | REF:§5 (`osu.Game/Skinning/LegacySkinExtensions.cs`, `GetTextures`) |
| `cursor-ripple` animation frames are `cursor-ripple-0..` (hyphen separator). | REF:§9.1 (`osu.Game.Rulesets.Osu/Skinning/Legacy/OsuLegacySkinTransformer.cs`, CursorRipple case) |
| nagoya! resolver: animations are atomic per provider; frames `{name}-0..` until first missing (gap stops the sequence; a 16-frame gap probe reports unused later frames); static fallback; HD/SD never mixed within a sequence. | INS:resolver.rs |
| Frame timing: wiki documents `AnimationFramerate` (default `-1` = all frames in one second) with exceptions (circleoverlays, sliderball, pippidon, osu!mania notes and lighting); FAQ notes rates are inconsistent (some use the ini value, some client-defined, some BPM-based). Lazer: default 60 fps per frame; with config rate > 0 → `1000/rate`; missing/zero/negative → `1000/frameCount` (whole animation = 1 s). nagoya!: default 60 fps; `AnimationFramerate` > 0 → `1e9/rate` ns; non-positive → 60 fps (**profile difference** from both wiki `-1` semantics and lazer `1000/frameCount`). | DOC:INI (§2.2); DOC:FAQ (§9.7); REF:§5 (`getFrameLength`); INS:resolver.rs — CON, registered §9 C-5 |
| Frame rates documented as fixed/client-defined per element family are recorded in the per-element rows (§4–§6). | DOC:OSU/TAI/CAT/MAN/IF passim; REF:§5 |

### 3.4 Sample extension order and lookup

| Rule | Evidence |
|---|---|
| Sound format preference hierarchy: **`.wav` > `.mp3` > `.ogg`** (`.wav` preferred because it loops short sounds better). Valid formats: `.wav`, `.mp3`, and/or `.ogg`. | DOC:FAQ (§9.4); DOC:SND (§8) |
| Lazer reference probe order is wav → mp3 → ogg: the framework store adds wav and mp3 internally and `ogg` is appended explicitly last "to ensure expected ordering" matching stable. | REF:§6.1 (`osu.Game/Skinning/Skin.cs`, `RecycleSamples`) |
| nagoya! resolver: per provider, bank-qualified candidates then universal candidates, each probed wav/mp3/ogg; custom bank index appended to the suffix. | INS:resolver.rs |
| Full sample candidate-name order (banks, custom-suffix filtering, basename fallback, taiko prefix, mania layered suppression) is cataloged in §6.3 with REFERENCE labels; stable-side specifics not documented on the pinned wiki are marked UNKNOWN there. | REF:§6.2–6.3; DOC:SND |

### 3.5 Transparent-image suppression semantics

| Rule | Evidence |
|---|---|
| To remove an element, place a **transparent image** with that element's filename in the skin, then reload. Documented recipes: transparent `cursormiddle.png` (unwanted middle sprite), transparent `lighting.png` (or disable "Hit Lighting" in Options), transparent `sliderendcircle.png` (remove slider end circle), transparent `hit300-0.png`/`hit300g-0.png`/`hit300k-0.png` (hide 300 hit scores). | DOC:FAQ (§9.8) |
| Particles are the exception: delete `particle50.png`/`particle100.png`/`particle300.png` — no transparent image needed. | DOC:FAQ (§9.8) |
| nagoya! resolver: `PresentTransparent` (all-alpha-zero 8-bit RGBA / gray+alpha PNG) **stops the provider chain** (suppression, not fallback); invalid images warn and are treated as missing. Transparency detection covers only 8-bit RGBA/GrayscaleAlpha — palette/tRNS/16-bit PNGs are treated as not-transparent; interlaced PNGs are rejected as unsupported (stable supports them — potential compat gap). | INS:resolver.rs; INS:image.rs; audit context — gap registered §9 U-12 |
| Overlays (elements placed on top of the same-named element without the `overlay`/`-overlay` suffix) are **not coloured or tinted**; only a small handful of elements have overlays. | DOC:FAQ (§9.3) |

### 3.6 Case sensitivity and parsing notes

| Rule | Evidence |
|---|---|
| `skin.ini` commands are **case sensitive** — spelling and capitalisation must be exact; booleans accept only `1`/`0`; the `[Colours]` header must not be spelled `[Colors]`. | DOC:INI (§2) |
| Lazer reference accepts **any non-zero integer** as `true` for bool settings (e.g. `2`, ppy/osu#18579) and strips inline `//` comments; nagoya! accepts exactly `0`/`1` and strips **full-line** `//` comments only (inline comments NOT stripped). Both are profile differences from each other; stable behavior for inline comments is not verified here. | DOC:INI vs REF:§1.1, §3 (`LegacySkin.cs`, `genericLookup`) vs INS:config.rs — CON, registered §9 C-6, U-7 |
| nagoya! package entry names are exact-case; case-colliding entries are rejected at import; lookup is exact-case only. Windows stable is case-insensitive on the filesystem — **host-dependent behavior, unresolved**. | INS:package.rs; audit context — registered §9 U-6 |
| Lazer `CleanFilename` collapses double backslashes (documented stable-supported user error, ppy/osu#21204), trims quotes, standardises separators. | REF:§1.6 (`LegacyDecoder.cs`, `CleanFilename`) |
| Combo colours: wiki documents `Combo1`–`Combo8` (8 slots). Lazer **appends** duplicate `ComboN` keys in file order (duplicates accumulate); nagoya! uses fixed 8 slots with last-wins per index. Lazer combo-colour selection is 0-based modulo (`Combo1` = index 0); missing lookup → white at the call site. nagoya! falls back to its own default colour list, deliberately NOT the documented stable defaults (255,192,0),(0,202,0),(18,124,255),(242,24,57). | DOC:INI (§2.3); REF:§7 (`LegacyDecoder.cs` `HandleColours`; `LegacySkin.cs` `GetComboColour`; `SkinConfiguration.DEFAULT_COMBO_COLOURS`); INS:config.rs, resolver.rs — CON, registered §9 C-7 |

### 3.7 Version semantics (summary; full key-by-key index in §7)

| Rule | Evidence |
|---|---|
| `Version:` selects the skin behavior version. Documented versions: 1.0, 2.0, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, `latest`, plus the special `User` folder (always latest). Default: `latest` if the folder has **no** `skin.ini`; `1.0` if `skin.ini` exists without `Version`. Wiki warns never to distribute skins as `latest`. | DOC:INI (§2.1) |
| Lazer: `LATEST_VERSION = 2.7`; `latest` sets `IsLatestVersion`; any other decimal is accepted (gates are plain numeric comparisons); an **unparseable value is silently ignored** leaving the template default 1.0; a skin with **no configuration file** gets `latest`; **beatmap skins never report a version** (`GetConfig` returns null unconditionally). | REF:§2 (`SkinConfiguration.cs`; `LegacySkinDecoder.cs`; `Skin.cs` ctor; `LegacyBeatmapSkin.cs` `GetConfig`) |
| nagoya!: versions 1.0–2.7 + `latest` parsed; unknown versions → compat-mode **warning** (differs from lazer's silent ignore). | INS:config.rs; audit context |
| Version gates actually implemented in the lazer reference (numeric comparisons): `<2.0` sliderpoint10/30 lookups; `>1.0` hit-circle number fade timing; `<=1` reverse-arrow rotation; `>1` ranking-screen new layout; `<2.3` old-style catcher; `>=2.1` taiko drum layout; `>=2.4` mania right column line; `<2.5`/`>=2.5` mania `NoteBodyStyle`/explosion-scale defaults. nagoya! currently implements **no** version gates on element semantics. | REF:§2 gate table; INS:audit context (registry has no version ranges) |

## 4. Per-ruleset element catalogs

Every element row of the pinned wiki ruleset pages appears below (counts verified in §1.3).
Columns follow the §2.1 legend; a **Notes** column preserves the source page's functional notes
(positioning, tinting, orientation contracts — public format data, not artwork reproductions).
All image elements are `.png` with optional `@2x` variants (§3.2) unless noted.

### 4.1 osu! — 47 elements (source: `wiki/Skinning/osu!/en.md`)

**Comboburst (1):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `comboburst.png` | All | No (set via `comboburst-{n}.png`) | n/d | Yes | Normal | Centre | - | `CustomComboBurstSounds`, `ComboBurstRandom` (not taiko); can be disabled in Options | Missing → default skin image; one image of the set appears at a combo milestone | v2.2−: also osu!catch's comboburst; v2.3+: osu! only; should face right | DOC:OSU (§3.1); DOC:INI (§2.2) |

**Default numbers — hit circle numbers (10):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `default-0.png` | All | No | n/d | Yes | Normal | Centre | - | `HitCirclePrefix` (default `default`), `HitCircleOverlap` (wiki default −2; nagoya default 0 — CON §9 C-8) | Missing → default skin digit | v1.0: expand then fade with the hit circle (Hidden: fade only); v2.0+: fade out; downscaled 0.8x | DOC:OSU (§3.2); DOC:INI (§2.4); INS:config.rs |
| `default-1.png` | All | No | n/d | Yes | Normal | Centre | - | same as `default-0.png` | Missing → default skin digit | same shared notes | DOC:OSU (§3.2); DOC:INI (§2.4) |
| `default-2.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-3.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-4.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-5.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-6.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-7.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-8.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |
| `default-9.png` | All | No | n/d | Yes | Normal | Centre | - | same | Missing → default skin digit | same shared notes | DOC:OSU (§3.2) |

**Hit circles (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `approachcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 126x126 | `[Colours]` `Combo1`–`Combo8` (tint follows hit circle's combo colour) | Missing → default skin image | Shrinks over time; not used with Hidden (first approach circle re-enableable in Options); should be a circle | DOC:OSU (§3.3); DOC:INI (§2.3) |
| `hitcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 118x118 (circle), 128x128 (file) | `[Colours]` `Combo1`–`Combo8` (tint) | Missing → default skin image; **also used for `sliderstartcircle`/`sliderendcircle` when those are not skinned** | Fades in before tap, expands when tapped/missed (Hidden: fade in, only fade out); should be a circle | DOC:OSU (§3.3) |
| `hitcircleoverlay.png` | All | No (animatable in the past — DOC:HIST §10.3) | n/d | Yes | Normal | Centre | 118x118 (circle), 128x128 (file) | `HitCircleOverlayAboveNumber` (default 1; legacy typo `HitCircleOverlayAboveNumer` still works) | Missing → default skin image. **Slider overlay rules:** if `sliderstartcircle`/`sliderendcircle` exists without its overlay, `hitcircleoverlay` is NOT displayed at all on slider starts/ends; if the slider circle does not exist, `hitcircleoverlay` is used as the overlay sprite for slider starts/ends | Fades in before tap, expands when tapped/missed; overlays the combo number by default (set key to `0` to underlay); should be a circle | DOC:OSU (§3.3); DOC:INI (§2.2); REF:§9.1 (`OsuSkinConfiguration.cs`) |
| `hitcircleselect.png` | All | No | n/d | Yes | Normal | Centre | 118x118 (circle), 128x128 (file) | — | Missing → default skin image | Only used in the beatmap editor; should be a circle | DOC:OSU (§3.3) |
| `followpoint.png` | All | Yes — `followpoint-{n}.png` | n/d | Yes | Normal | Centre | - | `AnimationFramerate` (REF: animatable, looping, config frame rate) | Missing → default skin image; frame sequence stops at first gap (REF:§5) | Arrow-like figures should point right; stays on screen 1.2 s (1200 ms) | DOC:OSU (§3.3); REF:§5 (`OsuLegacySkinTransformer.cs`, FollowPoint case) |
| `lighting.png` | All | No | n/d | Yes | Additive | Centre | 100x100 | Can be disabled in Options; tinted by combo colour | Missing → default skin image; **transparent `lighting.png` suppresses it** (DOC:FAQ §9.8) | Used during kiai time (coloured afterimage in hitburst explosion; glow behind hit circles); also used in osu!taiko and osu!catch; v2.0+ expanding animation is smaller | DOC:OSU (§3.3); DOC:FAQ (§9.8) |

**Slider (12):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `sliderstartcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 118x118 (circle), 128x128 (file) | — | Missing → **`hitcircle.png` is used instead**; overrides `hitcircle.png` for the slider start if skinned | Fades in before tap, expands when tapped/missed (Hidden: fade in, only fade out); should be a circle | DOC:OSU (§3.4) |
| `sliderstartcircleoverlay.png` | All | No (animatable in the past — DOC:HIST §10.3) | n/d | Yes | Normal | Centre | 118x118 (circle), 128x128 (file) | `HitCircleOverlayAboveNumber` | **`sliderstartcircle.png` is required for it to work**; missing → default / `hitcircleoverlay` rules above | Overlays combo number by default; should be a circle | DOC:OSU (§3.4); DOC:INI (§2.2) |
| `sliderendcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 118x118 (circle), 128x128 (file) | — | Missing → **`hitcircle.png` is used instead**; **transparent `sliderendcircle.png` removes the slider end circle** (DOC:FAQ §9.8) | Fades in before completing, expands when completed; should be a circle | DOC:OSU (§3.4); DOC:FAQ (§9.8) |
| `sliderendcircleoverlay.png` | All | No (animatable in the past — DOC:HIST §10.3) | n/d | Yes | Normal | Centre | 118x118 (circle), 128x128 (file) | `HitCircleOverlayAboveNumber` | **`sliderendcircle.png` is required**; overrides `hitcircleoverlay.png` for the slider end | Same fade/expand behaviour; should be a circle | DOC:OSU (§3.4) |
| `reversearrow.png` | All | No | n/d | Yes | Normal | Centre | 118x118 (circle), 128x128 (file) | Version gate: rotates only for version ≤ 1 (REF) | Missing → default skin image | osu! rotates it to line up with the slider's path; pulses at the BPM; arrow-like figures should point right | DOC:OSU (§3.4); REF:§2, §9.1 (`LegacyReverseArrow.cs`, `load`) |
| `sliderfollowcircle.png` | All | Yes — `sliderfollowcircle-{n}.png` | n/d | Yes | Normal | Centre | 256x256 | `AnimationFramerate` (REF: animatable, looping, config frame rate) | Missing → default skin image | Max size 308x308 (hitbox); expands briefly when collecting a slider tick | DOC:OSU (§3.4); REF:§5 |
| `sliderb.png` | All | Yes — **`sliderb{n}.png` (no hyphen)** | n/d | Yes | Multiplicative | Centre | 118x118 | `SliderBallFlip` (default 1), `AllowSliderBallTint` (default 0), `[Colours]` `SliderBall`; excepted from `AnimationFramerate` (wiki); REF: empty-separator frames, per-frame delay `max(0.15/velocity·16.67ms, 16.67ms)` | Missing → default skin ball; **if skinned, `sliderb-nd.png`/`sliderb-spec.png` are ignored** | Tinted by combo colour (if tint enabled); flips upon hitting the reverse arrow by default | DOC:OSU (§3.4); DOC:INI (§2.2); REF:§5, §9.1 (`LegacySliderBall.cs`) |
| `sliderb-nd.png` | All | No | n/d | Yes* (only if the player skin has no `sliderb.png`) | Multiplicative | Centre | 118x118 | `AllowSliderBallTint` | **Ignored if `sliderb.png` is skinned**; beatmap-skinnable only if the player skin has no `sliderb.png` | Tinted black; background layer of the default slider ball | DOC:OSU (§3.4); REF:§9.1 |
| `sliderb-spec.png` | All | No | n/d | Yes* (only if the player skin has no `sliderb.png`) | Additive | Centre | 118x118 | — | **Ignored if `sliderb.png` is skinned**; beatmap-skinnable only if the player skin has no `sliderb.png` | Top layer of the ball; static position (does not flip nor rotate) | DOC:OSU (§3.4); REF:§9.1 |
| `sliderpoint10.png` | 1.0 | No | n/d | Yes* (if the player skin uses v1.0) | Normal | Centre | 50x30 | Version gate `< 2.0` (REF) | **Version-gated absence:** not looked up on v2.0+ (REF:§2 `getSliderPointTexture`); missing on v1.0 → default skin image | Shown when the player collects a slider tick; should say "10". CON: stable used `sliderpoint10` for ticks, lazer maps it to SliderTailHit (REF:§10.3) — §9 C-9 | DOC:OSU (§3.4); REF:§2, §9.1; CON |
| `sliderpoint30.png` | 1.0 | No | n/d | Yes* (if the player skin uses v1.0) | Normal | Centre | 50x30 | Version gate `< 2.0` (REF) | **Version-gated absence** on v2.0+ (REF); missing on v1.0 → default skin image | Shown when the player starts a slider and/or hits the reverse arrow; should say "30". CON: lazer maps it to LargeTickHit (REF:§10.3) — §9 C-9 | DOC:OSU (§3.4); REF:§2, §9.1; CON |
| `sliderscorepoint.png` | All | No — static only (REF: requested `animatable: false`) | n/d | Yes | Normal | Centre | 16x16 | — | Missing → default skin image | The slider tick; not rendered if overlapping the slider start or end; also used in osu!taiko | DOC:OSU (§3.4); REF:§5 (`OsuLegacySkinTransformer.cs`, SliderScorePoint case) |

**Spinner (13).** Wiki notice: **you cannot mix the old and new spinner styles** (DOC:OSU §3.5).
Lazer reference style selection: old family chosen when `spinner-background` exists; new family
chosen when `spinner-top` exists and no background (REF:§9.1 `LegacyOldStyleSpinner` /
`LegacyNewStyleSpinner`).

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `spinner-approachcircle.png` | All | No | n/d | Yes | Normal | Centre | 384x384 | — | Missing → default skin image; usage **forced** when `spinner-circle.png` or `spinner-top.png` is skinned | Positioned ~397px vertically; shrinks over time like `approachcircle.png`; also used for osu!taiko | DOC:OSU (§3.5) |
| `spinner-rpm.png` | All | No | n/d | Yes | Normal | TopLeft | 280x56 | — | Missing → default skin image | "Revolutions Per Minute" display; positioned 139px left of screen middle at 712px height — (373,712) at 1024x768; (544,712) at 1366x768 | DOC:OSU (§3.5) |
| `spinner-clear.png` | All | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Positioned ~230px vertically; appears when the player has fulfilled the spinner | DOC:OSU (§3.5) |
| `spinner-spin.png` | All | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Positioned ~582px vertically; appears at the start of a spinner | DOC:OSU (§3.5) |
| `spinner-background.png` (old style) | All | No | n/d | Yes | Multiplicative | Centre | 1024x702 | `[Colours]` `SpinnerBackground` (default 100,100,100) | Missing → default skin image; **presence forces the old spinner style on v2.0+** | osu! watches for this element; suggested size helps alignment with `spinner-metre.png`; tinted grey by default | DOC:OSU (§3.5); DOC:INI (§2.3); REF:§9.1 |
| `spinner-circle.png` (old style) | All | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Positioned ~397px vertically; the rotating part; also used for osu!taiko (skinnable for taiko even with the new style) | DOC:OSU (§3.5) |
| `spinner-metre.png` (old style) | All | No | n/d | Yes | Normal | TopLeft | 1024x692 | `SpinnerNoBlink` (default 0) | Missing → default skin image | Progression bars; positioned 46px from top, 512px left of middle axis — (0,46) at 1024x768, (171,46) at 1366x768; highest bar blinks when bonus points are awarded (disable with `SpinnerNoBlink` = `1`) | DOC:OSU (§3.5); DOC:INI (§2.2); REF:§3 (`LegacyOldStyleSpinner.cs`) |
| `spinner-osu.png` (old style) | 1.0 | No | n/d | Yes* (if the player skin uses v1.0) | Normal | Centre | - | Version gate | **Version-gated absence** on v2.0+ | Appears after the spinner fades out | DOC:OSU (§3.5) |
| `spinner-glow.png` (new style) | 2.0+ | No | n/d | Yes | Additive | Centre | - | — | Missing → default skin image; new style requires `spinner-top.png` and no `spinner-background.png` (REF) | Positioned ~397px vertically; tinted cyan, blinks white when bonus points are awarded; lowest layer | DOC:OSU (§3.5); REF:§9.1 |
| `spinner-bottom.png` (new style) | 2.0+ | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Positioned ~397px vertically; rotates the slowest; second lowest layer | DOC:OSU (§3.5) |
| `spinner-top.png` (new style) | 2.0+ | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image; **presence (without `spinner-background.png`) selects the new style** (REF) | Positioned ~397px vertically; rotates second fastest; middle layer | DOC:OSU (§3.5); REF:§9.1 |
| `spinner-middle2.png` (new style) | 2.0+ | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Positioned ~397px vertically; rotates the fastest; second highest layer | DOC:OSU (§3.5) |
| `spinner-middle.png` (new style) | 2.0+ | No | n/d | Yes | Multiplicative | Centre | - | — | Missing → default skin image | Positioned ~397px vertically; tinted red over time (time indicator); highest layer | DOC:OSU (§3.5) |

**Particles (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `particle50.png` | All | No | n/d | Yes | Normal | Centre | 7x7 | — | **`hit50.png` must be skinned** for particles to appear; deleting the file (no transparent image needed) removes particles (DOC:FAQ §9.8); missing → no particle effect | Presence selects the new-style judgement piece over the old-style one (REF); used with `hit50.png` | DOC:OSU (§3.6); DOC:FAQ (§9.8); REF:§9.1 (`LegacySkin.cs`, `GetDrawableComponent`) |
| `particle100.png` | All | No | n/d | Yes | Normal | Centre | 7x7 | — | **`hit100.png` must be skinned**; delete to remove | Used for `hit100.png` and `hit100k.png` | DOC:OSU (§3.6); REF:§9.1 |
| `particle300.png` | All | No | n/d | Yes | Normal | Centre | 7x7 | — | **`hit300.png` must be skinned**; delete to remove | Used for `hit300`, `hit300g`, and `hit300k` | DOC:OSU (§3.6); REF:§9.1 |

**Slider miss indicators — Lazer only, no effect in osu!stable (2):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `sliderendmiss.png` | All | Yes | n/d | Yes | Normal | Centre | 16x16 | — | **LAZER ONLY — no effect in osu!stable**; missing → default lazer texture | Displays when missing a slider end (slider tail) | DOC:OSU (§3.7, marked lazer-only); REF:§5, §9.1 |
| `slidertickmiss.png` | All | Yes | n/d | Yes | Normal | Centre | 16x16 | — | **LAZER ONLY — no effect in osu!stable**; missing → default lazer texture | Displays when missing a slider tick | DOC:OSU (§3.7, marked lazer-only); REF:§5, §9.1 |

### 4.2 osu!taiko — 32 elements (source: `wiki/Skinning/osu!taiko/en.md`)

Page-level rule: playfield parts can be overridden via a `taiko` folder inside the skin folder,
explicitly enabled in Options ("Use Taiko skin for Taiko mode"); otherwise default skin elements
are used (DOC:TAI; DOC:FAQ §9.1). Lazer legacy detection: `taikohitcircle` or `taiko-bar-left`
present (REF:§9.2 `TaikoLegacySkinTransformer`).

**Pippidon (4)** — frame naming has **no hyphen** before the frame number (DOC:TAI §4.1):

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `pippidonclear.png` | All | Yes — `pippidonclear{n}.png` | n/d | Yes | Normal | BottomLeft | - | Excepted from `AnimationFramerate` (BPM-dependent rate) | Missing → default skin image | Up to 7 frames (0–6); recommended to animate all 7 (otherwise the last frame persists for missing frames); frame order `0 1 2 3 4 5 6 5 6 5 4 3 2 1 0`; plays once on combo milestone, then returns to idle or kiai state | DOC:TAI (§4.1); DOC:INI (§2.2) |
| `pippidonfail.png` | All | Yes — `pippidonfail{n}.png` | n/d | Yes | Normal | BottomLeft | - | BPM-dependent rate | Missing → default skin image | Plays when the player misses a note or lacks health during a break; **overrides `pippidonkiai`** if a note is missed during kiai time | DOC:TAI (§4.1) |
| `pippidonidle.png` | All | Yes — `pippidonidle{n}.png` | n/d | Yes | Normal | BottomLeft | - | BPM-dependent rate | Missing → default skin image | Plays when doing nothing (breaks, waiting for next note) | DOC:TAI (§4.1) |
| `pippidonkiai.png` | All | Yes — `pippidonkiai{n}.png` | n/d | Yes | Normal | BottomLeft | - | BPM-dependent rate | Missing → default skin image | Plays during kiai time; overridden by `pippidonfail.png` on a miss during kiai | DOC:TAI (§4.1) |

**Hit bursts (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `taiko-hit0.png` | All | Yes — `taiko-hit0-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | If animated, the default effect from static images is not disabled; REF: explosions animatable, non-looping; if explosion sprites exist, normal judgements are hidden and the default kiai explosion is suppressed | DOC:TAI (§4.2); REF:§9.2 (`TaikoLegacySkinTransformer.cs` `getHitName`; `LegacyHitExplosion.cs`) |
| `taiko-hit100.png` | All | Yes — `taiko-hit100-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Same notes as `taiko-hit0.png` | DOC:TAI (§4.2); REF:§9.2 |
| `taiko-hit100k.png` | All | Yes — `taiko-hit100k-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Same notes; strong ("k") variant. CON: lazer shows the strong explosion without stable's frame-perfect hit requirement (REF:§10.4) — §9 C-10 | DOC:TAI (§4.2); REF:§9.2; CON |
| `taiko-hit300.png` | All | Yes — `taiko-hit300-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Same notes as `taiko-hit0.png` | DOC:TAI (§4.2); REF:§9.2 |
| `taiko-hit300k.png` | All | Yes — `taiko-hit300k-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Same notes; strong variant (CON as `taiko-hit100k.png`) | DOC:TAI (§4.2); REF:§9.2; CON |
| `taiko-hit300g.png` | All | No (can be animated `taiko-hit300g-{n}.png`, but **only the zeroth frame is used**) | n/d | **No** | Normal | Centre | - | — | Missing → default skin image | Only used on the ranking screen (instead of `taiko-hit300k.png`) | DOC:TAI (§4.2) |

**Notes (7):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `taikobigcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 118x118 | — | Missing → default skin image; REF: big circle **falls back to the normal circle piece** (`LegacyCirclePiece.cs`) | Finisher/big notes; upscaled automatically; also used on the hit position; tinted red "Don" (235,69,44), blue "Katu" (68,141,171), yellow drumroll start (252,83,6); REF: grayscaled at load time (`LegacyTextureLoaderStore.grayscale_sprites`) | DOC:TAI (§4.3); REF:§4.2, §9.2 |
| `taikobigcircleoverlay.png` | All | Yes — `taikobigcircleoverlay-{n}.png` | n/d | Yes | Normal | Centre | 118x118 | — | Missing → default skin image | 2 frames only (0 and 1); speed depends on BPM; animation starts at combo 50, speeds up at combo 150; upscaled automatically; REF: foreground animated but frame-driven by combo ≥ 50 / ≥ 150 and beat phase (`LegacyCirclePiece.cs` `animateForegroundLayer`) | DOC:TAI (§4.3); REF:§5, §9.2 |
| `taikohitcircle.png` | All | No | n/d | Yes | Multiplicative | Centre | 118x118 | — | Missing → default skin image; REF: presence is a legacy-detection gate | Tinted red "Don" (235,69,44), blue "Katu" (68,141,171), yellow drumroll start (252,83,6); REF: grayscaled at load; centre hits default (235,69,44), rim hits (67,142,172) (`LegacyHit.cs`) | DOC:TAI (§4.3); REF:§4.2, §9.2 |
| `taikohitcircleoverlay.png` | All | Yes — `taikohitcircleoverlay-{n}.png` | n/d | Yes | Normal | Centre | 118x118 | — | Missing → default skin image | 2 frames only (0 and 1); BPM-dependent speed; starts at 50 combo, speeds up at 150 combo; REF: grayscaled at load | DOC:TAI (§4.3); REF:§4.2, §9.2 |
| `approachcircle.png` | All | No | n/d | Yes | Normal | Centre | 126x126 | — | Missing → default skin image | Used on the hit position as a border; also used in osu! (there: Multiplicative blend) | DOC:TAI (§4.3); DOC:OSU (§3.3) |
| `taiko-glow.png` | All | No | n/d | No* (suspected bug — CON §9) | Multiplicative | Centre | - | — | Missing → default skin image | Tinted yellow; behind the hit position during kiai time; expands when notes are hit | DOC:TAI (§4.3); CON |
| `lighting.png` | All | No | n/d | Yes | Additive | Centre | - | Can be disabled in Options | Missing → default skin image; no need to skin for osu!taiko | Tinted orange-red; only visible with a transparent taiko bar; pulsates behind the scrolling bar on the hit position during kiai time | DOC:TAI (§4.3); DOC:OSU (§3.3) |

**Playfield, upper half (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `taiko-slider.png` | All | No | **Yes** (seamless loop, right → left) | Yes* (suspected bug — CON §9) | Normal | TopLeft | 776x162 | — | Missing → default skin image | Scrolls in a seamless loop right to left; **disabled if the beatmap has a storyboard**; upscaled 1.4x in-game; REF: `LegacyTaikoScroller.cs` | DOC:TAI (§4.4); REF:§9.2; CON |
| `taiko-slider-fail.png` | All | No | **Yes** (seamless loop, right → left) | **No** | Normal | TopLeft | 776x162 | — | Missing → default skin image | Appears when the player misses a note or health is below 50% during a break; seamless right-to-left loop; disabled with a storyboard; upscaled 1.4x | DOC:TAI (§4.4); REF:§9.2 |
| `taiko-flower-group.png` | All | No (set via `taiko-flower-group-{n}.png`) | n/d | Yes | Normal | Bottom | - | — | Missing → default skin image; one image of the set appears at a combo milestone | Like combobursts; expands and fades in from behind pippidon when it changes to clear state | DOC:TAI (§4.4) |

**Playfield, lower half (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `taiko-bar-left.png` | All | No | n/d | No* (suspected bug — CON §9) | Normal | TopLeft | 181x200 | — | Missing → default skin image; REF: presence is a legacy-detection gate (`TaikoLegacySkinTransformer`) | Positioned at (0,216); where the drum goes | DOC:TAI (§4.5); REF:§9.2; CON |
| `taiko-drum-inner.png` | v1–v2.0 / v2.1+ | No | n/d | No* (suspected bug — CON §9) | Normal | TopLeft | v1–v2.0: max width 56px; v2.1+: 90x200 | Version gate `>= 2.1` (REF: `LegacyInputDrum.cs` `load`) | Missing → default skin image | Press flash; position varies by version: v1–v2.0 (29,266) ((86,266) mirrored); v2.1+ (0,216) ((90,216) mirrored) | DOC:TAI (§4.5); REF:§2, §9.2; CON |
| `taiko-drum-outer.png` | v1–v2.0 / v2.1+ | No | n/d | No* (suspected bug — CON §9) | Normal | TopLeft | v1–v2.0: max width 72px; v2.1+: 90x200 | Version gate `>= 2.1` (REF) | Missing → default skin image | Position: v1–v2.0 (85,253) ((13,253) mirrored); v2.1+ (90,216) ((0,216) mirrored) | DOC:TAI (§4.5); REF:§2; CON |
| `taiko-bar-right.png` | v1.0–v2.0 / v2.1+ | No | n/d | No* (suspected bug — CON §9) | Normal | TopLeft | v1.0–v2.0: 843x200; v2.1+: 1024x200 | Version gate `>= 2.1` (REF) | Missing → default skin image | Stretched to fit screen width; normal state of the scrolling bar; position: v1.0–v2.0 (181,216); v2.1+ (0,216); REF: grayscaled at load time | DOC:TAI (§4.5); REF:§2, §4.2, §9.2; CON |
| `taiko-bar-right-glow.png` | v1.0–v2.0 / v2.1+ | No | n/d | No* (suspected bug — CON §9) | Normal | TopLeft | v1.0–v2.0: 843x200; v2.1+: 1024x200 | Version gate `>= 2.1` (REF) | Missing → default skin image | Stretched to fit screen width; kiai state of the scrolling bar; overlays `taiko-bar-right`; same positions as `taiko-bar-right.png` | DOC:TAI (§4.5); REF:§9.2; CON |
| `taiko-barline.png` | All | No | n/d | **No** | Normal | Centre | 4x175 | — | Missing → default skin image | Displayed on the playfield at the start of each measure (unless omitted by a timing point); documented in an infobox-style `####` block rather than a standard table; REF: `LegacyBarLine.cs` | DOC:TAI (§4.5); REF:§9.2 |

**Drumrolls (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `taiko-roll-middle.png` | All | No | n/d | Yes | Multiplicative | TopLeft | 1x128 | — | Missing → default skin image; REF: presence is the gate for roll head and body (`LegacyDrumRoll.cs`) | SD image width must be exactly 1px; the track of the roll where `sliderscorepoint.png` are placed; tinting shifts from yellow to red | DOC:TAI (§4.6); REF:§9.2 |
| `taiko-roll-end.png` | All | No | n/d | Yes | Multiplicative | TopLeft | 64x128 | — | Missing → default skin image | End part of a roll; tinting shifts from yellow to red; REF: ClampToEdge wrapping | DOC:TAI (§4.6); REF:§9.2 |
| `sliderscorepoint.png` | All | No (static only, REF) | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Also used in osu!; these are the ticks of the roll; REF: taiko `DrumRollTick` uses the same static-only lookup | DOC:TAI (§4.6); DOC:OSU (§3.4); REF:§5, §9.2 |

**Shaker / spinner (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `spinner-warning.png` | All | No | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Indicator for the spinner; REF: used by the swell (`LegacySwell.cs`) | DOC:TAI (§4.7); REF:§9.2 |
| `spinner-circle.png` | All | No | n/d | No* (suspected bug — CON §9) | Normal | Centre | - | — | Missing → default skin image; REF: presence is the swell gate | Also used in osu!; rotates anti-clockwise for each hit in the spinner | DOC:TAI (§4.7); DOC:OSU (§3.5); REF:§9.2; CON |
| `spinner-approachcircle.png` | All | No | n/d | No* (suspected bug — CON §9) | Normal | Centre | - | — | Missing → default skin image | Also used in osu!; duration indicator of the spinner; shrinks over time | DOC:TAI (§4.7); DOC:OSU (§3.5); CON |

### 4.3 osu!catch — 18 elements (source: `wiki/Skinning/osu!catch/en.md`)

Lazer reference legacy detection: `fruit-pear` present (REF:§9.3 `CatchLegacySkinTransformer`).
Catcher style gates: old style (`fruit-ryuuta`) only when version < 2.3; new style
(`fruit-catcher-idle` + per-state animations) otherwise (REF:§2, §9.3 `LegacyCatcherOld.cs` /
`LegacyCatcherNew.cs`; DOC:INI §2.1 v2.3 changelog).

**Catcher (4):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `fruit-catcher-idle.png` | 2.3+ | Yes — `fruit-catcher-idle-{n}.png` | n/d | Yes | Normal | Top | min width 302px | — | Missing → default skin image; new-style catcher requires this sprite (REF) | Catcher state when doing nothing or catching objects; should face right; first 16 pixels at the top should be transparent; width should cover two fruits at Circle Size 0; REF: animatable, looping, config frame rate (`LegacyCatcherNew.cs`) | DOC:CAT (§5.1); REF:§5, §9.3 |
| `fruit-catcher-fail.png` | 2.3+ | Yes — `fruit-catcher-fail-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | "Missed" catcher state; **overrides `fruit-catcher-kiai.png`** if a fruit or drop/droplet is missed during kiai time; should face right | DOC:CAT (§5.1); REF:§9.3 |
| `fruit-catcher-kiai.png` | 2.3+ | Yes — `fruit-catcher-kiai-{n}.png` | n/d | Yes | Normal | Centre | - | — | Missing → default skin image | Catcher state during kiai time; overridden by `fruit-catcher-fail.png` on a miss during kiai; should face right | DOC:CAT (§5.1); REF:§9.3 |
| `fruit-ryuuta.png` | 2.2− | Yes — `fruit-ryuuta-{n}.png` | n/d | Yes* (if the player skin uses v2.2−) | Normal | Centre | - | Version gate `< 2.3` (REF) | **Version-gated absence:** no longer works from v2.3 forward (DOC:INI §2.1); on v2.3+ the new-style catcher is used | Old-style catcher; should face right; REF: old style may be used only when version < 2.3 (`CatchLegacySkinTransformer.cs` `GetDrawableComponent`, Catcher case) | DOC:CAT (§5.1); DOC:INI (§2.1); REF:§2, §9.3 |

**Comboburst (1):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `comboburst-fruits.png` | 2.3+ | No (set via `comboburst-fruits-{n}.png`) | n/d | Yes | Normal | BottomLeft | max height 768px | Can be disabled in Options | Missing → default skin image; **on v2.2−, `comboburst.png` is used instead** (osu!catch-specific since v2.3) | One image of the set appears at a combo milestone; should face right | DOC:CAT (§5.2); DOC:INI (§2.1) |

**Fruits (13):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `lighting.png` | All | No | n/d | Yes | Additive | Centre | 100x100 | Can be disabled in Options; tinted by the fruit's combo colour | Missing → default skin image | Pulsates on the catch line at the fruit's landing location during kiai time; also used in osu! and osu!taiko | DOC:CAT (§5.3); DOC:OSU (§3.3) |
| `fruit-pear.png` | All | No | n/d | Yes | Multiplicative | Centre | 128x128 | `[Colours]` combo colours (tint); `[CatchTheBeat]` `HyperDashFruit`/`HyperDash` (hyperdash outline colour) | Missing → default skin image | Shown first; used for the hyperdash outline; tinted by combo colour; REF: max size 160x160 (`LegacyFruitPiece.cs`) | DOC:CAT (§5.3); REF:§9.3 |
| `fruit-pear-overlay.png` | All | No | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | Shown first; overlays `fruit-pear.png`; overlays are not tinted (DOC:FAQ §9.3) | DOC:CAT (§5.3); DOC:FAQ (§9.3) |
| `fruit-grapes.png` | All | No | n/d | Yes | Multiplicative | Centre | 128x128 | combo colour tint; hyperdash colours | Missing → default skin image | Shown second; hyperdash outline; tinted by combo colour | DOC:CAT (§5.3); REF:§9.3 |
| `fruit-grapes-overlay.png` | All | No | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | Shown second; overlays `fruit-grapes.png` | DOC:CAT (§5.3) |
| `fruit-apple.png` | All | No | n/d | Yes | Multiplicative | Centre | 128x128 | combo colour tint; hyperdash colours | Missing → default skin image | Shown third; hyperdash outline; tinted by combo colour. CON: pineapple visuals use `fruit-apple` (name mismatch, REF:§10.11) — §9 C-11 | DOC:CAT (§5.3); REF:§9.3; CON |
| `fruit-apple-overlay.png` | All | No | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | Shown third; overlays `fruit-apple.png` | DOC:CAT (§5.3) |
| `fruit-orange.png` | All | No (can be animated `fruit-orange-{n}.png`, **zeroth frame only**) | n/d | Yes | Multiplicative | Centre | 128x128 | combo colour tint; hyperdash colours | Missing → default skin image | Shown fourth (last); hyperdash outline; tinted by combo colour; on the ranking screen: tinted orange for collected fruit, light grey for missed fruit. CON: raspberry visuals use `fruit-orange` (REF:§10.11) — §9 C-11 | DOC:CAT (§5.3); REF:§9.3; CON |
| `fruit-orange-overlay.png` | All | No (animatable `fruit-orange-overlay-{n}.png`, zeroth frame only) | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | Shown fourth (last); overlays `fruit-orange.png` | DOC:CAT (§5.3) |
| `fruit-bananas.png` | All | No | n/d | Yes | Multiplicative | Centre | 128x128 | combo colour tint | Missing → default skin image | Tinted yellow; shown during a "spinner"; used for the hyperdash outline; REF: hyper-fruit (`LegacyBananaPiece.cs`) | DOC:CAT (§5.3); REF:§9.3 |
| `fruit-bananas-overlay.png` | All | No | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | Shown during a spinner; overlays `fruit-bananas.png` | DOC:CAT (§5.3) |
| `fruit-drop.png` | All | No (can be animated `fruit-drop-{n}.png`, zeroth frame only) | n/d | Yes | Multiplicative | Centre | 128x128 | combo colour tint | Missing → default skin image | Shown during a "slider"; tinted by combo colour; REF: droplets (`LegacyDropletPiece.cs`) | DOC:CAT (§5.3); REF:§9.3 |
| `fruit-drop-overlay.png` | All | No | n/d | Yes | Normal | Centre | 128x128 | — | Missing → default skin image | **Not used in the ranking screen**; shown during a "slider"; overlays `fruit-drop.png` | DOC:CAT (§5.3) |

Catch-specific reference notes (REF:§9.3): hit explosions use the **default classic skin's**
`scoreboard-explosion-1`/`scoreboard-explosion-2` textures (names intentionally swapped), not
user-skin textures (CON §9 C-12); the combo counter is provided only when the skin has a combo
font (`HasFont(LegacyFont.Combo)`); hyper-dash sprite is additive at 1.2x scale, alpha 0.7,
coloured by `HyperDashFruit` → `HyperDash` → default (`LegacyCatchHitObjectPiece.cs`).

### 4.4 osu!mania — 33 elements (source: `wiki/Skinning/osu!mania/en.md`)

Page-level rule: since v2.5+, skinners can fully customise osu!mania notes and stage via
`skin.ini`; the elements below are what osu! recognises **without** further skin.ini
customisation (DOC:MAN). Lazer reference: legacy mania components are provided only when the skin
reports a `Version` config **and** a key image animation exists for column 0 (config `KeyImage`
or default `mania-key1`) (REF:§8.3 `ManiaLegacySkinTransformer.cs` ctor); beatmap-local skins
cannot provide mania config (REF:§4.3 `LegacyBeatmapSkin.AllowManiaConfigLookups => false`); if
no `[Mania]` config exists for the beatmap's column count, an empty default config is synthesised
on demand (REF:§8.2 `lookupForMania`).

**Hit bursts (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-hit0.png` | All | Yes — `mania-hit0-{n}.png` | Yes — wiki: fixed looped 60 FPS. **CON:** REF:§5/§8.3 plays mania judgements at an explicit 20 fps (`frameLength: 1000/20`, `ManiaLegacySkinTransformer.cs` `getResult`) — §9 C-13 | Yes | Normal | Centre | - | `[Mania]` `Hit0` (image path key) | Missing → default `mania-hit0`; **ranking screen uses the file in the root directory instead of the pathed element** (wiki note; DOC:FAQ §9.6 mania exception); REF fallback name `mania-hit0` mapped from Miss | REF maps judgements Perfect/Great/Good/Ok/Meh/Miss → `mania-hit300g/300/200/100/50/0` | DOC:MAN (§6.1); DOC:FAQ (§9.6); REF:§8.3; CON |
| `mania-hit50.png` | All | Yes — `mania-hit50-{n}.png` | same CON as above | Yes | Normal | Centre | - | `[Mania]` `Hit50` | Missing → default; root-directory rule on ranking screen | same shared notes | DOC:MAN (§6.1); REF:§8.3; CON |
| `mania-hit100.png` | All | Yes — `mania-hit100-{n}.png` | same CON | Yes | Normal | Centre | - | `[Mania]` `Hit100` | Missing → default; root-directory rule | same shared notes | DOC:MAN (§6.1); REF:§8.3; CON |
| `mania-hit200.png` | All | Yes — `mania-hit200-{n}.png` | same CON | Yes | Normal | Centre | - | `[Mania]` `Hit200` | Missing → default; root-directory rule | same shared notes | DOC:MAN (§6.1); REF:§8.3; CON |
| `mania-hit300.png` | All | Yes — `mania-hit300-{n}.png` | same CON | Yes | Normal | Centre | - | `[Mania]` `Hit300` | Missing → default; root-directory rule | same shared notes | DOC:MAN (§6.1); REF:§8.3; CON |
| `mania-hit300g.png` | All | Yes — `mania-hit300g-{n}.png` | same CON | Yes | Normal | Centre | - | `[Mania]` `Hit300g` | Missing → default; root-directory rule | same shared notes | DOC:MAN (§6.1); REF:§8.3; CON |

**Comboburst (1):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `comboburst-mania.png` | All (added v2.7) | No (set via `comboburst-mania-{n}.png`) | n/d | Yes | Normal | BottomLeft | max height 768px | `[Mania]` `ComboBurstStyle` (side: 0 Left / 1 Right / 2 Both-random); can be disabled in Options | Missing → default skin image; one image of the set appears at a combo milestone | osu!mania-specific; displayed on the right side of the stage (v2.7 changelog); combobursts are flipped on the right stage half; **all edges of this image set should not be clipped** | DOC:MAN (§6.2); DOC:INI (§2.1, §2.6) |

**Keys (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-key1.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#`, `ColumnWidth`, `KeysUnderNotes`, `KeyFlipWhenUpsideDown*` | Not beatmap-skinnable; missing → default `mania-key1`; REF fallback column index `"1"`/`"2"` alternating by distance to stage edge, `"S"` for the special column (`LegacyManiaColumnElement.FallbackColumnIndex`) | Idle state; stretched or compressed to fit the column width; REF: key area proxy moves below notes with `KeysUnderNotes` (`LegacyKeyArea.cs`) | DOC:MAN (§6.3); REF:§8.2, §8.3 |
| `mania-key1D.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#D`, flip keys | Missing → default `mania-key1D` | Pressed state; stretched/compressed to column width | DOC:MAN (§6.3); REF:§8.2 |
| `mania-key2.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#` | Missing → default `mania-key2` | Idle state; stretched/compressed | DOC:MAN (§6.3) |
| `mania-key2D.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#D` | Missing → default `mania-key2D` | Pressed state | DOC:MAN (§6.3) |
| `mania-keyS.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#` (special column) | Missing → default `mania-keyS` | Idle state (special column); stretched/compressed | DOC:MAN (§6.3); REF:§8.3 |
| `mania-keySD.png` | All | No | n/d | **No** | Normal | Bottom | 50x107 | `[Mania]` `KeyImage#D` | Missing → default `mania-keySD` | Pressed state (special column) | DOC:MAN (§6.3) |

**Notes, single (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-note1.png` | All | Yes — `mania-note1-{n}.png` | n/d | **No** | Normal | Bottom | - | `[Mania]` `NoteImage#`, `ColumnWidth`, `WidthForNoteHeightScale`, `NoteFlipWhenUpsideDown*` | Not beatmap-skinnable; missing → default `mania-note1` (REF fallback `mania-note{idx}`) | Scaled to fit individual columns; if column widths differ, the smallest is scaled correctly and others compressed to match its height; manually stretched/compressed via `WidthForNoteHeightScale`; REF: note/key/hold images animatable+looping with ClampToEdge wrapping (`LegacyNotePiece.cs`) | DOC:MAN (§6.4); REF:§5, §8.3 |
| `mania-note2.png` | All | Yes — `mania-note2-{n}.png` | n/d | **No** | Normal | Bottom | - | same | Missing → default `mania-note2` | same scaling notes | DOC:MAN (§6.4); REF:§8.3 |
| `mania-noteS.png` | All | Yes — `mania-noteS-{n}.png` | n/d | **No** | Normal | Bottom | - | same (special column) | Missing → default `mania-noteS` | same scaling notes (special column) | DOC:MAN (§6.4); REF:§8.3 |

**Long notes — head (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-note1H.png` | All | Yes — `mania-note1H-{n}.png` | n/d | **No** | Normal | Bottom | - | `[Mania]` `NoteImage#H`, `NoteFlipWhenUpsideDown#H`, `WidthForNoteHeightScale` | Missing → default `mania-note1H` | By default also the tail part; when used as tail it is flipped by default for v2.5+ (disable with `NoteFlipWhenUpsideDownT` = `0`); column scaling as above | DOC:MAN (§6.5); DOC:INI (§2.6) |
| `mania-note2H.png` | All | Yes — `mania-note2H-{n}.png` | n/d | **No** | Normal | Bottom | - | same | Missing → default `mania-note2H` | same notes | DOC:MAN (§6.5) |
| `mania-noteSH.png` | All | Yes — `mania-noteSH-{n}.png` | n/d | **No** | Normal | Bottom | - | same (special column) | Missing → default `mania-noteSH` | same notes (special column). Wiki quirk: heading written without `.png` (wiki-catalog §12.7) | DOC:MAN (§6.5); CON (heading typo) |

**Long notes — body (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-note1L.png` | All | Yes — `mania-note1L-{n}.png` (animation starts when the long note is pressed and stops if released) | n/d | **No** | Normal | Bottom | - | `[Mania]` `NoteImage#L`, `NoteBodyStyle`, `NoteBodyStyle#`, `WidthForNoteHeightScale` | Missing → default `mania-note1L` | `NoteBodyStyle` changes behaviour; REF: hold-note body uses `frameLength: 30` ms; wrap mode Stretch → ClampToEdge, all other styles → Repeat (`LegacyBodyPiece.cs` `load`) | DOC:MAN (§6.6); DOC:INI (§2.6); REF:§5, §8.3 |
| `mania-note2L.png` | All | Yes — `mania-note2L-{n}.png` | n/d | **No** | Normal | Bottom | - | same | Missing → default `mania-note2L` | same notes | DOC:MAN (§6.6); REF:§8.3 |
| `mania-noteSL.png` | All | Yes — `mania-noteSL-{n}.png` | n/d | **No** | Normal | Bottom | - | same (special column) | Missing → default `mania-noteSL` | same notes (special column) | DOC:MAN (§6.6) |

**Long notes — tail (3):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-note1T.png` | All | Yes — `mania-note1T-{n}.png` | n/d | **No** | Normal | Bottom | - | `[Mania]` `NoteImage#T`, `NoteFlipWhenUpsideDown#T`, `WidthForNoteHeightScale` | **By default the head notes are used instead** (wiki); REF: tail falls back head → note (`LegacyHoldNoteTailPiece.cs`) | Tail part of the hold note; flipped by default for skin versions 2.5+ (disable with `NoteFlipWhenUpsideDownT` = `0`); column scaling as above | DOC:MAN (§6.7); REF:§8.3 |
| `mania-note2T.png` | All | Yes — `mania-note2T-{n}.png` | n/d | **No** | Normal | Bottom | - | same | Missing → head fallback as above | same notes | DOC:MAN (§6.7) |
| `mania-noteST.png` | All | Yes — `mania-noteST-{n}.png` | n/d | **No** | Normal | Bottom | - | same (special column) | Missing → head fallback as above | same notes (special column) | DOC:MAN (§6.7) |

**Default key layout (note image family per column, by keycount)** — functional mapping table,
not additional elements (DOC:MAN §6.8; `1` = `mania-note1*` family, `2` = `mania-note2*` family,
`S` = `mania-noteS*` special-column family):

| Keycount | Col 1 | Col 2 | Col 3 | Col 4 | Col 5 | Col 6 | Col 7 | Col 8 | Col 9 |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| 1K | S | | | | | | | | |
| 2K | 1 | 1 | | | | | | | |
| 3K | 1 | S | 1 | | | | | | |
| 4K | 1 | 2 | 2 | 1 | | | | | |
| 5K | 1 | 2 | S | 2 | 1 | | | | |
| 6K | 1 | 2 | 1 | 1 | 2 | 1 | | | |
| 7K | 1 | 2 | 1 | S | 1 | 2 | 1 | | |
| 8K | 1 | 2 | 1 | 2 | 2 | 1 | 2 | 1 | |
| 9K | 1 | 2 | 1 | 2 | S | 2 | 1 | 2 | 1 |

**Stage (6):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `mania-stage-left.png` | All | No | n/d | **No** | Normal | BottomRight | max height 768px | `[Mania]` `StageLeft` | Not beatmap-skinnable; missing → default `mania-stage-left` (REF: `LegacyStageBackground.cs`) | Shown on the left side of the stage(s); stretched to fit stage height (allows shorter images) | DOC:MAN (§6.9); REF:§8.3 |
| `mania-stage-right.png` | All | No | n/d | **No** | Normal | BottomRight | max height 768px | `[Mania]` `StageRight` | Missing → default `mania-stage-right` | Shown on the right side; stretched to fit stage height | DOC:MAN (§6.9); REF:§8.3 |
| `mania-stage-bottom.png` | All | Yes — `mania-stage-bottom-{n}.png` | n/d | **No** | Normal | Bottom | - | `[Mania]` `StageBottom` | Missing → default `mania-stage-bottom` | 0.625x smaller than the stage width; shown on the bottom (or top if upside down); **not** stretched to fit stage width; should be skinned for a 480px playfield height; **overlays the entire stage, including notes**; REF: scaled 1.6 (`LegacyStageForeground.cs`) | DOC:MAN (§6.9); REF:§8.3 |
| `mania-stage-light.png` | All | Yes — `mania-stage-light-{n}.png` | n/d | **No** | Multiplicative | Bottom | max height 768px | `[Mania]` `StageLight`, `ColourLight#`, `LightPosition`, `LightFramePerSecond` | Missing → default `mania-stage-light` (REF: `LegacyColumnBackground.cs`) | Lighting for the columns when the key is pressed; placed underneath the notes; tinted white by default (change via `ColourLight`); positioning via `LightPosition`; REF: column light `frameLength: 1000 / LightFramePerSecond` | DOC:MAN (§6.9); DOC:INI (§2.6); REF:§5, §8.3 |
| `mania-stage-hint.png` | All | No | n/d | **No** | Normal | Centre | - | `[Mania]` `StageHint`, `HitPosition`, `JudgementLine` | Missing → default `mania-stage-hint` (REF: `LegacyHitTarget.cs`) | Graphical representation of the judgement line (drawn in the centre of the image); drawn for the entire stage width, not individual columns; stretched to fit stage width; `StageHint`/`LightingN`/`LightingL` are drawn at the `HitPosition` height | DOC:MAN (§6.9); DOC:INI (§2.6); REF:§8.3 |
| `mania-warningarrow.png` | All | No | n/d | **No** | Normal | Centre | - | `[Mania]` `WarningArrow` | Missing → default `mania-warningarrow` | Should point downwards; automatically flipped horizontally if the stage is upside down; always seen before the map starts, if there is enough time (appears three barlines before the map starts per the `WarningArrow` key notes) | DOC:MAN (§6.9); DOC:INI (§2.6) |

**Lighting (2):**

| Element | Versions | Animated + frame naming | Looped | BMS | Blend | Origin | SD size | Config dependencies | Fallback contract | Notes | Evidence |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `lightingL.png` | All | Yes — `lightingL-{n}.png` | n/d | **No** | Additive | Centre | - | `[Mania]` `LightingL`, `LightingLWidth`, `ColourLight#` | Not beatmap-skinnable; missing → default `lightingL` (REF: `LegacyBodyPiece.cs`) | Lighting for the long notes; flipped horizontally if the stage is upside down; positioned where the centre of the judgement line crosses the centre of a lane; REF: hold-note light `frameLength: max(1000/60, 170/frameCount)` | DOC:MAN (§6.10); DOC:INI (§2.6); REF:§5, §8.3 |
| `lightingN.png` | All | Yes — `lightingN-{n}.png` | n/d | **No** | Additive | Centre | - | `[Mania]` `LightingN`, `LightingNWidth` | Not beatmap-skinnable; missing → default `lightingN` (REF: `LegacyHitExplosion.cs`) | Lighting for the single notes (and tail notes); flipped horizontally if upside down; same positioning rule; REF: `ExplosionScale` forced to 1 for version < 2.5, otherwise width ÷ `DEFAULT_COLUMN_SIZE` (48) | DOC:MAN (§6.10); DOC:INI (§2.6); REF:§2, §8.2, §8.3 |

## 5. Shared/Interface catalog — 161 elements (source: `wiki/Skinning/Interface/en.md`)

Interface elements are used in multiple game modes or parts of the client's UI (DOC:IF).
Grouped by screen as on the source page; each group's preamble states the shared infobox values
(Versions / Animatable / Looped / BMS / Blend / Origin / SD size — all DOCUMENTED), and the rows
carry filename, screen/state applicability, config dependencies, fallback contract, a **Notes**
column with the documented format/blend/origin/size values, and evidence. (The mod-icon and
hit-burst groups fold their shared values into the preamble and omit the Notes column.)
Count: 3 + 3 + 5 + 32 + 1 + 9 + 5 + 7 + 2 + 6 + 6 + 15 + 16 + 9 + 14 + 16 + 12 = **161**
(see §1.3 for the Appendix B discrepancy).

### 5.1 Main menu (3)
Shared: Versions All; Animatable No; BMS **No** (DOC:IF §7.1).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `menu-background.jpg` | Main menu background; also used as the playfield if the beatmap has no background | osu!supporter required; seasonal background option affects visibility (`Always` overrides it; `Sometimes` overrides while in active use) | Missing → default client cycles a set of backgrounds; a skinned element overrides this for supporter users; drag-and-drop of an image onto the game **overwrites the skin's file** | **`.jpg` extension only** (rename `.png` to `.jpg`; transparent background becomes black); positioned centre, "cover" mode (fills width/height keeping aspect, cropping overflow); 1366x768; Normal; Centre | DOC:IF (§7.1); DOC:FAQ (§9.9) |
| `welcome_text.png` | Shown upon starting the client | osu!supporter required | Missing → default | Folds out and expands, then fades out; Normal; Centre; REF: name remapping `Intro/Welcome/welcome_text` → `welcome_text` | DOC:IF (§7.1); REF:§4.1 (`LegacySkin.cs`, `GetTexture`) |
| `menu-snow.png` | Main menu seasonal snow effect | Must be enabled in Options (may be forcibly enabled during Christmas) | **If not skinned, the current game mode's small icon is used instead** (`mode-*-small.png`, §5.17) | Additive; Centre; 32x32 | DOC:IF (§7.1) |

### 5.2 Button (3)
Shared: Versions All; Animatable No; BMS **No**; Blend Multiplicative; use the same height across
all three pieces; tinting varies by button state (DOC:IF §7.2).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `button-left.png` | Left cap of every skinnable button | Tinting varies by button state | Missing → default skin button; REF: `button-left`/`button-middle`/`button-right` are spliced horizontally into one nine-slice source, preferring `@2x` variants | Origin Top Right | DOC:IF (§7.2); REF:§4.2 (`LegacyTextureLoaderStore.cs`) |
| `button-middle.png` | Middle of every button; stretched to fit the needed width | same | Missing → default | Origin Top | DOC:IF (§7.2); REF:§4.2 |
| `button-right.png` | Right cap of every button | same | Missing → default | Origin Top Left | DOC:IF (§7.2); REF:§4.2 |

### 5.3 Cursor family (5)
Shared: Versions All; Animatable No; Blend Normal; Origin Centre; BMS **Yes** except
`cursor-ripple.png` (wiki: **unknown**) (DOC:IF §7.3).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `cursor.png` | The gameplay/menu cursor everywhere | `CursorCentre` (default 1 = centred; 0 = top-left corner), `CursorExpand` (default 1), `CursorRotate` (default 1) | Missing → default skin cursor | Rotates and expands on click by default (disable via the keys); REF: press expands to 1.3x, rotation one revolution per 10 s (`LegacyCursor.cs` `load`) | DOC:IF (§7.3); DOC:INI (§2.2); REF:§3, §9.1 |
| `cursormiddle.png` | Cursor middle sprite, drawn above `cursor.png` | — | Missing → no middle sprite; **presence enables a longer `cursortrail`** (use a transparent image if unwanted, DOC:FAQ §9.8); REF: disjoint-trail mode is decided by whether the provider of `cursor` lacks `cursormiddle` | Does not rotate nor expand | DOC:IF (§7.3); DOC:FAQ (§9.8); REF:§9.1 (`LegacyCursorTrail.cs`) |
| `cursor-smoke.png` | Shown when the player presses the smoke key (default bound to `C`) | — | Missing → default | REF: `LegacySmokeSegment` | DOC:IF (§7.3); REF:§9.1 |
| `cursortrail.png` | Cursor trail, underneath `cursor.png` | `CursorTrailRotate` (default 1) | Missing → default trail; longer trail if `cursormiddle.png` is present | Does not rotate by default (enable via key); REF: trail texture `ScaleAdjust ×= 1.6`; fade 150 ms (disjoint) vs 500 ms | DOC:IF (§7.3); DOC:INI (§2.2); REF:§9.1 |
| `cursor-ripple.png` | Shown when the player presses the Left-Click / Right-Click keys (defaults `Z`/`X`) | — | BMS **unknown** (the only element with this wiki value) — UNK §9 U-9; Additive blend | REF: animation frames `cursor-ripple-0..`; CON: stable scaled the ripple to 50% size / 20% opacity, lazer deliberately does **not** apply this (REF:§10.2) — §9 C-14 | DOC:IF (§7.3); REF:§9.1, §10.2; UNK; CON |

### 5.4 Mod icons (32)
Shared: Versions All; Animatable No; BMS **Yes**; Blend Normal; Origin Centre; suggested SD size
64x64; no config dependencies; missing → default icon (DOC:IF §7.4). Screen/state: mod selection
icons in song select and mod indicators on leaderboards/scores.

| Element | Screen/state applicability | Config dependencies | Fallback contract | Evidence |
|---|---|---|---|---|
| `selection-mod-autoplay.png` | Auto mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-cinema.png` | Click the Auto mod icon to see this icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-doubletime.png` | Double Time mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-easy.png` | Easy mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-fadein.png` | Fade In mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-flashlight.png` | Flashlight mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-halftime.png` | Half Time mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-hardrock.png` | Hard Rock mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-hidden.png` | Hidden mod icon; for osu!mania, click the Fade In mod icon to see this icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key1.png` | xK mod icon — osu!mania-specific; cycle through the xK mods to view | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key2.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key3.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key4.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key5.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key6.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key7.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key8.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-key9.png` | xK mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-keycoop.png` | Co-op mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-mirror.png` | Mirror mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-nightcore.png` | Click the Double Time mod icon to see this icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-nofail.png` | No Fail mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-perfect.png` | Click the Sudden Death mod icon to see this icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-random.png` | Random mod icon — osu!mania-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-relax.png` | Relax mod icon — osu!, osu!taiko, and osu!catch-specific mod | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-relax2.png` | Autopilot mod icon — osu!-specific; moves the cursor while the player just taps/clicks | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-scorev2.png` | Score V2 mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-spunout.png` | Spun Out mod icon — osu!-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-suddendeath.png` | Sudden Death mod icon | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-target.png` | Target Practice mod icon — available in the cuttingedge stream only; osu!-specific | — | Missing → default icon | DOC:IF (§7.4) |
| `selection-mod-freemodallowed.png` | **No in-game image**; does not show in mod selection or leaderboards; indicator for plays with certain mod combinations (not shown if only Score V2, Auto, Double Time, Nightcore, or Half Time alone is used; combinations including them with other mods do show it) | — | No image to fall back to | DOC:IF (§7.4) |
| `selection-mod-touchdevice.png` | **No in-game image**; does not show in mod selection; indicator for plays done using a touchscreen (client uses a background algorithm; too many cursor warps may apply it to a play) | — | No image to fall back to | DOC:IF (§7.4) |

### 5.5 Offset wizard (1)
Shared: Versions All; Animatable No; BMS **No** (DOC:IF §7.5).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `options-offset-tick.png` | Offset wizard tick marks | Tinting varies by tick state | Missing → default | Multiplicative; Centre | DOC:IF (§7.5) |

### 5.6 Playfield (9)
Shared: Versions All (DOC:IF §7.6).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `play-skip.png` | Skip-intro indicator during gameplay | — | Missing → default | Animatable `play-skip-{n}.png`; Multiplicative; Bottom Right; BMS Yes | DOC:IF (§7.6) |
| `play-unranked.png` | Shown when using mods that disable score submission | — | Missing → default | Multiplicative; Centre; BMS Yes | DOC:IF (§7.6) |
| `play-warningarrow.png` | Pause screen and end-of-break warning | Tinting varies by version: pause screen — all versions tinted blue; exiting breaks — v1.0 tinted white, v2.0+ tinted red | Missing → default; **deprecated in favour of `arrow-*.png` from v2.6** (DOC:INI §2.1); BMS No* (suspected bug — CON §9) | Multiplicative; Centre | DOC:IF (§7.6); DOC:INI (§2.1); CON |
| `arrow-pause.png` | Pause and fail screens | Not tinted | **If skinned, overrides `play-warningarrow.png`**; missing → `play-warningarrow.png`/default; BMS No* (suspected bug — CON §9); added v2.6 | Normal; Centre | DOC:IF (§7.6); DOC:INI (§2.1); CON |
| `arrow-warning.png` | End-of-break warning | Not tinted | **If skinned, overrides `play-warningarrow.png`**; missing → `play-warningarrow.png`/default; BMS No* (suspected bug — CON §9); added v2.6 | Normal; Centre | DOC:IF (§7.6); DOC:INI (§2.1); CON |
| `masking-border.png` | Shown when playing with 4:3 storyboards on widescreen (while beatmapping, disable "Widescreen support" in song setup for it to appear) | — | Missing → default | Normal; Right origin; max height 768px; stretched to fit the needed area; the right pillar is flipped horizontally; BMS **No** | DOC:IF (§7.6) |
| `multi-skipped.png` | Multi games: shown next to the player's score (on the sides) when the player votes to skip the beatmap intro | — | Missing → default | Normal; Bottom Right; 60x30; BMS Yes | DOC:IF (§7.6) |
| `section-fail.png` | Seen when the player has low HP (about < 50%) during a long enough break | — | Missing → default | Normal; Centre; BMS Yes | DOC:IF (§7.6) |
| `section-pass.png` | Seen when the player has high HP (about > 50%) during a long enough break | — | Missing → default | Normal; Centre; BMS Yes | DOC:IF (§7.6) |

### 5.7 Countdown (5)
Shared: BMS **Yes**; Blend Normal (DOC:IF §7.7). v1.0 used a segmented image build-up; v2.0+
uses a centred countdown sequence (DOC:INI §2.1).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `count1.png` | Countdown before play | — | Missing → default | Versions 1.0 / 2.0+; should say "1" or "3"; Origin Centre (both versions) | DOC:IF (§7.7); DOC:INI (§2.1) |
| `count2.png` | Countdown before play | — | Missing → default | Versions 1.0 / 2.0+; should say "2"; Origin v1.0: Right, v2.0+: Centre | DOC:IF (§7.7) |
| `count3.png` | Countdown before play | — | Missing → default | Versions 1.0 / 2.0+; should say "3" or "1"; Origin v1.0: Left, v2.0+: Centre | DOC:IF (§7.7) |
| `go.png` | Countdown final cue | — | Missing → default | Versions All; should say "Go!"; Origin Centre | DOC:IF (§7.7) |
| `ready.png` | Countdown initial cue | — | Missing → default | Versions All; should say "Are You Ready?" or "Ready?"; Origin Centre | DOC:IF (§7.7) |

### 5.8 Hit bursts (7)
Shared: Versions All; BMS **Yes**; Blend Normal; Origin Centre; SD size -; animation rate fixed
at **60 FPS**; if animated, the animation **does not loop** but the last frame persists until it
fades out; single-frame behaviour is not used (DOC:IF §7.8). REF: judgements animatable,
non-looping, 60 fps (`LegacySkin.cs` `getJudgementAnimation`, REF:§5). Ranking screen prefers the
static image over animated ones (DOC:FAQ §9.6).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Evidence |
|---|---|---|---|---|
| `hit0.png` | Miss judgement burst (gameplay + ranking screen) | None — fixed 60 FPS (`AnimationFramerate` does not apply, REF:§5) | Missing → default; frame sequence `hit0-{n}.png` | DOC:IF (§7.8); REF:§5 |
| `hit50.png` | 50 judgement burst | same | Missing → default; `hit50-{n}.png`. INF: transparent-frame suppression is documented only for the 300 family (`hit300-0`/`hit300g-0`/`hit300k-0`, DOC:FAQ §9.8); whether it applies to `hit50` is unverified | DOC:IF (§7.8); DOC:FAQ (§9.8); INF |
| `hit100.png` | 100 judgement burst | same | Missing → default; `hit100-{n}.png` | DOC:IF (§7.8) |
| `hit100k.png` | 100 (katu/geki) judgement burst | same | Missing → default; `hit100k-{n}.png` | DOC:IF (§7.8) |
| `hit300.png` | 300 judgement burst | same | Missing → default; **transparent `hit300-0.png` hides 300 scores** (DOC:FAQ §9.8) | DOC:IF (§7.8); DOC:FAQ (§9.8) |
| `hit300g.png` | 300 (geki) judgement burst | same | Missing → default; **transparent `hit300g-0.png` hides it** | DOC:IF (§7.8); DOC:FAQ (§9.8) |
| `hit300k.png` | 300 (katu) judgement burst | same | Missing → default; **transparent `hit300k-0.png` hides it**; **not shown on the ranking screen** | DOC:IF (§7.8); DOC:FAQ (§9.8) |

### 5.9 Input overlay (2)
Shared: Versions All; Animatable No; BMS **Yes**; used in osu! and osu!catch (DOC:IF §7.9).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `inputoverlay-background.png` | Input overlay background | Must be enabled in Options | Missing → default | Positioned at 320px height; origin Top Right on screen (the image itself is Top Left because it is rotated); rotated 90° clockwise and stretched 1.05x in-game; 193x55; Normal | DOC:IF (§7.9) |
| `inputoverlay-key.png` | Input overlay keys (K1/K2/M1/M2) | Toggleable in Options; `[Colours]` `InputOverlayText` (default 0,0,0) tints the numbers on the keys (osu! and osu!catch only) | Missing → default | Multiplicative; Centre; 43x46; positioning per key: 24px from screen border; K1/L at 350px height, K2/R at 398px, M1/D at 446px, M2 at 492px; shrinks briefly when pressed; tinting: white if not pressed, yellow if pressed on top half, purple if pressed on bottom half | DOC:IF (§7.9); DOC:INI (§2.3) |

### 5.10 Pause screen (6)
Shared: Versions All; Animatable No; Blend Normal (DOC:IF §7.10).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `pause-overlay.png` | Pause screen: playfield is dimmed and this overlays it | — | Missing → default | Does **not** stretch to fit; full image height 768px; smaller images get transparent borders, larger images are partially shown; may also be `.jpg` (`.png` preferred); Centre; 1366x768; BMS Yes | DOC:IF (§7.10) |
| `fail-background.png` | Fail screen: playfield is dimmed and this overlays it | — | Missing → default | **Stretches** to fit; may also be `.jpg` (`.png` preferred); Centre; 1366x768; BMS Yes | DOC:IF (§7.10) |
| `pause-back.png` | "Back to Menu" button — fail and pause screens | — | Missing → default | Positioned at 576px height; Centre; BMS Yes | DOC:IF (§7.10) |
| `pause-continue.png` | "Continue" button — pause screen | — | Missing → default | Positioned at 224px height; Centre; BMS Yes | DOC:IF (§7.10) |
| `pause-replay.png` | "Replay" button — ranking screen (after finishing a map or viewing a score) | — | Missing → default | Positioned at 672px height, **or 576px if `pause-retry.png` is not available**; Origin Right; BMS **No** | DOC:IF (§7.10) |
| `pause-retry.png` | "Retry" button — pause/fail screens **and** ranking screen | — | Missing → default; **overridden by `ranking-retry.png` if that is skinned** (§5.14) | Positioning varies: pause/fail screen — Centre at 400px height; ranking screen — Right at 576px height; BMS Yes | DOC:IF (§7.10) |

### 5.11 Scorebar (6)
Shared: Versions All; BMS **Yes** (DOC:IF §7.11).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `scorebar-bg.png` | Scorebar background (all modes) | — | Missing → default | Normal; Top Left; no size restrictions; in osu!mania: rotated 90° anti-clockwise, scaled to 0.7x, placed at bottom right of stage | DOC:IF (§7.11) |
| `scorebar-colour.png` | Scorebar fill / HP colour | — | Missing → default | Animatable `scorebar-colour-{n}.png`; blend **varies**: Multiplicative if `scorebar-marker.png` is used (tinted black over time near the critical zone, red in the critical zone), Normal otherwise; positioning (12,12) if a marker is used, else (5,16); Top Left; max height 120px; in osu!mania: rotated 90° anti-clockwise, 0.7x, bottom right of stage | DOC:IF (§7.11) |
| `scorebar-ki.png` | "Passing" zone marker | — | **Requires `scorebar-colour.png` to appear**; `scorebar-marker.png` has higher priority; missing → default | Normal; Centre; not used in osu!mania; Y-position 16, x at the end of the cropped `scorebar-colour.png` | DOC:IF (§7.11) |
| `scorebar-kidanger.png` | "Warning" zone marker | — | Same requirements as `scorebar-ki.png` | Normal; Centre; not used in osu!mania; Y 16 | DOC:IF (§7.11) |
| `scorebar-kidanger2.png` | "Critical" zone marker | — | Same requirements as `scorebar-ki.png` | Normal; Centre; not used in osu!mania; Y 16 | DOC:IF (§7.11) |
| `scorebar-marker.png` | Scorebar position marker | — | **If skinned, overrides `scorebar-ki.png`, `scorebar-kidanger.png`, `scorebar-kidanger2.png`**; missing → the ki family is used | Additive; Centre; fades out if the player reaches the critical zone; not used in osu!mania; Y 16, x at end of cropped `scorebar-colour.png` | DOC:IF (§7.11) |

### 5.12 Score numbers (15)
Shared: Versions All; Animatable No; BMS **Yes** (DOC:IF §7.12). Prefixes configurable via
`ScorePrefix`/`ComboPrefix` (both default `score`); overlaps via `ScoreOverlap`/`ComboOverlap`
(both default 0) (DOC:INI §2.4).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `score-0.png` | Score display digits; **by default also used for the combo numbers** | `ScorePrefix`, `ScoreOverlap`, `ComboPrefix`, `ComboOverlap` | Missing → default skin digit | Blend varies for combo counter use: in osu! and osu!catch additive for the expanding after images (in osu!catch the after images are additionally tinted with the fruit's combo colour); in osu!mania multiplicative | DOC:IF (§7.12); DOC:INI (§2.4) |
| `score-1.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-2.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-3.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-4.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-5.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-6.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-7.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-8.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-9.png` | same | same | Missing → default digit | same | DOC:IF (§7.12) |
| `score-comma.png` | Accuracy display separator; also used for combo numbers by default; usage depends on selected language | prefix/overlap keys as above | Missing → default | Normal; 5x14 | DOC:IF (§7.12) |
| `score-dot.png` | Accuracy display decimal separator; language-dependent; also combo numbers by default | same | Missing → default | Normal; 5x14 | DOC:IF (§7.12) |
| `score-percent.png` | Accuracy display percent sign | same | Missing → default | Normal; 12x14 | DOC:IF (§7.12) |
| `score-x.png` | Combo counter multiplier symbol — **osu! only** | `ComboPrefix`/`ComboOverlap` | Missing → default | Blend varies: additive for the expanding after images when used for the combo counter; 10x14 | DOC:IF (§7.12) |
| `score-pp.png` | Performance points display | — | **LAZER ONLY — no effect in osu!stable**; missing → default lazer glyph | Normal | DOC:IF (§7.12, marked lazer only) |

### 5.13 Ranking grades (16)
Large grades share: Versions All; Animatable No; BMS **No**; Blend Normal; Origin Centre; SD size
-; positioned 192px from the right screen border, at 272px height (v1.0) / 320px height (v2.0+)
(DOC:IF §7.13). Small grades share: Versions All; Animatable No; BMS **Yes**; Blend Normal;
SD size 34x40; origin varies by use — Break: Centre, Song Select panel: Left, User scores: Centre.

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `ranking-XH.png` | Large SS (silver) grade — ranking screen | — | Missing → default grade image | Large-grade shared values above | DOC:IF (§7.13) |
| `ranking-XH-small.png` | Small SS grade — break indicator, song select panel, user scores | — | Missing → default | Small-grade shared values above | DOC:IF (§7.13) |
| `ranking-X.png` | Large SS grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-X-small.png` | Small SS grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-SH.png` | Large S (silver) grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-SH-small.png` | Small S (silver) grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-S.png` | Large S grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-S-small.png` | Small S grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-A.png` | Large A grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-A-small.png` | Small A grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-B.png` | Large B grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-B-small.png` | Small B grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-C.png` | Large C grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-C-small.png` | Small C grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |
| `ranking-D.png` | Large D grade — ranking screen | — | Missing → default | Large-grade shared values | DOC:IF (§7.13) |
| `ranking-D-small.png` | Small D grade | — | Missing → default | Small-grade shared values | DOC:IF (§7.13) |

### 5.14 Ranking screen (9)
Shared: Versions All unless noted; Animatable No (zeroth-frame-only where noted); BMS **No**;
Blend Normal (DOC:IF §7.14). REF: version > 1 selects the "new layout" ranking positions
(`LegacySkin.cs` `GetDrawableComponent`, Results container; REF:§2).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `ranking-accuracy.png` | Ranking screen accuracy label | — | Missing → default | Can be animated (`ranking-accuracy-{n}.png`) but only the zeroth frame is used; Top Left; positioning v1.0 (291,500), v2.0+ (291,480) | DOC:IF (§7.14); REF:§2 |
| `ranking-graph.png` | Ranking screen score graph | — | Missing → default | Versions 1.0 / 2.0+; v1.0 min 308x156 at (256,576); v2.0+ min 308x148 at (256,608); the box itself is 301x141; first 7 pixels at top and left should be transparent (in v1 shifted down by 8px); Top Left | DOC:IF (§7.14) |
| `ranking-maxcombo.png` | Ranking screen max combo label | — | Missing → default | Zeroth frame only if animated (`ranking-maxcombo-{n}.png`); Top Left; v1.0 (8,500), v2.0+ (8,480) | DOC:IF (§7.14) |
| `ranking-panel.png` | Ranking screen panel background | — | Missing → default | Versions 1.0 / 2.0+; v1.0 max height 694px at (0,74); v2.0+ max height 666px at (0,102); Top Left | DOC:IF (§7.14) |
| `ranking-perfect.png` | "Perfect" (full combo) indicator on ranking screen | — | Missing → default | Zeroth frame only if animated; Centre; v1.0 (320,688), v2.0+ (416,688) | DOC:IF (§7.14) |
| `ranking-title.png` | Ranking screen title | — | Missing → default | Top Right; x-position 32px away from the right side | DOC:IF (§7.14) |
| `ranking-replay.png` | Ranking screen replay button | — | Missing → default | **Version-exclusive (v1.0)**; Right origin; 672px height, or 576px if retry is not available. CON: the v1.0 changelog calls both `ranking-replay.png` and `ranking-retry.png` "version exclusive", yet the Interface table lists `ranking-retry.png` as "All" (wiki-catalog §12.13) — §9 C-15 | DOC:IF (§7.14); DOC:INI (§2.1); CON |
| `ranking-retry.png` | Ranking screen retry button | — | Missing → default; **if skinned, overrides `pause-retry.png`** on the ranking screen | Right origin; positioned at 576px height; listed as All versions (see CON above) | DOC:IF (§7.14); CON |
| `ranking-winner.png` | Ranking screen winner indicator — **multi (multiplayer) only** | — | Missing → default | Top Left; 200x214 | DOC:IF (§7.14) |

### 5.15 Score entry (14)
Shared: Versions All; Animatable No; BMS **Yes**; Blend Multiplicative; digits 11x14 (DOC:IF
§7.15). Used for in-game leaderboards and the input overlay (for the input overlay, the initial
button labels are not skinnable). Tinting depends on use — Score: white; Combo: cyan; Input
overlay: `InputOverlayText` value from skin.ini, or black if not defined. Origin varies on use —
Score: Top Left; Combo: Top Right; Rank: Top Right; Input overlay: Top. REF: the ScoreEntry font
prefix is hardcoded `"scoreentry"` with overlap `1` — **not configurable**
(`LegacySkinExtensions.cs` `GetFontPrefix`/`GetFontOverlap`, REF:§3).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `scoreentry-0.png` | In-game leaderboard score digits; input overlay numbers | `[Colours]` `InputOverlayText` (input overlay tint); prefix/overlap NOT configurable (REF) | Missing → default digit | Multiplicative; 11x14; tinting/origin per shared notes | DOC:IF (§7.15); DOC:INI (§2.3); REF:§3 |
| `scoreentry-1.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-2.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-3.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-4.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-5.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-6.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-7.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-8.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-9.png` | same | same | Missing → default digit | same | DOC:IF (§7.15) |
| `scoreentry-comma.png` | In-game leaderboards; decimal separator (usage depends on language) | — | Missing → default | Multiplicative; 5x14; tinting Score white / Combo cyan; origin Score Top Left / Combo Top Right | DOC:IF (§7.15) |
| `scoreentry-dot.png` | In-game leaderboards; decimal separator (language-dependent) | — | Missing → default | Multiplicative; Top Left; 5x14; tinted white | DOC:IF (§7.15) |
| `scoreentry-percent.png` | In-game leaderboards; used in Multi games when the win condition is Accuracy | — | Missing → default | Multiplicative; Top Left; 12x14; tinted white | DOC:IF (§7.15) |
| `scoreentry-x.png` | In-game leaderboards; multiplier symbol | — | Missing → default | Multiplicative; Top Right; 10x14; tinted cyan | DOC:IF (§7.15) |

### 5.16 Song selection (16)
Shared: Versions All unless noted (DOC:IF §7.16).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `menu-back.png` | Back button in song select and elsewhere | — | The native back button is not skinnable; **if this element is skinned it overrides the new one everywhere except Options**; missing → native button | Animatable `menu-back-{n}.png`; Normal; Bottom Left; 200x214; BMS **No** | DOC:IF (§7.16) |
| `menu-button-background.png` | Background of: scoreboards in song selection, beatmap difficulty button in song selection, scoreboards on the left while playing, selected-beatmap button while waiting in a multiplayer room | Skin versions 2.2+ support thumbnails (enabled in Options): positioned 9px from the left image border, size 115x85; `[Colours]` `SongSelectActiveText` (default 0,0,0) / `SongSelectInactiveText` (default 255,255,255) tint panel text | Missing → default | Multiplicative; Bottom Left; min 690x85; tinting varies by button state; BMS Yes | DOC:IF (§7.16); DOC:INI (§2.1, §2.3) |
| `rank-forum.png` | Forum-thread indicator next to beatmaps/scores | — | Missing → default | Normal; Centre; 25x25; any pixels outside the 25x25 square are cut off; BMS **No** | DOC:IF (§7.16) |
| `selection-mode.png` | Game mode select button (song select bottom bar) | — | Missing → default | Versions 1.0 / 2.0+; v1.0: Top Left, 92x87, positioned 87px away from the bottom; v2.0+: Bottom Left, 92x90; Normal; BMS **No** | DOC:IF (§7.16); DOC:INI (§2.1) |
| `selection-mode-over.png` | Hover state of `selection-mode.png` | — | Missing → default | Same version-dependent geometry as `selection-mode.png` | DOC:IF (§7.16) |
| `selection-mods.png` | Mods button | — | Missing → default | Versions 1.0 / 2.0+; v1.0: 77x87; v2.0+: 77x90; v1.0: 87px from bottom; BMS **No** | DOC:IF (§7.16) |
| `selection-mods-over.png` | Hover state of `selection-mods.png` | — | Missing → default | Same geometry | DOC:IF (§7.16) |
| `selection-random.png` | Random button | — | Missing → default | Versions 1.0 / 2.0+; 77x87 / 77x90; BMS **No** | DOC:IF (§7.16) |
| `selection-random-over.png` | Hover state of `selection-random.png` | — | Missing → default | Same geometry | DOC:IF (§7.16) |
| `selection-options.png` | Options button | — | Missing → default | Versions 1.0 / 2.0+; 77x87 / 77x90; BMS **No** | DOC:IF (§7.16) |
| `selection-options-over.png` | Hover state of `selection-options.png` | — | Missing → default | Same geometry | DOC:IF (§7.16) |
| `selection-tab.png` | Song select tabs (4 to 5 displayed depending on window size) | — | Missing → default | Normal; Multiplicative; Top Left; 142x24; BMS Yes | DOC:IF (§7.16) |
| `songselect-bottom.png` | Song select bottom bar | — | Missing → default | Normal; Bottom Left; stretches to 100% of screen width; making it too tall prevents mouse clicks from interacting with elements below it; BMS **No** | DOC:IF (§7.16) |
| `songselect-top.png` | Song select top bar | — | Missing → default | Normal; Top Left; rightmost few pixels repeat from a certain point; repetitions are layered below the initial asset; starting point varies with the user's resolution; BMS **No** | DOC:IF (§7.16) |
| `star.png` | Difficulty star ratings in song selection | Tinting depends on the state of `menu-button-background.png` | Missing → default | Multiplicative; Centre; 50x50; v2.2+ scales down the last star if necessary; v2.1− crops the last star; BMS **No** | DOC:IF (§7.16); DOC:INI (§2.1) |
| `star2.png` | Song selection (stars flying right to left), cursor particles, kiai time, combobursts | `[Colours]` `StarBreakAdditive` (default 255,182,193) — colour added to `star2` during breaks | Missing → default | Additive; Centre; 24x24; BMS Yes; REF: also reachable via the `Menu/fountain-star` rename; `ScaleAdjust ×= 1.6` (`LegacyCursorParticles.cs`) | DOC:IF (§7.16); DOC:INI (§2.3); REF:§4.1, §3, §9.1 |

### 5.17 Mode select (12)
Shared: Versions All; Animatable No; BMS **No**; Origin Centre (DOC:IF §7.17).

| Element | Screen/state applicability | Config dependencies | Fallback contract | Notes (documented format/blend/origin/size) | Evidence |
|---|---|---|---|---|---|
| `mode-osu.png` | Flashes in the centre of song select with the song's BPM when osu! is selected | — | Missing → default | Additive; 256x256 | DOC:IF (§7.17) |
| `mode-taiko.png` | Same, for osu!taiko | — | Missing → default | Additive; 256x256 | DOC:IF (§7.17) |
| `mode-fruits.png` | Same, for osu!catch | — | Missing → default | Additive; 256x256 | DOC:IF (§7.17) |
| `mode-mania.png` | Same, for osu!mania | — | Missing → default | Additive; 256x256 | DOC:IF (§7.17) |
| `mode-osu-med.png` | Inside the game mode selection dropdown (click `selection-mode.png`) | — | Missing → default | Normal; 128x128 | DOC:IF (§7.17) |
| `mode-taiko-med.png` | Same dropdown usage | — | Missing → default | Normal; 128x128 | DOC:IF (§7.17) |
| `mode-fruits-med.png` | Same dropdown usage | — | Missing → default | Normal; 128x128 | DOC:IF (§7.17) |
| `mode-mania-med.png` | Same dropdown usage | — | Missing → default | Normal; 128x128 | DOC:IF (§7.17) |
| `mode-osu-small.png` | On top of `selection-mode.png`; visible when osu! is selected | — | Missing → default; **used as `menu-snow.png` fallback if `menu-snow.png` is not skinned** (§5.1) | Additive; 32x32 | DOC:IF (§7.17) |
| `mode-taiko-small.png` | Same, for osu!taiko; `menu-snow.png` fallback | — | Missing → default | Additive; 32x32 | DOC:IF (§7.17) |
| `mode-fruits-small.png` | Same, for osu!catch; `menu-snow.png` fallback | — | Missing → default | Additive; 32x32 | DOC:IF (§7.17) |
| `mode-mania-small.png` | Same, for osu!mania; `menu-snow.png` fallback | — | Missing → default | Additive; 32x32 | DOC:IF (§7.17) |

---

## 6. Sounds catalog — 107 concrete filenames + 3 templates (source: `wiki/Skinning/Sounds/en.md`)

Valid formats: `.wav`, `.mp3`, and/or `.ogg`, probed in the order **wav → mp3 → ogg**
(DOC:FAQ §9.4; REF:§6.1). Column notes: **Looped** is only marked where the wiki documents it
(UNK otherwise — wiki-catalog §12.10); **BMS** (beatmap-skinnable) is documented by the wiki only
for the gameplay sounds of §6.2 ("All gameplay sounds below are beatmap skinnable") — for
interface sounds and hitsounds the wiki page is silent, so those cells say `n/d` with the
REFERENCE beatmap-sample gate noted where applicable. Hitsounds should not have more than a 5 ms
delay unless they have a special purpose (DOC:SND §8.5).

### 6.1 Interface sounds (52 rows)

**Main menu (3):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `heartbeat.wav` | Cursor hovers over the osu! cookie in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `seeya.wav` | Closing the osu! client | n/d | n/d | Yes; osu!supporter required to modify; can be disabled by unchecking "osu! music theme" in Options | DOC:SND (§8.1) |
| `welcome.wav` | Starting the osu! client | n/d | n/d | Yes; same supporter/Options notes as `seeya.wav` | DOC:SND (§8.1) |

**Keys (4):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `key-confirm.wav` | Sending a message in chat | n/d | n/d | Yes | DOC:SND (§8.1) |
| `key-delete.wav` | Deleting text in chat | n/d | n/d | Yes | DOC:SND (§8.1) |
| `key-movement.wav` | Changing the text cursor position | n/d | n/d | Yes | DOC:SND (§8.1) |
| `key-press-{n}.wav` (n = 1/2/3/4) — **template** | Pressing a key for chat, search, edit, etc. | n/d | n/d | Yes | DOC:SND (§8.1) |

**Clicks (21):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `back-button-click.wav` | Clicking the back button | n/d | n/d | Yes | DOC:SND (§8.1) |
| `check-on.wav` | Enabling a checkbox or mod | n/d | n/d | Yes | DOC:SND (§8.1) |
| `check-off.wav` | Disabling a checkbox or mod | n/d | n/d | Yes | DOC:SND (§8.1) |
| `click-close.wav` | Closing a chat tab | n/d | n/d | Yes | DOC:SND (§8.1) |
| `click-short-confirm.wav` | Confirming a button/dropdown option, opening/closing chat, switching chat tabs or groups | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menuback.wav` | Clicking `menu-back` or returning to the previous screen | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menuhit.wav` | Confirming a selection that switches screens | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-back-click.wav` | Clicking `Back` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-direct-click.wav` | Clicking `osu!direct` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-edit-click.wav` | Clicking `Edit` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-exit-click.wav` | Clicking `Exit` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-freeplay-click.wav` | Clicking `Solo` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-multiplayer-click.wav` | Clicking `Multiplayer` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-options-click.wav` | Clicking `Options` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-play-click.wav` | Clicking `Play` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-back-click.wav` | Clicking `Back to Menu` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-continue-click.wav` | Clicking `Continue` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-retry-click.wav` | Clicking `Retry` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `select-expand.wav` | Switching into song selection, selecting a beatmap, opening dropdown boxes, opening chat tabs | n/d | n/d | Yes | DOC:SND (§8.1) |
| `select-difficulty.wav` | Selecting a difficulty of a beatmap | n/d | n/d | Yes | DOC:SND (§8.1) |
| `shutter.wav` | Taking a screenshot | n/d | n/d | Yes | DOC:SND (§8.1) |

**Hover (15):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `back-button-hover.wav` | Hovering above the back button | n/d | n/d | Yes | DOC:SND (§8.1) |
| `click-short.wav` | Hovering above all selectable boxes except beatmaps or main screen buttons | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menuclick.wav` | Hovering above difficulties | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-back-hover.wav` | Hovering above `Back` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-direct-hover.wav` | Hovering above `osu!direct` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-edit-hover.wav` | Hovering above `Edit` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-exit-hover.wav` | Hovering above `Exit` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-freeplay-hover.wav` | Hovering above `Solo` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-multiplayer-hover.wav` | Hovering above `Multiplayer` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-options-hover.wav` | Hovering above `Options` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `menu-play-hover.wav` | Hovering above `Play` in the main menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-hover.wav` | **Usage cell left blank on the wiki** — UNK §9 U-10 | n/d | n/d | Yes (assumed; usage undocumented) | DOC:SND (§8.1); UNK |
| `pause-back-hover.wav` | Hovering over `Back to Menu` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-continue-hover.wav` | Hovering over `Continue` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |
| `pause-retry-hover.wav` | Hovering over `Retry` in the pause menu | n/d | n/d | Yes | DOC:SND (§8.1) |

**Drag (2):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `sliderbar.wav` | Changing options via a slider | n/d | n/d | Yes | DOC:SND (§8.1) |
| `whoosh.wav` | **Disabled as of now** (per wiki) | n/d | n/d | No (disabled) | DOC:SND (§8.1) |

**Multi (6):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `match-confirm.wav` | All players are ready | n/d | n/d | Yes | DOC:SND (§8.1) |
| `match-join.wav` | A player joins a room | n/d | n/d | Yes | DOC:SND (§8.1) |
| `match-leave.wav` | A player leaves a room | n/d | n/d | Yes | DOC:SND (§8.1) |
| `match-notready.wav` | A player revoked their ready signal | n/d | n/d | Yes | DOC:SND (§8.1) |
| `match-ready.wav` | A player is ready to start | n/d | n/d | Yes | DOC:SND (§8.1) |
| `match-start.wav` | The match is starting; also the chat highlight sound | n/d | n/d | Yes | DOC:SND (§8.1) |

**Metronome (1):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `metronomelow.wav` | In the beatmap editor plays for the small white ticks (the editor only uses default sounds); can be skinned for the offset wizard and for the bananas in osu!catch (pitch goes up per caught banana) | n/d | n/d | Yes | DOC:SND (§8.1) |

### 6.2 Gameplay sounds (13 rows) — all beatmap-skinnable (DOC:SND §8.2)

**Countdown (6):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `count.wav` | Replaces the `count{n}s` sounds (if one sound is wanted); also the metronome for the Target Practice mod | n/d | Yes | Yes | DOC:SND (§8.2) |
| `count1s.wav` | Countdown tick 1 | n/d | Yes | Yes | DOC:SND (§8.2) |
| `count2s.wav` | Countdown tick 2 | n/d | Yes | Yes | DOC:SND (§8.2) |
| `count3s.wav` | Countdown tick 3 | n/d | Yes | Yes | DOC:SND (§8.2) |
| `gos.wav` | Countdown "go" | n/d | Yes | Yes | DOC:SND (§8.2) |
| `readys.wav` | Countdown "ready" | n/d | Yes | Yes | DOC:SND (§8.2) |

**Playfield (7):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `comboburst.wav` | Achieving a combo milestone | n/d | Yes | Yes | DOC:SND (§8.2) |
| `comboburst-{n}.wav` — **template** | Multiple comboburst sounds; **required** when `CustomComboBurstSounds` is set in skin.ini (wiki: "if set to `1`, `comboburst-{n}.wav` must be used") | n/d | Yes | Yes | DOC:SND (§8.2); DOC:INI (§2.2) |
| `combobreak.wav` | Breaking a combo of 20 or more | n/d | Yes | Yes | DOC:SND (§8.2) |
| `failsound.wav` | Failing a map at any point | n/d | Yes | Yes; not intended to last longer than the fail animation (~5 s); long audio impacts client performance (loaded each time a beatmap is played, even if never failed); keep to a few kilobytes | DOC:SND (§8.2) |
| `sectionpass.wav` | Halfway through a break with high HP remaining | n/d | Yes | Yes | DOC:SND (§8.2) |
| `sectionfail.wav` | Halfway through a break with low HP remaining | n/d | Yes | Yes | DOC:SND (§8.2) |
| `fountain-shoot.wav` | Reaching the beginning of a kiai section (fountain animation); also plays in the main menu when the client has focus | n/d | Yes | **LAZER ONLY — no effect in osu!stable** | DOC:SND (§8.2, marked lazer only) |

### 6.3 Rank display sounds (2 rows) — Lazer only

New rank display components for skinning in the osu! editor; **no effect in osu!(stable)**; they
play only if at least one rank display component is added in the current skin (DOC:SND §8.3).

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `rank-up.wav` | Gaining a higher rank | n/d | n/d | **No — lazer only** | DOC:SND (§8.3) |
| `rank-down.wav` | Dropping to a lower rank; plays immediately after losing the highest letter rank; further rank changes are delayed by up to 1.5 seconds | n/d | n/d | **No — lazer only** | DOC:SND (§8.3) |

### 6.4 Game screens (3 rows)
These sounds should not be bigger than a few kilobytes (long tracks impact client performance)
(DOC:SND §8.4).

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `applause.wav` | Played on the ranking screen after clearing a map | n/d | n/d | Yes; should be formatted as `.mp3` or `.ogg` in beatmaps aiming for rank; in lazer you can set which audio plays per letter grade — **no effect in stable, where `applause.wav` is always played** | DOC:SND (§8.4) |
| `applause-{g}.wav` — **template** ({g} = `S`, `A`, `B`, `C`, `D`) | Per-grade applause; no sound can play for grade `F` (the result screen is never reached on fail) | n/d | n/d | **No — lazer only** (per-grade selection) | DOC:SND (§8.4) |
| `pause-loop.wav` | Played when the game is paused | **Yes — looped**; fades out when the client loses focus | n/d | Yes | DOC:SND (§8.4) |

### 6.5 Hitsounds (40 rows)

**Drum set (7)** — mapped as `D:C1` on beatmap skins (DOC:SND §8.5):

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `drum-hitnormal.wav` | Drum hitnormal sample | n/d | n/d (REF: beatmap samples gated on `UseBeatmapSamples`, §6.6) | Yes | DOC:SND (§8.5); REF:§6.3 |
| `drum-hitclap.wav` | Drum hitclap sample | n/d | same | Yes | DOC:SND (§8.5) |
| `drum-hitfinish.wav` | Drum hitfinish sample | n/d | same | Yes | DOC:SND (§8.5) |
| `drum-hitwhistle.wav` | Drum hitwhistle sample | n/d | same | Yes | DOC:SND (§8.5) |
| `drum-slidertick.wav` | Drum slider tick sample | n/d | same | Yes | DOC:SND (§8.5) |
| `drum-sliderslide.wav` | Drum slider slide sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |
| `drum-sliderwhistle.wav` | Drum slider whistle sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |

**Normal set (7)** — mapped as `N:C1`:

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `normal-hitnormal.wav` | Normal hitnormal sample | n/d | n/d (REF gate as above) | Yes | DOC:SND (§8.5) |
| `normal-hitclap.wav` | Normal hitclap sample | n/d | same | Yes | DOC:SND (§8.5) |
| `normal-hitfinish.wav` | Normal hitfinish sample | n/d | same | Yes | DOC:SND (§8.5) |
| `normal-hitwhistle.wav` | Normal hitwhistle sample | n/d | same | Yes | DOC:SND (§8.5) |
| `normal-slidertick.wav` | Normal slider tick sample | n/d | same | Yes | DOC:SND (§8.5) |
| `normal-sliderslide.wav` | Normal slider slide sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |
| `normal-sliderwhistle.wav` | Normal slider whistle sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |

**Soft set (7)** — mapped as `S:C1`:

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `soft-hitnormal.wav` | Soft hitnormal sample | n/d | n/d (REF gate as above) | Yes | DOC:SND (§8.5) |
| `soft-hitclap.wav` | Soft hitclap sample | n/d | same | Yes | DOC:SND (§8.5) |
| `soft-hitfinish.wav` | Soft hitfinish sample | n/d | same | Yes | DOC:SND (§8.5) |
| `soft-hitwhistle.wav` | Soft hitwhistle sample | n/d | same | Yes | DOC:SND (§8.5) |
| `soft-slidertick.wav` | Soft slider tick sample | n/d | same | Yes | DOC:SND (§8.5) |
| `soft-sliderslide.wav` | Soft slider slide sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |
| `soft-sliderwhistle.wav` | Soft slider whistle sample | **Yes — looped** | same | Yes | DOC:SND (§8.5) |

**Spinner set (3):**

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `spinnerspin.wav` | Spinner spin loop | **Yes — looped**; can modulate from ~500 Hz to 80000 Hz (disable with `SpinnerFrequencyModulate` = `0`) | n/d | Yes | DOC:SND (§8.5); DOC:INI (§2.2) |
| `spinnerbonus.wav` | Plays every time 1000 bonus points are gained from spinning | n/d | n/d | Yes | DOC:SND (§8.5) |
| `spinnerbonus-max.wav` | In lazer, plays instead of `spinnerbonus.wav` if the maximum score was already achieved on the spinner | n/d | n/d | **No — lazer only** | DOC:SND (§8.5) |

**Nightcore mod (4)** — files sourced from the skin, **not** the beatmap skin; play on top of the
song when Nightcore is enabled; in 4/4 time (DOC:SND §8.5):

| Filename | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|
| `nightcore-kick.wav` | Beats 1 and 3 | n/d | **No** (player skin only) | Yes | DOC:SND (§8.5) |
| `nightcore-clap.wav` | Beats 2 and 4 | n/d | **No** (player skin only) | Yes | DOC:SND (§8.5) |
| `nightcore-hat.wav` | Every odd quaver (eighth note), but only if the beatmap's slider tick rate is a multiple of 2 | n/d | **No** (player skin only) | Yes | DOC:SND (§8.5) |
| `nightcore-finish.wav` | First beat of every 4 measures, unless that barline is omitted by a timing point | n/d | **No** (player skin only) | Yes | DOC:SND (§8.5) |

**osu!taiko specific (12):**

| Filename | Set / mapping | Usage | Looped | BMS | Stable effect | Evidence |
|---|---|---|---|---|---|---|
| `taiko-normal-hitnormal.wav` | Normal set (`N:C1`) | Taiko don/kat normal hitsound | n/d | n/d (REF: `taiko-` prefix inserted into every candidate lookup name, §6.6) | Yes | DOC:SND (§8.5); REF:§6.3 |
| `taiko-normal-hitclap.wav` | Normal set (`N:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-normal-hitfinish.wav` | Normal set (`N:C1`) | same (finisher) | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-normal-hitwhistle.wav` | Normal set (`N:C1`) | same (rim) | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-soft-hitnormal.wav` | Soft set (`S:C1`) | Taiko soft hitsound | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-soft-hitclap.wav` | Soft set (`S:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-soft-hitfinish.wav` | Soft set (`S:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-soft-hitwhistle.wav` | Soft set (`S:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-drum-hitnormal.wav` | Drum set (`D:C1`) | Taiko drum hitsound — **only played when mapped and included** | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-drum-hitclap.wav` | Drum set (`D:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-drum-hitfinish.wav` | Drum set (`D:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |
| `taiko-drum-hitwhistle.wav` | Drum set (`D:C1`) | same | n/d | same | Yes | DOC:SND (§8.5) |

### 6.6 Sample lookup order and fallback (REFERENCE chain; stable specifics UNKNOWN where noted)

The following lookup chain is established for **lazer** by the pinned reference; where the pinned
wiki does not document the stable equivalent, the row says so.

| Step | Rule | Evidence |
|---|---|---|
| 1 | Extension probe order per candidate: **wav → mp3 → ogg** (ogg appended last "to ensure expected ordering" matching stable). Two sample stores exist per skin: `samples` (with global audio adjustments) and `hitSamples` (without); hitsounds route to `hitSamples`. | REF:§6.1 (`osu.Game/Skinning/Skin.cs`, `RecycleSamples`, `GetSampleFromSkinFiles`); DOC:FAQ (§9.4) |
| 2 | Base candidate names come from `HitSampleInfo.LookupNames`: with a custom sample bank `Suffix`: `Gameplay/{Bank}-{Name}{Suffix}`, then `Gameplay/{Bank}-{Name}`, then `Gameplay/{Name}`. Banks: `normal`/`soft`/`drum` (plus taiko-only `strong`); names include `hitnormal`, `hitwhistle`, `hitfinish`, `hitclap`. | REF:§6.2 (`osu.Game/Audio/HitSampleInfo.cs`, `LookupNames`) |
| 3 | **Basename fallback:** each candidate is expanded to the full name and then its last path segment (so `Gameplay/normal-hitnormal` also tries `normal-hitnormal`) — lazer-style name compatibility. | REF:§6.2 (`LegacySkin.cs`, `getLegacyLookupNames` / `getFallbackSampleNames`) |
| 4 | **Custom-bank filtering** (when `Suffix` is non-empty, ordinal `EndsWith` comparison): if the skin has `UseCustomSampleBanks` (only `LegacyBeatmapSkin`), only candidates **ending with** the suffix survive — no fallback to non-custom sounds; otherwise only candidates **not ending with** the suffix survive. | REF:§6.2 (`LegacySkin.cs`, `GetSample`); REF:§4.3 (`LegacyBeatmapSkin.cs`) |
| 5 | **Universal fallback:** the bare `hitSample.Name` is yielded as a last-resort bank-less ("universal") sample; the first candidate that resolves in the store wins, otherwise null. | REF:§6.2 (`LegacySkin.cs`, `GetSample`) |
| 6 | **Looping** is a property of the consuming `SkinnableSound` (propagates to pooled samples; allows playback at zero volume), not of the lookup; **no legacy-ini key controls sample looping** in the pinned tree. | REF:§6.2 (`osu.Game/Skinning/SkinnableSound.cs`, `Looping`, `PlayWhenZeroVolume`) — stable-side control UNK §9 U-8 |
| 7 | **taiko:** every `HitSampleInfo` is wrapped in `LegacyTaikoSampleInfo`, whose `LookupNames` **insert `taiko-` after the last `/`** of each candidate (e.g. `Gameplay/taiko-normal-hitnormal`), giving taiko-prefixed names priority. | REF:§6.3 (`TaikoLegacySkinTransformer.cs`) |
| 8 | **mania:** a silent `SampleVirtual` is returned for **layered** hit samples when the beatmap is mania-native (not a convert). | REF:§6.3 (`ManiaLegacySkinTransformer.cs`, `GetSample`) |
| 9 | **All rulesets:** `SampleVirtual` for layered hit samples when `LayeredHitSounds` config is explicitly `false` (absent ⇒ layered sounds play). | REF:§6.3 (`LegacySkinTransformer.cs`, `GetSample`); REF:§3 |
| 10 | **Beatmap skin:** `GetSample` returns null unless the sample info has `UseBeatmapSamples` set; the beatmap skin is the only skin class with `UseCustomSampleBanks => true`. | REF:§4.3, §6.3 (`LegacyBeatmapSkin.cs`) |
| 11 | nagoya! resolver: per provider, bank-qualified candidates then universal candidates, each probed wav/mp3/ogg; custom bank index appended to the suffix; sample banks normal/soft/drum with 7 sample kinds implemented. | INS:resolver.rs, registry.rs; audit context |
| 12 | Stable-side custom sample bank suffix semantics (filtering order, universal fallback) are **not documented** on the pinned wiki Sounds page — only the bank mapping notation (`D:C1` etc.) and the wav>mp3>ogg hierarchy are DOCUMENTED. | DOC:SND (§8.5); DOC:FAQ (§9.4); UNK §9 U-8 |

## 7. Configuration dependency index

Every `skin.ini` key from the pinned wiki `skin.ini` page (17 `[General]` + 17 `[Colours]` + 6
`[Fonts]` + 3 `[CatchTheBeat]` + 61 `[Mania]` = **104 keys**; see §1.3 for the Appendix B count
discrepancies) mapped to the elements it affects, with its type and its default according to each
evidence source. **Mismatches between sources are marked explicitly** and registered in §9.
Parsing-level differences (booleans, comments, duplicates, case) are covered in §3.6 and are not
repeated per row. "nagoya status" reflects the audited implementation state
(`skin-implementation-gap-analysis.md`; INS:config.rs).

### 7.1 `[General]` (17 keys) — source: `wiki/Skinning/skin.ini/en.md#general`

| Key | Type (wiki) | Wiki default | Lazer default (REF) | nagoya status (INS) | Elements affected | Mismatch / notes |
|---|---|---|---|---|---|---|
| `Name:` | text | `Unknown` | stored to `SkinInfo.Name` (REF:§1.2) | implemented | skin selector display; `.osk` export filename | lazer export name `<Name> (<Author>).osk`; selector uses folder names (DOC:INI) |
| `Author:` | text | *(empty)* | `SkinInfo.Creator` | implemented | export filename; selector | — |
| `Version:` | version number or `latest` | n/d (behavioural: `latest` if no skin.ini; `1.0` if ini present without `Version`) | any decimal accepted; `latest` → 2.7 + `IsLatestVersion`; unparseable **silently ignored** → template 1.0; no config file → `latest`; beatmap skins never report a version (REF:§2) | 1.0–2.7 + `latest`; unknown → compat-mode **warning** | all version-gated elements (§3.7 gate list; §4 rows marked "version-gated") | **CON C-5/C-6-adjacent:** silent-ignore (lazer) vs warning (nagoya); stable unverified |
| `AnimationFramerate:` | positive integer or `-1` | `-1` (all frames of the animation in one second) | > 0 → `1000/rate`; missing/zero/negative → `1000/frameCount` (REF:§5 `getFrameLength`) | int; ≤ 0 → client default 60 fps (INS:resolver.rs) | all `AnimationFramerate`-dependent animations; wiki exceptions: circleoverlays, sliderball, pippidon, osu!mania notes and lighting | **CON C-5:** three different non-positive semantics |
| `AllowSliderBallTint:` | `0`/`1` | `0` | absent ⇒ no tint; `DefaultLegacySkin` sets `true` (REF:§2, §3 `LegacySliderBall.cs`) | implemented | `sliderb.png` combo-colour tint | wiki: the default sliderball is always tinted if enabled in Options |
| `ComboBurstRandom` | `0`/`1` | `0` | stored verbatim in `ConfigDictionary` (REF:§3) | **MISSING** | `comboburst.png`, `comboburst-fruits.png`, `comboburst-mania.png` (random order; not osu!taiko) | **CON C-16:** written without trailing colon on the wiki page; Blank template writes `ComboBurstRandom:` |
| `CursorCentre:` | `0`/`1` | `1` | default true (REF:§3 `LegacyCursor.cs` `load`) | implemented | `cursor.png` origin (0 = top-left, 1 = centred) | — |
| `CursorExpand:` | `0`/`1` | `1` | REF:§9.1 `LegacyCursor.cs` | implemented | `cursor.png` click expansion (1.3x) | — |
| `CursorRotate:` | `0`/`1` | `1` | default true | implemented | `cursor.png` constant rotation | — |
| `CursorTrailRotate:` | `0`/`1` | `1` | default true (REF:§3 `LegacyCursorTrail.cs`) | **MISSING** | `cursortrail.png` rotation | nagoya gap (audit context) |
| `CustomComboBurstSounds:` | comma-split list of positive integers | *(empty)* | stored verbatim as string (REF:§3) | implemented as **BOOL** (INS:config.rs) | comboburst sounds (`comboburst.wav` / `comboburst-{n}.wav`); not osu!taiko; affects only the burst sounds, not the milestones | **CON C-17: TYPE MISMATCH** (list vs bool); wiki Sounds: if set to `1`, `comboburst-{n}.wav` must be used |
| `HitCircleOverlayAboveNumber:` | `0`/`1` | `1` | default true; legacy typo `HitCircleOverlayAboveNumer` also supported (REF:§3, §10.9) | implemented | `hitcircleoverlay.png`, `sliderstartcircleoverlay.png`, `sliderendcircleoverlay.png` (above vs below the combo number) | osu! only |
| `LayeredHitSounds:` | `0`/`1` | `1` | absent ⇒ layered sounds **play**; explicit `false` → `SampleVirtual` (REF:§3, §6.3) | implemented | all layered hitsound samples | wiki: not for osu!taiko |
| `SliderBallFlip:` | `0`/`1` | `1` | REF:§9.1 `LegacySliderBall.cs` | implemented | `sliderb.png` horizontal flip on reverse arrow | osu! only |
| `SpinnerFadePlayfield:` | `0`/`1` | `0` | not present in the reference lookup enums — UNK §9 U-16 | **MISSING** | spinner black bars during spins | nagoya gap; lazer behavior UNK |
| `SpinnerFrequencyModulate:` | `0`/`1` | `1` | in `OsuSkinConfiguration` (REF:§3) | **MISSING** | `spinnerspin.wav` pitch modulation (~500→80000 Hz) | nagoya gap |
| `SpinnerNoBlink:` | `0`/`1` | `0` | default false (blink enabled) (REF:§3 `LegacyOldStyleSpinner.cs`) | **MISSING** | `spinner-metre.png` highest-bar blink on bonus | nagoya gap |

### 7.2 `[Colours]` (17 keys) — source: `wiki/Skinning/skin.ini/en.md#colours`

Header **must** be spelled `[Colours]`, not `[Colors]` (DOC:INI). Type RGB (`R, G, B`; alpha
ignored if given — DOC:INI). Lazer: a 4-component value is accepted but the 4th component is
**silently ignored** (alpha forced to 255) (REF:§1.4 `convertSettingStringToColor4`) — the wiki
documents `R,G,B,A` formats without this per-section distinction (**CON C-22**). nagoya matches
the ignore-alpha behavior for `[Colours]` (INS:config.rs; audit context).

| Key | Wiki default | Lazer default (REF) | nagoya status (INS) | Elements affected | Mismatch / notes |
|---|---|---|---|---|---|
| `Combo1:` | `255,192,0` | appended to `CustomComboColours` **in file order**; selection 0-based modulo (`Combo1` = index 0); defaults `DEFAULT_COMBO_COLOURS` (REF:§7) | implemented; fixed 8 slots, last-wins per index; falls back to nagoya's own default list | combo-colour tints: `hitcircle.png`, `approachcircle.png`, `sliderb.png`, `lighting.png`, `followpoint.png`, slider bodies, catch fruits, taiko circles | **CON C-7:** wiki wording labels `Combo1` "last combo" / `Combo2` "first combo" (notes say Combo2 appears first); lazer appends duplicates; nagoya last-wins + different default list |
| `Combo2:` | `0,202,0` | same mechanism | same | same (wiki: appears first) | same CON |
| `Combo3:` | `18,124,255` | same | same | same (appears second, if defined) | — |
| `Combo4:` | `242,24,57` | same | same | same (appears third, if defined) | — |
| `Combo5:` | *(empty)* | same | same | fourth combo, if defined | — |
| `Combo6:` | *(empty)* | same | same | fifth combo | — |
| `Combo7:` | *(empty)* | same | same | sixth combo | — |
| `Combo8:` | *(empty)* | same | same | seventh combo | lazer `MAX_COMBO_COLOUR_COUNT = 8` (REF:§7) |
| `InputOverlayText:` | `0,0,0` | `Color4.Black` via `CustomColours["InputOverlayText"]` (REF:§3 `legacySettingLookup`) | **MISSING** | `inputoverlay-key.png` numbers; `scoreentry-*` digits on the input overlay (osu! and osu!catch only) | nagoya gap |
| `MenuGlow:` | `0,78,155` | `CustomColours["MenuGlow"]` (REF:§3 `GlobalSkinColours.cs`) | **MISSING** | main menu spectrum bars (osu!supporter required) | nagoya gap |
| `SliderBall:` | `2,170,255` | code default **white** (`LegacySliderBall.cs` `load`); `DefaultLegacySkin` force-sets (2,170,255) (REF:§2, §3) | implemented | `sliderb.png` colour when tinting is disabled in Options (osu! only) | **CON:** wiki default 2,170,255 vs lazer code default white (default skin overrides) |
| `SliderBorder:` | `255,255,255` | white, forced to 0.7 opacity for the track (REF:§3 `LegacySliderBody.cs`) | implemented | slider body borders (colour-only; no texture) (osu! only) | — |
| `SliderTrackOverride:` | *use current combo colour* | default = hit-object accent colour, 0.7 opacity (REF:§3) | implemented | all slider bodies one colour (osu! only) | — |
| `SongSelectActiveText:` | `0,0,0` | not in reference lookup enums — UNK §9 U-16 | **MISSING** | active song-select panel text (`menu-button-background.png` panels) | nagoya gap |
| `SongSelectInactiveText:` | `255,255,255` | UNK §9 U-16 | **MISSING** | inactive panel text | nagoya gap |
| `SpinnerBackground:` | `100,100,100` | default (100,100,100) (REF:§3 `LegacyOldStyleSpinner.cs`) | **MISSING** | `spinner-background.png` tint | nagoya gap |
| `StarBreakAdditive:` | `255,182,193` | default (255,182,193) (REF:§3 `LegacyCursorParticles.cs`) | **MISSING** | `star2.png` during breaks | nagoya gap |

### 7.3 `[Fonts]` (6 keys) — source: `wiki/Skinning/skin.ini/en.md#fonts`

| Key | Type | Wiki default | Lazer default (REF:§3 `LegacySkinExtensions.cs`) | nagoya status (INS) | Elements affected | Mismatch / notes |
|---|---|---|---|---|---|---|
| `HitCirclePrefix:` | text (path/filename prefix) | `default` | `"default"` (`GetFontPrefix`) | implemented | `default-0.png`…`default-9.png` lookup prefix (custom paths allowed) | — |
| `HitCircleOverlap:` | integer | `-2` | `-2` (`GetFontOverlap`) | implemented, **default 0** (INS:config.rs) | hit circle number spacing (negative adds a gap) | **CON C-8: DEFAULT MISMATCH** (wiki/lazer −2 vs nagoya 0); DOC:FAQ §9.9: set to the number image width to fix double-dots at the 10th combo |
| `ScorePrefix:` | text | `score` | `"score"` | implemented | `score-*.png` | — |
| `ScoreOverlap:` | integer | `0` | `0` | implemented | `score-*` spacing | — |
| `ComboPrefix:` | text | `score` | `"score"` | implemented | `score-*` reused as combo numbers | — |
| `ComboOverlap:` | integer | `0` | `0` | implemented | combo number spacing | — |

(REF:§3: the ScoreEntry font prefix is hardcoded `"scoreentry"` with overlap `1` — not
configurable; see §5.15.)

### 7.4 `[CatchTheBeat]` (3 keys) — source: `wiki/Skinning/skin.ini/en.md#catchthebeat`

Lazer parses **every** line in this section as a colour definition with alpha allowed, regardless
of key name (REF:§1.2 `LegacySkinDecoder.ParseLine`). nagoya implements the three documented keys
with RGBA honored (INS:config.rs; audit context).

| Key | Type | Wiki default | Lazer default (REF) | nagoya status (INS) | Elements affected | Mismatch / notes |
|---|---|---|---|---|---|---|
| `HyperDash:` | RGB | `255,0,0` (osu! uses a default alpha value) | `CustomColours` entry, zero-alpha disallowed; fallback `Catcher.DEFAULT_HYPER_DASH_COLOUR` (REF:§3, §9.3) | implemented (RGBA allowed) | catcher hyper-dash line colour | — |
| `HyperDashFruit:` | RGB | *use `HyperDash`* | falls back `HyperDashFruit` → `HyperDash` → default (REF:§9.3 `LegacyCatchHitObjectPiece.cs`) | implemented | fruit outline colour during hyper-dash | — |
| `HyperDashAfterImage:` | RGB | *use `HyperDash`* | `CatchSkinColour.HyperDashAfterImage` (REF:§3) | implemented, but key string is **`HyperDashAfterimage`** (lowercase `i`) in the case-sensitive parser (INS:config.rs) | afterimage colour following the catcher | **CON C-18: spelling mismatch** vs wiki/lazer `HyperDashAfterImage` |

### 7.5 `[Mania]` (61 keys) — source: `wiki/Skinning/skin.ini/en.md#mania`

Section-level rules (DOC:INI §2.6): full stage customisation needs skin version **2.5+**; horizontal
position commands are based on a **480-pixel** height; each keycount must start a new `[Mania]`
section beginning with `Keys: <n>`; too many values → extras ignored, too few → defaults used.
Lazer reference (REF:§8.1): array values are multiplied by `STABLE_MAGIC_SCALE_FACTOR = 1.6`
(except `ColumnLineWidth`); `HitPosition` is clamped to [240, 480] before the `(480 − v) × 1.6`
flip; unparseable array entries read as **0** (ppy/osu#26464); duplicate `Keys` sections: the
**first** configuration wins and the duplicate's values are silently lost (REF:§1.3) — nagoya also
uses first-wins, with a warning (INS:config.rs test `mania_duplicate_keycount_first_wins`).
nagoya implements **only** `Keys`, `ColumnWidth` (default 30, **no 1.6 scale**), `NoteImage{N}`,
`KeyImage{N}` (0-based columns); the remaining ~57 keys are **MISSING** (INS:audit context).
Beatmap-local skins cannot provide mania config (REF:§4.3).

| Key | Type (wiki) | Wiki default | Lazer behaviour (REF:§8.1/§8.2) | nagoya status (INS) | Elements affected | Mismatch / notes |
|---|---|---|---|---|---|---|
| `Keys:` | `1`–`10`, `12`, `14`, `16`, `18` | n/d (required per key set) | opens a config for N keys; non-integer → per-line error; duplicate keycount → first wins | implemented (first-wins + warning) | all osu!mania elements; selects which `[Mania]` block applies |  |
| `ColumnStart:` | number | `136` | parsed but **unimplemented** at consumption ("encode-decode stability") | MISSING | left column start position |  |
| `ColumnRight:` | number | `19` | parsed but unimplemented | MISSING | right bound for column drawing |  |
| `ColumnSpacing:` | comma-split numbers | `0` | array `[keys−1]`, ×1.6 | MISSING | transparent gaps between columns |  |
| `ColumnWidth:` | comma-split numbers | `30` | array `[keys]`, default-filled with **48** (30 × 1.6) | implemented, default **30**, no scale | column widths; `mania-key*`/`mania-note*` stretching | **CON C-19:** wiki 30 vs lazer 48 vs nagoya 30 (unscaled) |
| `ColumnLineWidth:` | comma-split numbers | `2` | array `[keys+1]`, default 2, **not** scale-multiplied | MISSING | column separator thickness |  |
| `BarlineHeight:` | number | `1.2` | plain float, default 1.2 | MISSING | barline thickness |  |
| `LightingNWidth:` | comma-split numbers | *(empty)* | `ExplosionWidth[keys]`, ×1.6; added v2.5 | MISSING | `lightingN.png` width per column |  |
| `LightingLWidth:` | comma-split numbers | *(empty)* | `HoldNoteLightWidth[keys]`; v2.5 | MISSING | `lightingL.png` width per column |  |
| `WidthForNoteHeightScale:` | number | n/d | value ×1.6; ≤ 0 → `MinimumColumnWidth` (REF:§8.2) | MISSING | note height scale when column widths differ (`mania-note*`) |  |
| `HitPosition:` | integer | `402` | `(480 − clamp(v, 240, 480)) × 1.6`; default `(480−402)×1.6` | MISSING | judgement line height; `StageHint`/`LightingN`/`LightingL` drawn here | clamp not documented on wiki (CON-adjacent, §9 U-4) |
| `LightPosition:` | integer | `413` | `(480 − v) × 1.6`, **no clamping** | MISSING | `mania-stage-light.png` height |  |
| `ScorePosition:` | integer | n/d | value ×1.6 (lazer default 300×1.6) | MISSING | hitburst height (vertically centred on stage) | wiki default n/d — UNK §9 U-4 |
| `ComboPosition:` | integer | n/d | value ×1.6 (lazer default 111×1.6) | MISSING | combo counter height | UNK §9 U-4 |
| `JudgementLine:` | `0`/`1` | n/d | true iff value == `"1"`; lazer default `ShowJudgementLine = true` | MISSING | additional line above `StageHint` | UNK §9 U-4 |
| `LightFramePerSecond:` | integer | *unknown* (wiki states default unknown) | int; **≤ 0 → 24**; default **60** | MISSING | `mania-stage-light.png` animation fps | **CON:** wiki "unknown" vs lazer 60 (§9 U-4) |
| `SpecialStyle:` | `0`, `1`, `2` | `0` | enum None/Left/Right; parsed but unimplemented | MISSING | special-column lane (left SP / outer DP; right SP / inner DP); even keycounts > 4 |  |
| `ComboBurstStyle:` | `0`, `1`, `2` (words accepted) | `1` | enum Left/Right/Both | MISSING | `comboburst-mania.png` side; bursts flipped on the right stage half |  |
| `SplitStages:` | `0`/`1` | n/d | true iff `"1"`; default false | MISSING | stage split into 2 stages (DP); value forced if defined | UNK §9 U-4 |
| `StageSeparation:` | number | `40` | parsed but unimplemented | MISSING | distance between split stages |  |
| `SeparateScore:` | `0`/`1` | `1` | true iff `"1"`; default true | MISSING | hitburst shown only on the stage it was scored on |  |
| `KeysUnderNotes:` | `0`/`1` | `0` | true iff `"1"`; moves key area proxy below notes (REF:§8.3 `LegacyKeyArea.cs`) | MISSING | `mania-key*` covered by passing notes |  |
| `UpsideDown:` | `0`/`1` | `0` | true iff `"1"`; default false | MISSING | stage always upside down (DDR/StepMania style) |  |
| `KeyFlipWhenUpsideDown:` | `0`/`1` | `1` | → `FlipSettings` (unimplemented at consumption, REF:§8.1) | MISSING | all keys flipped when stage flipped; requires 2.5+ |  |
| `KeyFlipWhenUpsideDown#:` | `0`/`1` | n/d | `FlipSettings` | MISSING | specified column's key (`#` = 0–17); 2.5+ |  |
| `KeyFlipWhenUpsideDown#D:` | `0`/`1` | n/d | `FlipSettings` | MISSING | column's pressed key; 2.5+ |  |
| `NoteFlipWhenUpsideDown:` | `0`/`1` | `1` | `FlipSettings` | MISSING | all notes flipped; 2.5+ |  |
| `NoteFlipWhenUpsideDown#:` | `0`/`1` | n/d | `FlipSettings` | MISSING | column's note; 2.5+ |  |
| `NoteFlipWhenUpsideDown#H:` | `0`/`1` | n/d | `FlipSettings` | MISSING | hold note head flip |  |
| `NoteFlipWhenUpsideDown#L:` | `0`/`1` | n/d | `FlipSettings` | MISSING | hold note body flip |  |
| `NoteFlipWhenUpsideDown#T:` | `0`/`1` | n/d | `FlipSettings` | MISSING | hold note tail flip (default flip for v2.5+ tails) |  |
| `NoteBodyStyle:` | `0`, `1`, `2` | `1` | enum `Stretch=0, RepeatTop=2, RepeatBottom=3, RepeatTopAndBottom=4` (`Repeat=1` commented out as not matching stable); default `Stretch` < 2.5, `RepeatBottom` ≥ 2.5 | MISSING | `mania-note*L` body behaviour (stretch / cascade top / cascade bottom) | **CON C-20:** wiki value set/default vs lazer enum/default (REF:§10.1) |
| `NoteBodyStyle#:` | `0`, `1`, `2` | n/d | per-column style | MISSING | column-specific hold body style; 2.5+ |  |
| `Colour#:` | RGB(a) | `0,0,0,255` | per-keycount `CustomColours`, alpha allowed; lookup `Colour{N+1}` **1-based** (REF:§7, §8.2) | MISSING | column lane background (drawn as a colour box, not a texture) | **CON C-21:** main page says `#` starts at 1; Blank templates start at 0 |
| `ColourLight#:` | RGB | `55,255,255` | lookup `ColourLight{N+1}` 1-based | MISSING | column lighting (`mania-stage-light.png`) colour |  |
| `ColourColumnLine:` | RGB(a) | `255,255,255,255` | lookup key; applied with doubled alpha (REF:§7 `LegacyStageBackground.cs`) | MISSING | column separator lines (colour boxes) |  |
| `ColourBarline:` | RGB(a) | `255,255,255,255` | lookup key | MISSING | bar separator colour |  |
| `ColourJudgementLine:` | RGB | `255,255,255` | lookup key | MISSING | timing line colour |  |
| `ColourKeyWarning:` | RGB | `0,0,0` | not in the reference lookup list — UNK §9 U-16 | MISSING | keybinding reminder colour (pre-game check) |  |
| `ColourHold:` | RGB(a) | `255,191,51,255` | not in the reference lookup list — UNK §9 U-16 | MISSING | combo counter colour during holds |  |
| `ColourBreak:` | RGB | `255,0,0` | lookup key `ColourBreak` | MISSING | combo counter colour during a combo break |  |
| `KeyImage#:` | text (path) | n/d | stored verbatim in `ImageLookups`; per-column idle key image | implemented (**0-based** columns) | `mania-key*` override per column | **CON C-21-adjacent:** index base ambiguity; lazer fallback column index `"1"`/`"2"`/`"S"` (REF:§8.3) |
| `KeyImage#D:` | text (path) | n/d | `ImageLookups` | MISSING | pressed key image per column |  |
| `NoteImage#:` | text (path) | n/d | `ImageLookups` | implemented (**0-based**) | `mania-note*` override per column |  |
| `NoteImage#H:` | text (path) | n/d | `ImageLookups` | MISSING | hold note head image |  |
| `NoteImage#L:` | text (path) | n/d | `ImageLookups` | MISSING | hold note body image |  |
| `NoteImage#T:` | text (path) | n/d | `ImageLookups` | MISSING | hold note tail image |  |
| `StageLeft:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-stage-left.png` override |  |
| `StageRight:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-stage-right.png` override |  |
| `StageBottom:` | text (path) | n/d | `ImageLookups`; wiki: **not** stretched to fit | MISSING | `mania-stage-bottom.png` override |  |
| `StageHint:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-stage-hint.png` override |  |
| `StageLight:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-stage-light.png` override |  |
| `LightingN:` | text (path) | n/d | `ImageLookups` | MISSING | `lightingN.png` override |  |
| `LightingL:` | text (path) | n/d | `ImageLookups` | MISSING | `lightingL.png` override |  |
| `WarningArrow:` | text (path) | n/d | `ImageLookups` (exact key match) | MISSING | `mania-warningarrow.png` override; appears three barlines before the map starts if there is enough time |  |
| `Hit0:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit0.png` override | ranking screen uses the root-directory file, not the pathed element (DOC:FAQ §9.6) |
| `Hit50:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit50.png` override | same root-directory rule |
| `Hit100:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit100.png` override | same |
| `Hit200:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit200.png` override | same |
| `Hit300:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit300.png` override | same |
| `Hit300g:` | text (path) | n/d | `ImageLookups` | MISSING | `mania-hit300g.png` override | same |

Blank-template quirks (DOC:INI-B; wiki-catalog §12): per-column colour keys are written
`Colour0:`, `ColourLight0:`… starting at **0** in the templates (vs 1 on the main page — CON C-21),
and `KeyFlipWhenUpsideDown` appears once **without a trailing colon** in every keycount template
(§9 C-25).

---

## 8. Fallback contract summary

### 8.1 Provider chain order

| Rule | Evidence |
|---|---|
| Chain order: **beatmap-local skin → user skin → default skin**. The beatmap-local skin is overlaid on the user skin, gated by the `BeatmapSkins` / `BeatmapColours` / `BeatmapHitsounds` bindables. | REF:§4.3 (`osu.Game/Skinning/BeatmapSkinProvidingContainer.cs`); DOC:FAQ (§9.1: missing elements fall back to default images) |
| The beatmap-local "skin" parses the **`.osu` beatmap file itself** as its configuration file. | REF:§4.3 (`LegacyBeatmapSkin.cs` ctor) |
| nagoya!: provider chain is caller-defined (beatmap → user → default); texture lookup is **provider-major** (a beatmap SD texture beats a user-skin HD texture); no beatmap-local provider wiring exists yet in `nagoya-client-beatmap`. | INS:resolver.rs; INS:audit context |
| Textures: per provider, `{name}@2x.png` then `{name}.png`; animations atomic per provider with static fallback; samples per provider bank-qualified then universal, each wav/mp3/ogg. | INS:resolver.rs; REF:§4.1, §5, §6 |

### 8.2 Per-element-class exceptions to the plain chain

| # | Exception | Contract | Evidence |
|:-:|---|---|---|
| F-1 | Beatmap skin HD exception | Beatmap-local skins never use `@2x` candidates and never strip `@2x` (`AllowHighResolutionSprites => false`, "matching stable") | REF:§4.3 (`LegacyBeatmapSkin.cs`) |
| F-2 | Beatmap skin version suppression | Beatmap skins never report a `Version` config (`GetConfig` returns null unconditionally) — version gates never apply to beatmap-provided elements | REF:§2, §4.3 |
| F-3 | Beatmap combo colours | Beatmap skin uses `ComboIndexWithOffsets` (counts combo offsets from slider ticks etc.) instead of the passed index; `AllowDefaultComboColoursFallback = false` → a beatmap skin with no combo colours yields null so the **parent skin's** colours apply | REF:§4.3, §7 (`LegacyBeatmapSkin.cs` `GetComboColour`; `SkinConfiguration.cs`) |
| F-4 | Beatmap samples | Beatmap skin returns null unless the sample info has `UseBeatmapSamples`; it is the **only** skin class allowed custom-bank (suffixed) samples (`UseCustomSampleBanks => true`) | REF:§4.3, §6.3 |
| F-5 | Beatmap mania config | `AllowManiaConfigLookups => false` — beatmap-local skins cannot provide `[Mania]` config | REF:§4.3, §8.3 |
| F-6 | Beatmap HUD gate | Beatmap skin refuses to provide `MainHUDComponents` when it lacks a score font (`HasFont(LegacyFont.Score)`) | REF:§4.3 (`LegacyBeatmapSkin.cs` `GetDrawableComponent`) |
| F-7 | Catcher old/new style gates | Old style (`fruit-ryuuta`) only when version < 2.3; new style (`fruit-catcher-idle` + per-state `fruit-catcher-{state}`) otherwise; fail state overrides kiai state on a miss | REF:§2, §9.3 (`CatchLegacySkinTransformer.cs`; `LegacyCatcherOld.cs`/`LegacyCatcherNew.cs`); DOC:CAT (§5.1); DOC:INI (§2.1) |
| F-8 | Spinner old/new style exclusivity | Old family chosen when `spinner-background` exists (forces old style on v2.0+); new family chosen when `spinner-top` exists and no background; **the two styles cannot be mixed** | DOC:OSU (§3.5); REF:§9.1 (`LegacyOldStyleSpinner`/`LegacyNewStyleSpinner`) |
| F-9 | Slider circle priority-prefix rule | A `sliderstartcircle`/`sliderendcircle` prefix is honoured only if the **provider of `hitcircle`** also has the prefixed texture | REF:§9.1 (`LegacyMainCirclePiece.cs` `load`) |
| F-10 | `sliderb-nd`/`sliderb-spec` conditional beatmap-skinnability | Ignored if `sliderb.png` is skinned; beatmap-skinnable only if the player skin has no `sliderb.png` | DOC:OSU (§3.4); REF:§9.1 (`LegacySliderBall.cs`) |
| F-11 | `hitcircleoverlay` slider overlay rules | If `sliderstartcircle`/`sliderendcircle` exists without its overlay, `hitcircleoverlay` is **not displayed at all** on slider starts/ends; if the slider circle does not exist, `hitcircleoverlay` is used as the overlay sprite | DOC:OSU (§3.3) |
| F-12 | Slider circle substitution | `hitcircle.png` is used for `sliderstartcircle`/`sliderendcircle` when those are not skinned | DOC:OSU (§3.3, §3.4) |
| F-13 | Scorebar marker priority | `scorebar-marker.png` overrides `scorebar-ki`/`kidanger`/`kidanger2`; the ki family **requires** `scorebar-colour.png` to appear | DOC:IF (§7.11) |
| F-14 | Arrow overrides | `arrow-pause.png` / `arrow-warning.png`, if skinned, override `play-warningarrow.png` (v2.6+) | DOC:IF (§7.6); DOC:INI (§2.1) |
| F-15 | Ranking/pause retry interplay | `ranking-retry.png` overrides `pause-retry.png` on the ranking screen; `pause-replay.png` sits at 576px instead of 672px when `pause-retry.png` is unavailable | DOC:IF (§7.10, §7.14) |
| F-16 | Cursor trail modes | `cursormiddle.png` presence enables a longer `cursortrail`; lazer's disjoint-trail mode is decided by whether the **provider of `cursor`** lacks `cursormiddle` | DOC:IF (§7.3); DOC:FAQ (§9.8); REF:§9.1 (`LegacyCursorTrail.cs`) |
| F-17 | Menu snow fallback | `menu-snow.png` missing → the current game mode's small icon (`mode-*-small.png`) is used | DOC:IF (§7.1, §7.17) |
| F-18 | Catch comboburst substitution | v2.2−: `comboburst.png` is used for osu!catch; v2.3+: `comboburst-fruits.png` (osu! combobursts no longer used for catch) | DOC:CAT (§5.2); DOC:INI (§2.1) |
| F-19 | Taiko big→normal circle fallback | The big (finisher) circle piece falls back to the normal circle piece | REF:§9.2 (`LegacyCirclePiece.cs`) |
| F-20 | Mania tail→head→note fallback | Hold note tail falls back to the head image, then to the note image | REF:§8.3 (`LegacyHoldNoteTailPiece.cs`); DOC:MAN (§6.7: "by default the head notes are used instead") |
| F-21 | Mania default config synthesis | If no `[Mania]` config exists for the beatmap's column count, an empty default config is synthesised on demand and cached | REF:§8.2 (`LegacySkin.cs` `lookupForMania`) |
| F-22 | Mania legacy provision gate | Legacy mania components are provided only when the skin reports a `Version` config **and** a key image animation exists for column 0 | REF:§8.3 (`ManiaLegacySkinTransformer.cs` ctor) |
| F-23 | Ranking screen static preference | Hierarchy: 1) static image, 2) zeroth animation frame, 3) default image. **osu!mania exception:** 1) zeroth frame in the root directory, 2) static image in the root directory, 3) default; mania ignores `skin.ini` paths and uses only root-directory images | DOC:FAQ (§9.6); DOC:MAN (§6.1 notes) |
| F-24 | Transparent-image suppression | A fully transparent image with the element's filename **suppresses** the element (stops the chain) instead of falling back; documented recipes in §3.5 | DOC:FAQ (§9.8); INS:resolver.rs (`PresentTransparent`) |
| F-25 | Animation chain rules | First provider with frame 0 (or the static texture) is the retrieval source; frames stop at the first missing index; no cross-provider frame mixing; static fallback if no frames | REF:§5 (`LegacySkinExtensions.cs` `GetTextures`); INS:resolver.rs |
| F-26 | Sample universal fallback | Candidate order per §6.6 steps 1–5 (bank-qualified → basename → universal bare name), first hit wins, else null | REF:§6.2; INS:resolver.rs |
| F-27 | Particle gating | `particle50/100/300.png` require the corresponding `hit50/100/300.png` to be skinned; particle presence selects the new-style judgement piece over the old-style one | DOC:OSU (§3.6); REF:§9.1 (`LegacySkin.cs` `GetDrawableComponent`) |
| F-28 | Combo colour index fallback | Colour index is taken modulo the configured colour count (0-based); a missing lookup yields **white** at the call site; beatmap skins substitute `ComboIndexWithOffsets` (F-3) | REF:§7 (`LegacySkin.cs` `GetComboColour`; `IHasComboInformation.cs` `GetSkinComboColour`) |
| F-29 | nagoya combo colour fallback | nagoya uses index modulo available configured colours and falls back to **its own default list**, deliberately not the documented stable defaults (255,192,0),(0,202,0),(18,124,255),(242,24,57) — profile difference | INS:resolver.rs; audit context; DOC:INI (§2.3) for the documented defaults — CON C-7 |
| F-30 | Catch hit explosions | Lazer always uses the **default classic skin's** `scoreboard-explosion-1`/`scoreboard-explosion-2` textures (names intentionally swapped), not user-skin textures | REF:§9.3 (`LegacyHitExplosion.cs` `load`); REF:§10.12 — CON C-12 |
| F-31 | Built-in default skin configuration | `DefaultLegacySkin` force-sets `LegacyVersion = 2.7` + `IsLatestVersion`, `AllowSliderBallTint = true`, and a `SliderBall` colour of (2, 170, 255) | REF:§2 (`osu.Game/Skinning/DefaultLegacySkin.cs` `SetDefaultConfiguration`) |
| F-32 | nagoya default-skin guarantee scope | nagoya synthesizes fallback PNGs/WAVs for **registry assets only** (~60 representative logical assets); the guarantee does not cover the full catalogs in §4–§6 | INS:default_skin.rs, registry.rs; audit context |

---

## 9. UNKNOWN / CONFLICTING register

Every item where evidence is insufficient or sources disagree, with what would resolve it. Stable
actual-client resolution for all lab items requires the **macOS stable lab** (dev-host observation
is blocked, ADR-0012); procedures are referenced in `stable-behavioral-study.md` §9 and existing
lab evidence lives in `docs/verification/actual-client-report.md`.

### 9.1 CONFLICTING items

| ID | Topic | Positions | What would resolve it |
|---|---|---|---|
| C-1 | Interface element count | An earlier working extraction stated **158** (its breakdown sums to 160 and counts 31 mod icons); direct count of the pinned `wiki/Skinning/Interface/en.md` gives **161** element headings (32 mod icons) | Pinned wiki page is ground truth → **161** (this document uses 161) |
| C-2 | Sound file count wording | Appendix B: "107 unique sound filenames (incl. templated…)"; direct count: **110** unique mentioned names = **107 concrete** + 3 templates (`key-press-{n}.wav`, `comboburst-{n}.wav`, `applause-{g}.wav`) | Agree counting convention; this document lists all 110 rows and reports 107 concrete + 3 templates |
| C-3 | `[Colours]` key count | Appendix B: 18; catalog §2.3 table and pinned page: **17** | Recount; pinned page ground truth → 17 |
| C-4 | `[Mania]` key count | Appendix B: 59; catalog §2.6 table and pinned page: **61** | Recount; pinned page ground truth → 61 |
| C-5 | `AnimationFramerate` non-positive semantics | Wiki: `-1` = all frames in one second; lazer: missing/≤0 → `1000/frameCount` (1 s total); nagoya: ≤0 → fixed 60 fps | macOS lab: 3-frame animation with `AnimationFramerate` `-1`, `0`, `30`; measure per-frame duration |
| C-6 | Boolean value parsing | Wiki: exactly `0`/`1`; lazer: any non-zero integer accepted (`2` = true, ppy/osu#18579); nagoya: exactly `0`/`1` | Lab: skin.ini with value `2` on a bool key |
| C-7 | Combo colour semantics | Wiki wording (Combo1 "last combo"; notes: Combo2 appears first) + 4 documented defaults; lazer: append-in-file-order, 0-based modulo, `DEFAULT_COMBO_COLOURS`; nagoya: fixed 8 slots last-wins + own default list | Lab: skin with duplicate `Combo1` keys and 5 colours; record order, duplicates, and default colours used |
| C-8 | `HitCircleOverlap` default | Wiki `-2`; lazer `-2`; nagoya `0` | Lab: default skin.ini absent key; measure digit spacing; align nagoya default |
| C-9 | `sliderpoint10`/`sliderpoint30` mapping | Stable (per lazer code comment): `sliderpoint30` for heads/repeats, `sliderpoint10` for ticks; lazer: one texture per HitResult (`sliderpoint30`→LargeTickHit, `sliderpoint10`→SliderTailHit) (REF:§10.3) | Lab: v1.0 skin, slider with ticks + reverse arrows; record which image appears where |
| C-10 | Taiko strong-hit explosions | Stable requires a frame-perfect hit for the `k` explosion (per lazer comment); lazer shows it without that requirement (REF:§10.4) | Lab: taiko map with strong hits at varied timing accuracy |
| C-11 | Catch fruit texture naming | Wiki fruit names vs lazer mapping Pineapple→`fruit-apple`, Raspberry→`fruit-orange` (REF:§10.11) | Lab: catch convert beatmap containing pineapple/raspberry; record textures used |
| C-12 | Catch hit explosions | Wiki documents skinnable hit bursts generally; lazer always uses the default classic skin's `scoreboard-explosion-1/2`, ignoring user textures (REF:§10.12) | Lab: catch skin with custom hit bursts; record whether they appear |
| C-13 | Mania hit burst loop/rate | Wiki: fixed **looped** animation at 60 FPS; lazer: explicit `frameLength: 1000/20` (20 fps) (REF:§5, §8.3) | Lab: mania judgement animation; measure frame rate and looping |
| C-14 | `cursor-ripple` scale/opacity | Stable scaled to 50% size / 20% opacity (per lazer code comment); lazer deliberately does not apply this; wiki documents no size (REF:§10.2) | Lab: click ripple measurement against a known-size ripple image |
| C-15 | `ranking-replay.png` / `ranking-retry.png` version exclusivity | v1.0 changelog calls both "version exclusive"; Interface table lists `ranking-replay.png` as 1.0-only but `ranking-retry.png` as All (wiki-catalog §12.13) | Lab: v1.0 vs v2.x skins on the ranking screen |
| C-16 | `ComboBurstRandom` spelling | Wiki main page writes it without a trailing colon; Blank template writes `ComboBurstRandom:` (wiki-catalog §12.2) | Lab: both spellings; record which is parsed |
| C-17 | `CustomComboBurstSounds` type | Wiki: comma-split list of positive integers; nagoya: implemented as BOOL (INS:config.rs); lazer: verbatim string | Implementation decision + lab: list value vs `1` |
| C-18 | `HyperDashAfterImage` spelling | Wiki/lazer: `HyperDashAfterImage`; nagoya case-sensitive parser matches `HyperDashAfterimage` (INS:config.rs) | Align nagoya key string (or accept both spellings); lab verification |
| C-19 | Mania `ColumnWidth` default/scale | Wiki `30`; lazer `48` (30 × 1.6 `STABLE_MAGIC_SCALE_FACTOR`); nagoya `30` unscaled | Lab: measure rendered column pixel width for a default skin at a known resolution |
| C-20 | `NoteBodyStyle` enum/default | Wiki: values 0/1/2, default 1; lazer: enum {Stretch=0, RepeatTop=2, RepeatBottom=3, RepeatTopAndBottom=4}, `Repeat=1` excluded, default Stretch <2.5 / RepeatBottom ≥2.5 (REF:§10.1) | Lab: v2.4 vs v2.5 skins with hold notes; record body behaviour |
| C-21 | `Colour#`/`ColourLight#` index base | Main skin.ini page: `#` starts at **1**; Blank templates: start at **0**; lazer lookup: 1-based (`Colour{N+1}`) (wiki-catalog §12.3; REF:§8.2) | Lab: 4K skin with `Colour1`…`Colour4` vs `Colour0`…`Colour3`; record which columns are coloured |
| C-22 | `[Colours]` alpha handling | Wiki documents `R,G,B,A` formats without a per-section distinction; lazer silently ignores the 4th component in `[Colours]` but honours it in `[CatchTheBeat]`/`[Mania]` (REF:§10.5); nagoya matches the per-section policy | Lab: 4-component colour in each section; record rendered alpha |
| C-23 | "BMS suspected to be a bug" elements | Wiki marks No/(see notes) but flags the status as suspected-bug for 10 taiko elements (`taiko-glow`, `taiko-slider`, `taiko-slider-fail`, `taiko-bar-left`, `taiko-drum-inner/outer`, `taiko-bar-right`, `taiko-bar-right-glow`, taiko `spinner-circle`, `spinner-approachcircle`) and 3 Interface elements (`play-warningarrow`, `arrow-pause`, `arrow-warning`) (wiki-catalog §12.8) | Lab: beatmap-local skin containing each element; record whether it is picked up |
| C-24 | Inline `//` comments | Lazer strips inline comments; nagoya strips full-line comments only; wiki Blank template implies full-line `//` prefix | Lab: skin.ini with an inline comment after a value |
| C-25 | Blank-template `KeyFlipWhenUpsideDown` colon | Every keycount template writes the line once without a trailing colon, unlike all other keys (wiki-catalog §12.4) | Lab: both spellings in a `[Mania]` block |

### 9.2 UNKNOWN items

| ID | Topic | Why unknown | What would resolve it |
|---|---|---|---|
| U-1 | `arrow-generic.png` | Named in the v2.6 changelog but has **no element entry** on the Interface page (wiki-catalog §12.1) | Lab: skin containing `arrow-generic.png`; record where (if anywhere) it is used |
| U-2 | `cursor-ripple.png` beatmap-skinnability | Wiki lists BMS as "unknown" — the only element with this value (wiki-catalog §12.9) | Lab: beatmap-local `cursor-ripple.png` |
| U-3 | Looping behaviour of most animated elements | Wiki documents looping only for Interface hit bursts (no loop), mania hit bursts (looped), `taiko-slider*` (seamless scroll), and looped samples (wiki-catalog §12.10) | Lab: per-element observation of animation end state |
| U-4 | `[Mania]` defaults | Wiki marks `ScorePosition`, `ComboPosition`, `JudgementLine`, `SplitStages`, all column-indexed flip/style keys, and all image-path keys as n/d; `LightFramePerSecond` default explicitly "unknown" (lazer: 60, ≤0→24) (wiki-catalog §12.11) | Lab: default mania stage measurements; compare with lazer defaults (REF:§8.1) |
| U-5 | 800px HD threshold, lazer side | Documented for stable (DOC:FAQ §9.5); no counterpart in the pinned lazer tree (framework-EXTERNAL) | Lab: resolution sweep around 800px height on the macOS host |
| U-6 | Resource-name case sensitivity on stable | nagoya lookup is exact-case; Windows stable is case-insensitive (filesystem) — host-dependent, unresolved (audit context) | Lab: mixed-case filenames on Windows and macOS hosts |
| U-7 | Stable inline-comment behavior | See C-24; stable itself unverified | Lab (same test) |
| U-8 | Stable custom sample bank suffix semantics | Candidate filtering/universal fallback established only for lazer (REF:§6.2); pinned wiki documents only bank mapping notation and wav>mp3>ogg | Lab: beatmap with custom-bank samples (`{bank}-{name}{suffix}`) |
| U-9 | `pause-hover.wav` usage | Usage cell blank on the wiki Sounds page (wiki-catalog §12.12) | Lab: hover each pause-menu button; record which sample plays |
| U-10 | Skin version coverage gaps | Changelog jumps 1.0 → 2.0 with no 1.x intermediates documented (wiki-catalog §12.13) | Historical clients/archive research; out of scope for this catalog |
| U-11 | History-page typos | `volume-bar.png` entry headed `volume-bg.png`; `volume-bg.png-effect` image is `volume-bg-effect.png`; page flagged `needs_cleanup` (wiki-catalog §12.6) — removed elements, no longer in use | None needed for current-format work; noted for completeness |
| U-12 | Interlaced PNG support | nagoya rejects interlaced PNGs as unsupported; stable supports them (audit context) — potential compat gap | Implementation fix + lab: interlaced test PNG per element class |
| U-13 | Transparency detection breadth | nagoya detects transparency only in 8-bit RGBA/grayscale+alpha PNGs; palette/tRNS/16-bit treated as not-transparent (INS:image.rs) | Implementation fix + lab: palette/tRNS transparent suppression test |
| U-14 | `.osk` root-folder stripping | Lazer importer normalizes package layout; nagoya requires `skin.ini` at package root (INS:package.rs vs REF:Appendix) | Implementation decision; lab: .osk with a single top-level folder |
| U-15 | Pippidon in the lazer reference | No pippidon citations exist in the pinned reference tree; BPM-dependent rate is DOCUMENTED only (DOC:TAI §4.1) | Check current ppy/osu; lab: pippidon frame timing vs BPM |
| U-16 | Lazer lookup of `SpinnerFadePlayfield`, `SongSelectActiveText`/`InactiveText`, `ColourKeyWarning`, `ColourHold` | Keys are wiki-documented but absent from the pinned reference's lookup enums | Check current ppy/osu; lab per key |
| U-17 | `mania-noteSH` heading typo | Heading written without `.png`; image link and animation name imply `mania-noteSH.png` (wiki-catalog §12.7) | Treat as `mania-noteSH.png` (this document does); no lab needed |
| U-18 | Combo colour numbering wording | Wiki question texts label Combo1 "last combo"/Combo2 "first combo" while the same page's notes state the opposite order (wiki `Skinning/skin.ini` `[Colours]`) | Lab: multi-combo map; record colour order (see C-7) |
| U-19 | Stable verification of all of the above | Stable actual-client observation is **BLOCKED on the Linux dev host** (ADR-0012: Wine AccessViolation crashes); the working stable lab is a separate macOS host | Execute the macOS lab procedures (`stable-behavioral-study.md` §9; `docs/verification/macos-stable-environment.md`) and record results in `docs/verification/actual-client-report.md` |

---

## 10. Phase II evidence update (2026-12-21)

Binary metadata evidence acquired with REA (`binary-evidence-index.md`)
corroborates the catalog and adds field/type detail without recovering
encrypted strings or code. Stable runtime observations are host-specific
(macOS/Wine) and do not override binary evidence.

### 10.1 New BINARY-INSPECTED facts relevant to the catalog

- `Skin.AllowTransparentColours` (`bool`) and `SkinOsu.TriangleColours`
  exist in the stable assembly; their INI key spellings and semantics are
  **UNKNOWN** (encrypted strings). Catalog §7 does not claim them as
  documented keys.
- `SkinOsu.ComboSoundBursts` is a generic collection of integers, not a
  boolean — corroborates the documented `CustomComboBurstSounds` list type
  and Nagoya gap GAP-P08.
- `SkinOsu.Version` is `r8` (double) with a separate `isLatestVersion`
  flag — corroborates numeric version parsing and the special `latest`
  semantics.
- `SkinMania` fields for `ColumnWidth`, `ColumnSpacing`,
  `ColumnLineWidth`, `LightingNWidth`, `LightingLWidth` are generic
  collections of floats; `SplitStagesFromSkin`, `flip`, and
  `noteBodyStyle` are optional-value maps; `Columns`, `imageMap`,
  `colours` are additional readable fields. This supports the catalog's
  per-keycount/per-column breadth and flags that these settings are
  keyed collections rather than flat scalars.
- `SkinFruits` exposes three colour fields (`ColourHyperDash`,
  `colourHyperDashAfterImage`, `colourHyperDashFruit`), corroborating the
  three `[CatchTheBeat]` colour keys; exact optional/alpha behavior is
  still behavior-level UNKNOWN.
- Enum members confirmed by REA (`SampleSet`, `ComboBurstStyle`,
  `ManiaNoteBodyStyle`, `ManiaSpecialStyle`, `SliderStyle`, `LoopTypes`,
  `Origins`) match the catalog; numeric values remain from the
  supplementary metadata reader / prior INSPECTED-STABLE record.

### 10.2 Resolution status for catalog UNKNOWN/CONFLICTING items

| Item | Phase II status |
|---|---|
| C-5 / U-3 animation timing | Positive integer `AnimationFramerate: 1` with three contiguous frames observed cycling R/G/B at ~0.9 s sampled interval per frame on macOS/Wine (F12). Host-specific; reference `1000/rate` remains REFERENCE; non-positive-rate stable behavior remains UNKNOWN. |
| C-7 / U-18 combo colour list model | macOS/Wine F10 (Combo2 first, Combo1 duplicate, white hitcircle) showed first-object tint green = slot last-wins model; matches prior macOS Stable F02 observation. Lazer reference appends; stable Windows/contract remains UNKNOWN because strings/parser behavior are not readable in binary. Keep profile-selectable. |
| C-24 / U-7 inline `//` comments | macOS/Wine F11 (`Combo2: 0,255,0 // comment`) parsed Combo2 (first-object green); reference strips inline comments. Stable contract still recorded as RUNTIME-OBSERVED host-specific; strict profile keeps full-line-only until Windows/binary evidence. |
| U-13 transparency detection breadth | Palette+tRNS fully transparent hitcircle/approachcircle observed suppressed with no fallback in F13 on macOS/Wine; Nagoya still needs palette/16-bit detection (GAP-R12). |
| U-14 `.osk` root-folder | Still UNKNOWN; not tested by Phase II runtime probes. |
| C-1/C-2/C-3/C-4 counts | Remaining documentation inconsistencies fixed in Phase II: Interface = 161 (32 mod icons), Sounds = 107 concrete + 3 templates (110 rows), `[Colours]` = 17 keys, `[Mania]` = 61 keys. |
| U-19 stable verification | Partial: macOS/Wine F10–F14 executed; audio, mania gameplay, Windows-target differences, and many screen families remain NOT TESTED/BLOCKED. |

### 10.3 Catalog consistency fixes

- `skin-screen-coverage.md` / `skin-screen-compatibility-matrix.md` /
  `skin-implementation-gap-analysis.md` / `skin-compatibility.md` now use
  **161 Interface elements (32 mod icons)** and **107 concrete + 3
  template sounds** consistently with this catalog.
- No element table rows were removed or downgraded; the Phase II binary
  findings are additive.

---

*Catalog completeness: §4.1 osu! 47 rows, §4.2 osu!taiko 32 rows, §4.3 osu!catch 18 rows, §4.4
osu!mania 33 rows, §5 Interface 161 rows, §6 Sounds 110 rows (107 concrete filenames + 3
templates), §7 104 skin.ini keys. Counts verified by direct count of the pinned wiki pages;
the earlier working-count discrepancies are registered as C-1…C-4 in §9.*

