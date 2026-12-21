# Legacy skin screen coverage — full-client customization surface vs. the current nagoya implementation

Research deliverable, branch `research/stable-skinning` (base `feat/client-foundation` @ `674bb4b`).
Companion documents: `skin-screen-compatibility-matrix.md` (per-family support matrix),
`skinning.md` / `skin-compatibility.md` (format spec and conformance plan),
`stable-behavioral-study.md` (stable UX/timing study).

## 0. Purpose, evidence scheme, sources, and honest status

### 0.1 Purpose

The mission's extended scope requires **full-client** (not just gameplay) legacy skin
customization research across: startup and main menu; song selection; gameplay across all
four rulesets; pause and fail overlays; ranking and results; replay playback; multiplayer;
settings and skin selection; and global UI resources (notifications, cursors, fonts,
sounds). This document enumerates, **per screen/state**, every customization element
documented in the pinned public wiki (filenames, formats, anchors, sizes as public format
data), and classifies each element's support **relative to the current nagoya
implementation**, honestly. It is a coverage map, not a claim of support: the current
implementation renders only gameplay hit circles headlessly (section 0.5).

No proprietary screen designs or artwork are reproduced; only functional resource
contracts (filenames, formats, anchors, suggested sizes) from public format documentation.

### 0.2 Evidence labels (scheme aligned with `skin-implementation-gap-analysis.md` §1)

| Label | Meaning |
| :-- | :-- |
| **OBSERVED** | Actual-client laboratory observation that already exists in `docs/verification/` (row cited). Used in this document **only** for screen-reachability facts; never for skin-element behavior (see 0.4). |
| **INSPECTED** | Authorized inspection of the nagoya implementation (`crates/nagoya-client-skin/src/*.rs`, `crates/nagoya-client-render/src/*.rs`); audited state in `skin-implementation-gap-analysis.md`. |
| **DOCUMENTED** | Public osu! wiki, pinned clone commit `f7a76278` (page path cited via the `DOC §n` map in §0.3). Community-documented, not primary-source-verified for closed-source stable. |
| **REFERENCE** | Pinned open-source reference ppy/osu @ `88a1332` (MIT), cited `file:symbol` via the `REF L§n` map in §0.3. Establishes **lazer** behavior only, not automatically stable. |
| **INFERRED** | Reasoned from the above; not verified. |
| **UNKNOWN** | No evidence available; a verification procedure is defined instead. |
| **CONFLICTING** | Wiki and reference (or two wiki statements) disagree; both described. |

Existing repo labels map: OBSERVED-PUB → DOCUMENTED, OBSERVED-REF → REFERENCE,
UNRESOLVED → UNKNOWN/OPEN.

### 0.3 Citation shorthand used in the tables

| Shorthand | Resolves to |
| :-- | :-- |
| `DOC §n` | DOCUMENTED — section `n` of the pinned wiki Skinning extraction, resolving to these pinned-clone page paths (clone root `tools/client-lab/work/wiki/`, git-ignored): §2 = `wiki/Skinning/skin.ini/en.md`, §3 = `wiki/Skinning/osu!/en.md`, §4 = `wiki/Skinning/osu!taiko/en.md`, §5 = `wiki/Skinning/osu!catch/en.md`, §6 = `wiki/Skinning/osu!mania/en.md`, §7 = `wiki/Skinning/Interface/en.md`, §8 = `wiki/Skinning/Sounds/en.md`, §9 = `wiki/Skinning/FAQ/en.md`, §10 = `wiki/Skinning/History/en.md`. Sub-section numbers (e.g. §7.10) follow the source page's table order; all substantive values are inline in this document's rows. |
| `DOC CI` | DOCUMENTED — `wiki/Client/Interface/en.md` (client screen descriptions, same pinned clone). |
| `REF L§n` | REFERENCE — section `n` of the ppy/osu @ `88a1332` reference inspection; resolves through the section map in `skin-resource-catalog.md` §2.2 (§1 parsing, §2 versions, §3 config keys, §4 texture lookup, §5 animation, §6 samples, §7 colours, §8 mania, §9 ruleset element lists, §10 wiki conflicts, App. importer), with `file:symbol` citations also named inline in cells. |
| `INS <path>` | INSPECTED — nagoya crate file; audited state in `skin-implementation-gap-analysis.md`. |
| `OBS V:<row>` | OBSERVED — `docs/verification/actual-client-report.md`, cited row/section. |
| `CONF` | CONFLICTING — both positions stated in the cell or in prose. |

### 0.4 Honest status — stable actual-client observation

- **Stable actual-client observation is BLOCKED on the Linux dev host** (ADR-0012: ~50% of
  launches die with `System.AccessViolationException` in osu!'s obfuscated module
  initializer under Wine; XTEST does not generate XI2 events so mouse input never reaches
  the client and GUI login could not be driven) — `docs/verification/actual-client-report.md`,
  "osu!stable (actual client)" section and "Known environmental blockers".
- **The working stable lab is a separate macOS host** (Apple M5, macOS 27.2.1, Whisky
  4.8.11 / Wine 11.19, client `Stable40` build `b20261118.1`; tooling
  `tools/osu-stable-opener-macos/` + `tools/client-lab/macos/`) —
  `docs/verification/actual-client-report.md` v0.4.2 section and
  `docs/verification/macos-stable-environment.md`.
- **Historical v0.4.2 OBSERVED evidence below concerns screen reachability with the default skin.**
  Specifically:
  - main menu reached and rendered (OCR detects menu/login texts) [OBSERVED — V: v0.4.2 acceptance row 4];
  - synthetic beatmap import + song-select metadata rendering [OBSERVED — V: row 20];
  - song-select leaderboard rendering (lab-seeded synthetic rows) [OBSERVED — V: row 21];
  - gameplay rendering, mouse + keyboard play, completion, results screen [OBSERVED — V: row 22];
  - notification rendering ("Welcome to Nagoya.") [OBSERVED — V: row 6];
  - audio playback **NOT TESTED** (manual listening required) [V: row 18];
  - stable score submission was **BLOCKED at v0.4.2** [V: row 23]; the v0.4.3
    actual-client report records successful live submissions and replay retrieval.
- **Separate macOS v0.4.3 skin evidence:** the [client skin conformance report](../../verification/client-skin-conformance.md)
  records actual Stable/Lazer observations using original diagnostic fixtures (F00–F09,
  including F02b and F04b). Covered subsets include loading, cursor/circle selection,
  duplicate combo colors, explicit HD selection, animation gaps, static fallback,
  malformed PNG fallback and transparent suppression. Audio and mania gameplay remain
  untested. See the companion matrix for partial-observation cross-references.
- **Scope of these tables:** the broader screen-specific procedures below remain
  NOT TESTED as written; the Mac F-series observations do not verify all element
  families or promote Nagoya S1 coverage to S2/S3. REFERENCE claims describe lazer,
  not stable; wiki/reference disagreements are marked CONFLICTING.

### 0.5 Current nagoya implementation (audited) — summary [INSPECTED]

Full detail: `skin-implementation-gap-analysis.md` (committed).

- `nagoya-client-skin`: bounded `skin.ini` parser (`config.rs`; sections
  `[General]`/`[Colours]`/`[Fonts]`/`[CatchTheBeat]`/`[Mania]`), `.osk`/directory package
  import with security limits (`package.rs`), a **representative** logical-asset registry of
  ~60 assets (`registry.rs` — its own module doc lists the documented gaps: old spinner
  family, particles, selection/ranking elements, per-element origin/anchor/blend/size
  metadata, taiko bar/drum/roll breadth, full `fruit-*` list, mania hold/stage breadth,
  per-element version ranges), provider-chain resolver with `@2x` handling, animation-frame
  enumeration, `PresentTransparent` suppression and sample banks (`resolver.rs`),
  synthesized default skin (`default_skin.rs`), generation-based switching (`manager.rs`),
  and deterministic F00–F11 fixture families with 49 passing conformance tests
  (`fixtures.rs`, `tests/conformance.rs`).
- `nagoya-client-render`: **headless `RecordingRenderer` only** (no GPU backend);
  `snapshot_to_commands` maps **only hit circles + approach circles** with combo-colour
  tints. No sliders/spinners/holds/HUD/text/pause/ranking rendering.
- Not implemented anywhere yet: version gates on element semantics; beatmap-local skin
  provider; cursor rendering/trail/ripple; **any screen outside gameplay circles**
  (menus, song select, pause, results, ranking); skin selection UI; LRU caches; skin-sample
  volume config, layered-hitsound and custom-sample-bank gameplay wiring.
- Registry coverage vs. the documented catalogs (element-level, [INSPECTED —
  `crates/nagoya-client-skin/src/registry.rs`]): of the 47 documented osu! page elements,
  32 have registry/programmatic representation; of the 161 Interface elements, 20
  (4 interface representatives `pause-overlay`/`fail-background`/`scorebar-bg`/
  `scorebar-colour`, 10 programmatic `score-0..9` digits, 6 of 7 `hit*` bursts — `hit100k`
  is absent); of 32 taiko elements, 6 name-matching representatives plus 3 `pippidon-*`
  entries whose registry names **do not match** the documented filenames; of 18 catch
  elements, 2 name-matching (`fruit-ryuuta`, `comboburst-fruits`) plus `catcher-*` and
  `hyperdash*` entries that do not match documented filenames; of 33 mania elements, 9
  name-matching representatives. **Representation ≠ rendering**: only `hitcircle` and
  `approachcircle` are mapped by the renderer.

### 0.6 Support classification (relative to the current implementation)

| Class | Definition |
| :-- | :-- |
| **Supported** | Implemented end-to-end in the current tree: parsed/resolved **and** mapped by the renderer, with conformance fixtures passing. Currently only osu! `hitcircle` + `approachcircle` (headless). |
| **Partial** | Asset/config resolution exists (registry entry, resolver behavior, default-skin fallback, or parsed `skin.ini` key) but there is no render path, no consuming screen, or the implementation deliberately differs from the documented/reference contract (profile difference stated). |
| **Unsupported** | Not present in the registry/parser/renderer; no code path handles the element. |
| **Unverified** | The customization surface itself lacks a documented contract (or existing evidence is host-dependent), so no support claim can be made in either direction. |

### 0.7 Element tags used below

- **[gameplay]** — affects gameplay readability/fairness (hit objects, judgements, HUD,
  countdown, timing lines).
- **[cosmetic]** — visual chrome only.
- **[lazer-only]** — documented as having **no effect in osu!stable**.
- **[removed]** — listed on the wiki History page as no longer in use/skinnable.

---

## 1. Startup and loading

**Screen contract.** The client starts, shows a welcome element, and loads the selected
skin; missing elements fall back to default images [DOC §9.1]. The skin reload shortcut is
`Ctrl`+`Alt`+`Shift`+`S` [DOC §9.1]. A skin folder named `User` always uses the latest skin
version regardless of `skin.ini` [DOC §2.1]. Resolution/fallback at load time: the provider
chain is beatmap → user → default [INS `resolver.rs`; REF L§4.3 for lazer's chaining].

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `welcome_text.png` | Shown upon starting the client; folds out/expands, then fades out. osu!supporter required. [cosmetic] | — | Centre · — | No | All | DOC §7.1 | U |
| `welcome.wav` | Starting the client. Supporter required to modify; disabled by unchecking "osu! music theme" in Options. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| `seeya.wav` | Closing the client. Same supporter/option notes. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| skin load + fallback itself | Selected skin loaded at startup/selection; missing elements fall back to defaults | `Version`, `Name`, `Author` | — | — | `latest` if no `skin.ini`; `1.0` if ini present without `Version` | DOC §2.1, §9.1; REF L§2 | P (package import + manager switching exist [INS `package.rs`/`manager.rs`]; no startup screen) |

**Nagoya status:** Unsupported as a screen (no startup/loading UI exists [INS audit]);
the skin loading mechanism itself is Partial (import + generation-based switching exist and
are fixture-tested F00/F01/F02/F10/F11 [INS `fixtures.rs`]).

**Verification procedure (macOS stable lab):** generate `f00-empty-ini`, `f01-no-ini`,
`f02-v1.0`/`f02-v2.0`/`f02-latest` packages with
`python3 tools/client-lab/scripts/skin-lab.py generate <out-dir> <families>`; install the
`.osk` into the client's skin folder, select it in Options, cold-launch via
`tools/client-lab/macos/lab.py` (opener `qualify --runs 3 --login` pattern, V: v0.4.2
"Reproducibility"), screenshot-probe the `welcome_text.png` marker pixel (skin-lab.py
encodes identity in the top-left pixel + dimensions), and reload via `Ctrl+Alt+Shift+S`.
Record client version, server commit, steps, expected, observed per
`docs/manual-verification.md`; write results to `docs/verification/actual-client-report.md`.
*Fixture gap:* no skin-lab.py family yet emits `welcome_text.png`/`welcome.wav` — a new
family (proposed `f12-startup`) is required.

---

## 2. Main menu

**Screen contract.** Functional description of the screen (cookie, Play/Edit/Options/Exit,
tips, jukebox, chat toggle, user panel) is in `wiki/Client/Interface/en.md` [DOC CI]. The
background is "cover"-positioned (fills width/height keeping aspect ratio, cropping
overflow) and doubles as the playfield when a beatmap has no background [DOC §7.1].
HD (`@2x`) variants apply from 800 px window height upward [DOC §9.5].

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `menu-background.jpg` | Main menu background; overrides the default cycle for supporter users; drag-and-drop of an image onto the game overwrites the skin's file; seasonal option affects visibility (`Always` overrides; `Sometimes` overrides while in active use); also used as playfield if the beatmap has no background. **`.jpg` extension only** (transparent becomes black). [cosmetic] | — | Centre · 1366x768 | No | All | DOC §7.1 | U |
| `welcome_text.png` | Also shown at startup (section 1). [cosmetic] | — | Centre · — | No | All | DOC §7.1 | U |
| `menu-snow.png` | Seasonal snow; if not skinned, the current mode's small icon is used instead; must be enabled in Options (may be forcibly enabled during Christmas). [cosmetic] | — | Centre · 32x32, Additive | No | All | DOC §7.1 | U |
| `button-left.png` | Shared button chrome, left piece; tinting varies by button state. [cosmetic] | — | Top Right · same height as other pieces, Multiplicative | No | All | DOC §7.2 | U |
| `button-middle.png` | Shared button chrome, middle piece; stretched to needed width. [cosmetic] | — | Top · same height, Multiplicative | No | All | DOC §7.2 | U |
| `button-right.png` | Shared button chrome, right piece. [cosmetic] | — | Top Left · same height, Multiplicative | No | All | DOC §7.2 | U |
| `MenuGlow` colour | Spectrum bars around the osu! cookie. osu!supporter required. [cosmetic] | `[Colours] MenuGlow` (default `0,78,155`) | — | — | All | DOC §2.3 | U (key missing [INS `config.rs`]) |
| `star2.png` | Cursor particles (lazer reachable via `Menu/fountain-star` rename); also song select/kiai/combobursts (sections 3, 4, 14). [cosmetic] | `StarBreakAdditive` (breaks) | Centre · 24x24, Additive | No | All | DOC §7.16; REF L§4.1, L§9.1 | U |
| cursor family | Cursor renders on all screens (section 14). [cosmetic] | `CursorCentre/Expand/Rotate/TrailRotate` | Centre | No | All | DOC §7.3 | U (family absent from registry [INS audit]) |
| `heartbeat.wav` | Cursor hovers over the osu! cookie. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| `menu-play-click.wav` / `menu-play-hover.wav`, `menu-edit-click/hover.wav`, `menu-options-click/hover.wav`, `menu-exit-click/hover.wav`, `menu-freeplay-click/hover.wav` (Solo), `menu-multiplayer-click/hover.wav`, `menu-direct-click/hover.wav`, `menu-back-click/hover.wav` | Main-menu button click/hover. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| `menuhit.wav` | Confirming a selection that switches screens. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| `back-button-click.wav` / `back-button-hover.wav`, `click-short.wav`, `click-short-confirm.wav`, `select-expand.wav`, `shutter.wav` | Generic UI click/hover/confirm/expand/screenshot. [cosmetic] | — | — | — | All | DOC §8.1 | U |
| `menu-osu.png` | Seen at end of failed replay/spectating; **removed from being skinnable** (considered a bug). [removed] | — | Centre | No | All | DOC §10.1 | U (n/a — removed) |
| `playfield.png` | **Removed**; replaced by `menu-background.jpg`. [removed] | — | Centre · 1366x768 | No | All | DOC §10.1 | U (n/a — removed) |
| `menu-charts-click.wav` / `menu-charts-hover.wav` | Charts button samples. [removed] | — | — | — | — | DOC §10.1 | U (n/a — removed) |
| jukebox buttons, tips, ppy logo, connection indicator, user panel, chat overlay | Described functionally [DOC CI]; **no skin elements documented** in the pinned catalog | — | — | — | — | UNKNOWN | V |

**Nagoya status:** Unsupported — no main-menu screen exists and the registry contains no
menu/button elements [INS audit, `registry.rs`].

**Verification procedure (macOS stable lab):** new skin-lab.py family (proposed
`f13-menu`) emitting marker `menu-background.jpg` (note: JPG, so marker identity must be
encoded via dimensions/content hash rather than exact pixels), `menu-snow.png`,
`button-*.png`, and tone WAVs for the menu sounds (frequency-identifiable per skin-lab.py
design). Install skin, cold launch, probe the background region and button chrome in
screenshots; hover/click Play/Options/Exit via the lab's CGEvent input (V: v0.4.2 row 5)
and record which tone plays (audio capture is currently NOT TESTED — V: row 18 — so sound
rows additionally require a manual listening pass). Record per `docs/manual-verification.md`.

---

## 3. Song select (incl. mode select, mod selection, user panel, chat overlay)

**Screen contract.** Functional description: `wiki/Client/Interface/en.md` "Song select"
[DOC CI]. Resolution behavior: `songselect-top.png` repeats its rightmost pixels from a
resolution-dependent starting point; `songselect-bottom.png` stretches to 100% of screen
width (making it too tall blocks mouse clicks on elements below) [DOC §7.16]. Selection
buttons change anchor between v1.0 (Top Left, 87 px from bottom) and v2.0+ (Bottom Left)
[DOC §7.16, §2.1]. Small ranking grades appear on song-select panels with origin Left
[DOC §7.13].

### 3.1 Chrome and selection buttons

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `songselect-top.png` | Top bar; rightmost few pixels repeat from a resolution-dependent point, layered below the initial asset. [cosmetic] | — | Top Left · — | No | All | DOC §7.16 | U |
| `songselect-bottom.png` | Bottom bar; stretches to 100% screen width. [cosmetic] | — | Bottom Left · — | No | All | DOC §7.16 | U |
| `selection-tab.png` | Group/sort tabs; 4–5 tabs depending on window size. [cosmetic] | — | Top Left · 142x24, Multiplicative | No | All | DOC §7.16 | U |
| `menu-back.png` | Back button; **overrides the native back button everywhere except Options**. [cosmetic] | — | Bottom Left · 200x214 | Yes — `menu-back-{n}.png` | All | DOC §7.16 | U |
| `selection-mode.png` / `selection-mode-over.png` | Mode button + hover state. [cosmetic] | — | v1.0 Top Left 92x87 (87 px from bottom); v2.0+ Bottom Left 92x90 | No | 1.0 / 2.0+ | DOC §7.16 | U |
| `selection-mods.png` / `selection-mods-over.png` | Mods button + hover. [cosmetic] | — | v1.0 77x87; v2.0+ 77x90 (anchors as above) | No | 1.0 / 2.0+ | DOC §7.16 | U |
| `selection-random.png` / `selection-random-over.png` | Random button + hover. [cosmetic] | — | v1.0 77x87; v2.0+ 77x90 | No | 1.0 / 2.0+ | DOC §7.16 | U |
| `selection-options.png` / `selection-options-over.png` | Beatmap-options button + hover. [cosmetic] | — | v1.0 77x87; v2.0+ 77x90 | No | 1.0 / 2.0+ | DOC §7.16 | U |
| `selection-selectoptions.png` / `selection-selectoptions-over.png` | Beatmap options menu opener. [removed] | — | n/d | No | n/d | DOC §10.1 | U (n/a — removed) |

### 3.2 Panels, ratings, and colours

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `menu-button-background.png` | Scoreboards in song select, beatmap difficulty button, in-play left scoreboards, and the selected-beatmap button while waiting in a multiplayer room; v2.2+ thumbnails (enabled in Options): 115x85 at 9 px from the left image border; tinting varies by button state. [cosmetic] | — | Bottom Left · min 690x85, Multiplicative | No | thumbnails 2.2+ | DOC §7.16, §2.1 | U |
| `star.png` | Difficulty star ratings; tinting depends on `menu-button-background.png` state. [cosmetic] | — | Centre · 50x50, Multiplicative | No | v2.2+ scales the last star down; v2.1- crops it | DOC §7.16, §2.1 | U |
| `star2.png` | Stars flying right-to-left in song select (also cursor/kiai/comboburst). [cosmetic] | `StarBreakAdditive` | Centre · 24x24, Additive | No | All | DOC §7.16 | U |
| `rank-forum.png` | Forum/quick-access icon; pixels outside the square are cut off. [cosmetic] | — | Centre · 25x25 | No | All | DOC §7.16 | U |
| `ranking-XH-small.png`, `ranking-X-small.png`, `ranking-SH-small.png`, `ranking-S-small.png`, `ranking-A-small.png`, `ranking-B-small.png`, `ranking-C-small.png`, `ranking-D-small.png` | Small grades on song-select panels (origin Left here; Centre on breaks/user scores). Beatmap-skinnable. [cosmetic] | — | (varies) · 34x40 | No | All | DOC §7.13 | U |
| `SongSelectActiveText` / `SongSelectInactiveText` colours | Tint of active / inactive panel text (defaults `0,0,0` / `255,255,255`). [cosmetic] | `[Colours]` keys | — | — | All | DOC §2.3 | U (keys missing [INS `config.rs`]) |

### 3.3 Mode select overlay (click `selection-mode.png`)

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `mode-osu.png`, `mode-taiko.png`, `mode-fruits.png`, `mode-mania.png` | Flash in the centre of song select with the song's BPM when the mode is selected. [cosmetic] | Centre · 256x256, Additive | No | All | DOC §7.17 | U |
| `mode-osu-med.png`, `mode-taiko-med.png`, `mode-fruits-med.png`, `mode-mania-med.png` | Inside the game-mode selection dropdown. [cosmetic] | Centre · 128x128, Normal | No | All | DOC §7.17 | U |
| `mode-osu-small.png`, `mode-taiko-small.png`, `mode-fruits-small.png`, `mode-mania-small.png` | On top of `selection-mode.png`; also the `menu-snow.png` fallback. [cosmetic] | Centre · 32x32, Additive | No | All | DOC §7.17 | U |

### 3.4 Mod selection screen (F1)

All mod icons share: Normal blend, Centre origin, suggested SD 64x64, beatmap-skinnable,
not animatable [DOC §7.4]. [cosmetic] (mod state feedback). All **Unsupported** in nagoya
(no registry entries) [INS `registry.rs`]. Evidence for every row: DOC §7.4.

`selection-mod-autoplay.png`, `selection-mod-cinema.png` (click Auto to see),
`selection-mod-doubletime.png`, `selection-mod-easy.png`, `selection-mod-fadein.png`
(osu!mania-specific), `selection-mod-flashlight.png`, `selection-mod-halftime.png`,
`selection-mod-hardrock.png`, `selection-mod-hidden.png` (mania: click Fade In),
`selection-mod-key1.png`, `selection-mod-key2.png`, `selection-mod-key3.png`,
`selection-mod-key4.png`, `selection-mod-key5.png`, `selection-mod-key6.png`,
`selection-mod-key7.png`, `selection-mod-key8.png`, `selection-mod-key9.png` (mania xK mods),
`selection-mod-keycoop.png` (mania), `selection-mod-mirror.png` (mania),
`selection-mod-nightcore.png` (click Double Time), `selection-mod-nofail.png`,
`selection-mod-perfect.png` (click Sudden Death), `selection-mod-random.png` (mania),
`selection-mod-relax.png` (osu!/taiko/catch), `selection-mod-relax2.png` (osu! Autopilot),
`selection-mod-scorev2.png`, `selection-mod-spunout.png` (osu!),
`selection-mod-suddendeath.png`, `selection-mod-target.png` (cuttingedge stream only,
osu!), `selection-mod-freemodallowed.png` (**no in-game image**; play indicator only),
`selection-mod-touchdevice.png` (**no in-game image**; touchscreen play indicator).

(Count note: the §7.4 table enumerates 32 rows; an earlier working count listed the
family as 32 of 161 Interface elements — the Phase II recount resolved the earlier discrepancy, recorded here rather
than resolved; the pinned wiki page is ground truth, see `skin-resource-catalog.md` §9 C-1.)

Mod checkbox sounds: `check-on.wav` / `check-off.wav` [DOC §8.1] — Unsupported.

### 3.5 User panel and chat overlay

The user panel (profile click → user options) and the chat overlay (F8/F9) are described
functionally [DOC CI]; **no skin elements for either are documented** in the pinned
Skinning catalog [UNKNOWN]. Chat *input* does use skinnable key sounds: `key-press-{n}.wav`
(n = 1/2/3/4), `key-confirm.wav` (send), `key-delete.wav`, `key-movement.wav`,
`click-close.wav` (close tab), `click-short-confirm.wav` (open/close chat, switch tabs)
[DOC §8.1] — all Unsupported in nagoya. Classification: **Unverified** for the panel/overlay
visuals; the sound contract is DOCUMENTED but unimplemented.

### 3.6 Song-select sounds

`select-expand.wav` (entering song select, selecting a beatmap, opening dropdowns/chat
tabs), `select-difficulty.wav` (selecting a difficulty), `menuclick.wav` (hovering
difficulties), `menuback.wav` (back/previous screen), `back-button-click/hover.wav`,
`click-short.wav` [DOC §8.1] — all Unsupported (no interface-sound wiring [INS audit]).

**Nagoya status (whole screen):** Unsupported — no song-select screen exists [INS audit].

**Verification procedure (macOS stable lab):** proposed skin-lab.py family `f14-songselect`
(marker PNGs for the §3.1–3.4 filenames + tone WAVs). Install skin, drive the lab's
existing song-select flow (synthetic beatmap set 9101 import already PASS — OBSERVED V:
row 20; leaderboard rendering PASS — OBSERVED V: row 21), screenshot-probe markers on the
top/bottom bars, selection buttons, mode dropdown (click `selection-mode`), and mod screen
(F1); toggle each mod icon and probe. Record per `docs/manual-verification.md`.

---

## 4. Gameplay — osu!

**Screen contract.** The playfield is based on 1024x768 (4:3); images are rescaled to fit
the playfield or repositioned per aspect ratio at other resolutions [DOC §9.3]. HD `@2x`
sprites apply from 800 px height [DOC §9.5]. Provider chain beatmap → user → default with
per-provider `@2x`-then-SD lookup and `PresentTransparent` suppression [INS `resolver.rs`;
REF L§4.1, L§4.3]. Animation frames are enumerated `{name}-0..` stopping at the first gap,
atomic per provider, HD/SD never mixed within a sequence [INS `resolver.rs`; REF L§5].
Frame duration default 60 fps; `AnimationFramerate` > 0 → `1000/rate`; **CONFLICTING**
semantics for non-positive values: wiki documents `-1` = "all frames in one second"
[DOC §2.2], lazer uses `1000/frameCount` [REF L§5 `getFrameLength`], nagoya falls back to
60 fps [INS `resolver.rs` — profile difference]. Version gates (slider points < 2.0,
number fade > 1.0, reverse-arrow rotation ≤ 1, ranking layout > 1, etc.) are implemented
in lazer [REF L§2] but **not in nagoya** [INS audit].

### 4.1 Hit circles and numbers [gameplay]

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `hitcircle.png` | Fades in before tap, expands when tapped/missed (Hidden: fade in, only fade out); tinted by combo colour; fallback for `sliderstartcircle`/`sliderendcircle`. | combo colours; `HitCirclePrefix` | Centre · 118x118 circle / 128x128 file, Multiplicative | No | All | DOC §3.3 | **S** (headless render with combo tint [INS `nagoya-client-render` `snapshot_to_commands`]) |
| `approachcircle.png` | Shrinks over time; not used with Hidden (first approach circle can be re-enabled in Options); combo-colour tint. | combo colours | Centre · 126x126, Multiplicative | No | All | DOC §3.3 | **S** (headless render [INS render crate]) |
| `hitcircleoverlay.png` | Overlays the combo number by default; slider overlay visibility rules (if a slider circle exists without its overlay, this is not displayed on slider starts/ends). | `HitCircleOverlayAboveNumber` (default 1; legacy typo `HitCircleOverlayAboveNumer` still works) | Centre · 118/128, Normal | No (animatable in the past [DOC §10.3]) | All | DOC §3.3, §2.2; REF L§3 | P (registry + parsed key; not rendered) |
| `default-0.png`, `default-1.png`, `default-2.png`, `default-3.png`, `default-4.png`, `default-5.png`, `default-6.png`, `default-7.png`, `default-8.png`, `default-9.png` (10 files) | Hit circle numbers; v1.0 expand+fade with the circle (Hidden: fade only), v2.0+ fade out; downscaled 0.8x. | `HitCirclePrefix` (default `default`), `HitCircleOverlap` (default **-2**) | Centre · — | No | 1.0 vs 2.0+ | DOC §3.2, §2.4; REF L§3 | P (programmatic font prefixes [INS `registry.rs` `FONT_PREFIXES`]; **default mismatch**: nagoya `HitCircleOverlap` default 0 vs documented -2 [INS `config.rs`]; not rendered) |
| `followpoint.png` | Stays on screen 1.2 s; arrow figures should point right. | — | Centre · — | Yes — `followpoint-{n}.png` | All | DOC §3.3; REF L§5, L§9.1 | P (registry; not rendered) |
| `lighting.png` | Kiai-time glow/afterimage; tinted by combo colour; can be disabled in Options; v2.0+ smaller expansion; also used in taiko/catch. | — | Centre · 100x100, Additive | No | v2.0+ smaller | DOC §3.3 | P (registry; not rendered) |
| `hitcircleselect.png` | **Beatmap editor only** (outside the mission's screen scope; recorded for completeness). | — | Centre · 118/128 | No | All | DOC §3.3 | P (registry; no editor exists) |

### 4.2 Sliders [gameplay]

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version behavior | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `sliderstartcircle.png` / `sliderendcircle.png` | Override `hitcircle.png` at slider start/end if skinned; same fade/expand rules. | — | Centre · 118/128, Multiplicative | No | All | DOC §3.4 | P (registry; not rendered) |
| `sliderstartcircleoverlay.png` / `sliderendcircleoverlay.png` | Override the overlay at start/end; require the corresponding circle to exist. | `HitCircleOverlayAboveNumber` | Centre · 118/128, Normal | No (animatable in the past [DOC §10.3]) | All | DOC §3.4 | P (registry; not rendered) |
| `reversearrow.png` | Rotated to line up with the slider path; pulses at BPM; points right. | — | Centre · 118/128 | No | rotates only for version ≤ 1 [REF L§2 `LegacyReverseArrow.load`] | DOC §3.4; REF L§9.1 | P (registry; no version gate [INS audit]) |
| `sliderfollowcircle.png` | Expands briefly when collecting a slider tick; max size 308x308 (hitbox). | — | Centre · 256x256 | Yes — `sliderfollowcircle-{n}.png` | All | DOC §3.4; REF L§5 | P (registry; not rendered) |
| `sliderb.png` | Slider ball; tinted by combo colour; flips on reverse by default. | `SliderBallFlip` (default 1), `AllowSliderBallTint` (default 0), `SliderBall` colour | Centre · 118x118, Multiplicative | Yes — `sliderb{n}.png` (**no hyphen**; velocity-dependent rate [REF L§5 `LegacySliderBall`]) | All | DOC §3.4; REF L§5, L§9.1 | P (registry; **separator gap**: registry uses `-` for all frames [INS `registry.rs` `def()`] vs documented empty separator; not rendered) |
| `sliderb-nd.png` | Background layer of the default ball; tinted black; ignored if `sliderb.png` is skinned; beatmap-skinnable only if the player skin has no `sliderb.png`. | — | Centre · 118x118, Multiplicative | No | All | DOC §3.4 | P (registry) |
| `sliderb-spec.png` | Top layer of the ball; static (does not flip/rotate); same ignore rule. | — | Centre · 118x118, Additive | No | All | DOC §3.4 | P (registry) |
| `sliderpoint10.png` / `sliderpoint30.png` | v1.0 slider tick/tail judgements ("10"/"30"); beatmap-skinnable if the player skin uses v1.0. | — | Centre · 50x30 | No | **1.0 only** | DOC §3.4; REF L§2 gate `< 2.0` | P (registry; no version gate [INS audit]) |
| `sliderscorepoint.png` | The slider tick; not rendered if overlapping slider start/end; also used in osu!taiko. | — | Centre · 16x16 | No (static only [REF L§5]) | All | DOC §3.4; REF L§9.1 | **U** (not in registry [INS `registry.rs`]) |
| `sliderendmiss.png` / `slidertickmiss.png` | Missed slider end/tick indicators. **[lazer-only — no effect in stable]** | — | Centre · 16x16 | Yes | All | DOC §3.7 | U |

### 4.3 Spinners [gameplay]

Wiki notice: **you cannot mix the old and new spinner styles** [DOC §3.5].

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `spinner-approachcircle.png` | Shrinks like `approachcircle`; usage forced when `spinner-circle.png` or `spinner-top.png` is skinned; also taiko. | — | Centre · 384x384, ~397 px vertical | No | All | DOC §3.5 | P (registry) |
| `spinner-rpm.png` | RPM display; 139 px left of screen middle at 712 px height — (373,712) at 1024x768, (544,712) at 1366x768. | — | TopLeft · 280x56 | No | All | DOC §3.5 | P (registry) |
| `spinner-clear.png` | Appears when the spinner is fulfilled; ~230 px vertical. | — | Centre · — | No | All | DOC §3.5 | P (registry) |
| `spinner-spin.png` | Appears at spinner start; ~582 px vertical. | — | Centre · — | No | All | DOC §3.5 | P (registry) |
| `spinner-background.png` | **Old style.** If found, forces the old style on v2.0+; tinted grey by default. | `SpinnerBackground` (default `100,100,100`) | Centre · 1024x702, Multiplicative | No | All (style gate) | DOC §3.5; REF L§9.1 | **U** (not in registry; `SpinnerBackground` key missing [INS `config.rs`]) |
| `spinner-circle.png` | **Old style.** Rotating part; ~397 px vertical; also used for taiko. | — | Centre · — | No | All | DOC §3.5 | U |
| `spinner-metre.png` | **Old style.** Progression bars; (0,46) at 1024x768, (171,46) at 1366x768; highest bar blinks on bonus. | `SpinnerNoBlink` (default 0) | TopLeft · 1024x692 | No | All | DOC §3.5 | U (key missing [INS `config.rs`]) |
| `spinner-osu.png` | **Old style.** Appears after the spinner fades out; beatmap-skinnable if player skin is v1.0. | — | Centre · — | No | 1.0 | DOC §3.5 | U |
| `spinner-glow.png` | **New style (2.0+).** Lowest layer; tinted cyan, blinks white on bonus. | — | Centre · —, Additive | No | 2.0+ | DOC §3.5 | U |
| `spinner-bottom.png` | **New style.** Rotates slowest; second lowest layer. | — | Centre · — | No | 2.0+ | DOC §3.5 | U |
| `spinner-top.png` | **New style.** Rotates second fastest; middle layer; its presence selects the new style [REF L§9.1]. | — | Centre · — | No | 2.0+ | DOC §3.5; REF L§9.1 | U |
| `spinner-middle2.png` | **New style.** Rotates fastest; second highest layer. | — | Centre · — | No | 2.0+ | DOC §3.5 | U |
| `spinner-middle.png` | **New style.** Highest layer; tinted red over time (time indicator). | — | Centre · —, Multiplicative | No | 2.0+ | DOC §3.5 | U |
| spinner config keys | Fade playfield bars / spin-sound pitch modulation / metre blink. | `SpinnerFadePlayfield` (0), `SpinnerFrequencyModulate` (1), `SpinnerNoBlink` (0) | — | — | All | DOC §2.2 | U (all three missing [INS `config.rs`]) |

### 4.4 Judgements, particles, comboburst [gameplay]

Hit bursts share: fixed 60 FPS animation rate, **non-looping** (last frame persists until
fade-out), Centre origin, beatmap-skinnable [DOC §7.8].

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `hit0.png`, `hit50.png`, `hit100.png`, `hit300.png`, `hit300g.png`, `hit300k.png` | Judgement bursts; `hit300k` **not shown on the ranking screen**. | Centre · — | Yes — `{name}-{n}.png`, 60 fps, last frame persists | All | DOC §7.8; REF L§5 `getJudgementAnimation` | P (registry; not rendered) |
| `hit100k.png` | Judgement burst (100k). | Centre · — | Yes — `hit100k-{n}.png` | All | DOC §7.8 | **U** (absent from registry [INS `registry.rs`]) |
| `particle50.png`, `particle100.png`, `particle300.png` | Hit particles; require the corresponding `hit*.png` to be skinned; `particle100` serves `hit100`/`hit100k`, `particle300` serves `hit300`/`hit300g`/`hit300k`. | Centre · 7x7 | No | All | DOC §3.6; REF L§9.1 | U |
| `comboburst.png` (+ `comboburst-{n}.png`) | One image of the set appears at a combo milestone; should face right; can be disabled in Options; v2.2- shared with osu!catch, v2.3+ osu! only. | Centre · — | No (set selection) | 2.2/2.3 boundary | DOC §3.1, §2.1 | P (registry; not rendered) |
| comboburst config | Random order; milestone sound list (config row, no image). | `ComboBurstRandom` (0), `CustomComboBurstSounds` (comma-split list of positive integers) | — | All | DOC §2.2 | P with **type mismatch**: nagoya implements `CustomComboBurstSounds` as BOOL [INS `config.rs`]; `ComboBurstRandom` missing |

### 4.5 HUD: scorebar, score numbers, leaderboard numbers, input overlay [gameplay]

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `scorebar-bg.png` | Health bar background; no size restrictions; in osu!mania rotated 90° anti-clockwise, 0.7x, bottom right of stage. | — | Top Left · — | No | All | DOC §7.11 | P (registry rep; not rendered) |
| `scorebar-colour.png` | Health bar fill; blend Multiplicative if `scorebar-marker.png` is used (tinted black near critical, red in critical), Normal otherwise; position (12,12) with marker else (5,16); mania: rotated 0.7x bottom right. | — | Top Left · max height 120 | Yes — `scorebar-colour-{n}.png` | All | DOC §7.11 | P (registry rep; not rendered) |
| `scorebar-ki.png` / `scorebar-kidanger.png` / `scorebar-kidanger2.png` | Passing / warning / critical zone markers; Y 16, x at end of cropped `scorebar-colour.png`; require `scorebar-colour.png`; not used in mania; `scorebar-marker.png` has higher priority. | — | Centre · — | No | All | DOC §7.11 | U |
| `scorebar-marker.png` | Overrides `scorebar-ki*` if skinned; fades out in the critical zone; not used in mania. | — | Centre · —, Additive | No | All | DOC §7.11 | U |
| `score-0.png`, `score-1.png`, `score-2.png`, `score-3.png`, `score-4.png`, `score-5.png`, `score-6.png`, `score-7.png`, `score-8.png`, `score-9.png` (10 files) | Score numbers; **also combo numbers by default**; blend varies (additive after-images for combo in osu!/catch, multiplicative in mania). | `ScorePrefix`/`ComboPrefix` (default `score`), `ScoreOverlap`/`ComboOverlap` (default 0) | (varies) · — | No | All | DOC §7.12, §2.4 | P (programmatic `score` font [INS `registry.rs`]; not rendered) |
| `score-comma.png` / `score-dot.png` | Accuracy display separators (language-dependent); also combo numbers by default. | — | (varies) · 5x14 | No | All | DOC §7.12 | U |
| `score-percent.png` | Accuracy display percent glyph. | — | (varies) · 12x14 | No | All | DOC §7.12 | U |
| `score-x.png` | Combo "x" glyph, osu! only; additive for expanding after-images. | — | (varies) · 10x14 | No | All | DOC §7.12 | U |
| `score-pp.png` | Performance points glyph. **[lazer-only]** | — | (varies) · — | No | All | DOC §7.12 | U |
| `scoreentry-0.png`, `scoreentry-1.png`, `scoreentry-2.png`, `scoreentry-3.png`, `scoreentry-4.png`, `scoreentry-5.png`, `scoreentry-6.png`, `scoreentry-7.png`, `scoreentry-8.png`, `scoreentry-9.png` (10 files) | In-game leaderboards and input overlay (initial button labels not skinnable); tinting: Score white, Combo cyan, Input overlay `InputOverlayText` or black; origins vary (Score Top Left, Combo/Rank Top Right, Input overlay Top). | `InputOverlayText` | (varies) · 11x14, Multiplicative | No | All | DOC §7.15 | U |
| `scoreentry-comma.png` / `scoreentry-dot.png` / `scoreentry-percent.png` / `scoreentry-x.png` | Leaderboard separators/percent (percent used in Multi games when the win condition is Accuracy)/multiplier (cyan). | — | (varies) · 5x14 / 5x14 / 12x14 / 10x14 | No | All | DOC §7.15 | U |
| `inputoverlay-background.png` | Input overlay background; positioned at 320 px height; rotated 90° clockwise and stretched 1.05x in-game (origin on the image is therefore Top Left); osu! and osu!catch; must be enabled in Options. | — | Top Right (screen) · 193x55 | No | All | DOC §7.9 | U |
| `inputoverlay-key.png` | Input overlay keys; 24 px from screen border; K1/L at 350 px, K2/R at 398 px, M1/D at 446 px, M2 at 492 px height; shrinks briefly when pressed; tint white (idle) / yellow (top half) / purple (bottom half); toggleable in Options; osu! and catch. | `InputOverlayText` (default `0,0,0`) | Centre · 43x46, Multiplicative | No | All | DOC §7.9, §2.3 | U (key missing [INS `config.rs`]) |

### 4.6 Playfield overlays and countdown [gameplay]

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `play-skip.png` | Skip-intro indicator. | Bottom Right · —, Multiplicative | Yes — `play-skip-{n}.png` | All | DOC §7.6 | U |
| `play-unranked.png` | Shown when mods disable score submission. | Centre · —, Multiplicative | No | All | DOC §7.6 | U |
| `play-warningarrow.png` | Pause screen (tinted blue, all versions) and end-of-break warning (v1.0 white, v2.0+ red); deprecated in favour of `arrow-*.png` from v2.6; beatmap-skinnable status suspected to be a bug [DOC §12.8]. | Centre · —, Multiplicative | No | tint varies | DOC §7.6, §2.1 | U |
| `arrow-pause.png` | If skinned, overrides `play-warningarrow.png`; pause and fail screens; not tinted. | Centre · — | No | 2.6+ preferred | DOC §7.6 | U |
| `arrow-warning.png` | If skinned, overrides `play-warningarrow.png`; end-break warning; not tinted. | Centre · — | No | 2.6+ preferred | DOC §7.6 | U |
| `arrow-generic.png` | Named in the v2.6 changelog but has **no element entry** on the Interface page [DOC §12.1]. | UNKNOWN | — | 2.6+ | DOC §2.1, §12.1 | U (contract ambiguous) |
| `section-pass.png` / `section-fail.png` | Shown during a long enough break at high (~>50%) / low (~<50%) HP. | Centre · — | No | All | DOC §7.6 | U |
| `masking-border.png` | 4:3 storyboards on widescreen (editor: disable "Widescreen support"); stretched to needed area; right pillar flipped horizontally. [cosmetic] | Right · max height 768 | No | All | DOC §7.6 | U |
| `multi-skipped.png` | Multi games: shown next to the player's score when voting to skip the intro (section 12). | Bottom Right · 60x30 | No | All | DOC §7.6 | U |
| `count1.png`, `count2.png`, `count3.png` | Countdown numbers; v1.0 segmented build-up (origins: count2 Right, count3 Left), v2.0+ centred sequence (all Centre). | Centre both (v1.0 varies) · — | No | 1.0 / 2.0+ | DOC §7.7, §2.1 | U |
| `go.png` / `ready.png` | "Go!" / "Are You Ready?". | Centre · — | No | All | DOC §7.7 | U |

### 4.7 Config keys consumed by osu! gameplay

[General] implemented in nagoya: `Name`, `Author`, `Version`, `AnimationFramerate`
(profile differences vs wiki/lazer, section 4 preamble), `LayeredHitSounds`,
`CustomComboBurstSounds` (type mismatch, 4.4), `CursorCentre`, `CursorExpand`,
`CursorRotate`, `SliderBallFlip`, `AllowSliderBallTint`, `HitCircleOverlayAboveNumber`
[INS `config.rs`]. Missing: `ComboBurstRandom`, `CursorTrailRotate`,
`SpinnerFadePlayfield`, `SpinnerFrequencyModulate`, `SpinnerNoBlink` [INS `config.rs`].
[Colours] implemented: `Combo1-8` (fixed 8 slots, last-wins per index — lazer **appends**
duplicates [REF L§1.3 `HandleColours`: profile difference]; nagoya's fallback defaults are
deliberately **not** the documented stable defaults `(255,192,0)`, `(0,202,0)`,
`(18,124,255)`, `(242,24,57)` [DOC §2.3; INS `resolver.rs`]), `SliderBorder`,
`SliderTrackOverride`, `SliderBall`. Missing: `InputOverlayText`, `MenuGlow`,
`SongSelectActiveText`, `SongSelectInactiveText`, `SpinnerBackground`,
`StarBreakAdditive` [INS `config.rs`]. [Fonts]: all 6 keys parsed, but `HitCircleOverlap`
default 0 vs documented -2 [INS `config.rs`; DOC §2.4; REF L§3 `GetFontOverlap`].
Classification: **Partial** overall, with each profile difference stated above.

### 4.8 Gameplay sounds [gameplay]

Format hierarchy `.wav` > `.mp3` > `.ogg` [DOC §9.4; REF L§6.1]. All gameplay sounds are
beatmap-skinnable [DOC §8.2].

| Sound file(s) | Usage | Ev. | Nagoya |
| :-- | :-- | :-- | :-- |
| `normal-hitnormal/hitclap/hitfinish/hitwhistle/slidertick/sliderslide(looped)/sliderwhistle(looped).wav`; `soft-…` same 7; `drum-…` same 7 | Hitsound banks (mapped `N:C1`/`S:C1`/`D:C1`) | DOC §8.5; REF L§6 | P (banks + 7 kinds registered/resolved [INS `registry.rs` `SampleKind`]; **no gameplay wiring**: hitsound scheduling exists in `nagoya-client-audio` but no skin-sample volume config, no layered-hitsound wiring, no custom-bank wiring [INS audit]) |
| `count.wav`, `count1s.wav`, `count2s.wav`, `count3s.wav`, `gos.wav`, `readys.wav` | Countdown (`count.wav` replaces the per-number sounds) | DOC §8.2 | U |
| `comboburst.wav` (+ `comboburst-{n}.wav`), `combobreak.wav` | Combo milestone (≥20 break for `combobreak`); `comboburst-{n}.wav` required when `CustomComboBurstSounds` is set | DOC §8.2 | U |
| `failsound.wav` | Failing a map; should not exceed the ~5 s fail animation; loaded on every play | DOC §8.2 | U |
| `sectionpass.wav` / `sectionfail.wav` | Halfway through a break at high/low HP | DOC §8.2 | U |
| `spinnerspin.wav` (looped, pitch ~500→80000 Hz unless `SpinnerFrequencyModulate`=0), `spinnerbonus.wav`, `spinnerbonus-max.wav` **[lazer-only]** | Spinner | DOC §8.5 | U |
| `nightcore-kick.wav`, `nightcore-clap.wav`, `nightcore-hat.wav`, `nightcore-finish.wav` | Nightcore mod (player skin only, not beatmap skin) | DOC §8.5 | U |
| `fountain-shoot.wav` | Kiai fountain. **[lazer-only — no effect in stable]** | DOC §8.2 | U |
| `applause.wav`, `applause-{g}.wav` (`S/A/B/C/D`; no `F`) | Ranking screen after clearing (section 10) | DOC §8.4 | U |
| `pause-loop.wav` (looped) | Pause screen (section 8) | DOC §8.4 | U |
| `rank-up.wav` / `rank-down.wav` | Rank display. **[lazer-only]** | DOC §8.3 | U |
| `metronomelow.wav` | Offset wizard + osu!catch bananas (pitch rises per caught banana) | DOC §8.1 | U |

**Nagoya status (gameplay osu!):** Supported only for `hitcircle` + `approachcircle`
(headless). Partial for the other registered elements (resolution + default fallback +
conformance fixtures, no render path). Unsupported for everything else. Stable
verification: **NOT TESTED** — no skin run exists; screen reachability with the default
skin is OBSERVED (V: v0.4.2 row 22).

**Verification procedure (macOS stable lab):** use existing skin-lab.py families:
`gameplay-full` (full gameplay fixture), `f03-sd-hd`/`f03-sd-only`/`f03-hd-only` (SD/HD
policy), `f04-frames-012`/`f04-frames-gap`/`f04-static-only`/`f04-framerate-20`/
`f04-framerate-0` (animation enumeration and timing), `f06-colours` (combo colours),
`f08-transparent-beatmap`/`f08-opaque-user` (provider chain + transparent suppression),
`f02-v1.0`/`f02-v2.0`/`f02-v2.7` (version-dependent behavior). Generate with
`skin-lab.py generate <out-dir> <families>`; `skin-lab.py manifest <pkg.osk>` prints the
expected lookup traces derived independently from the documented rules. Install the `.osk`
on the macOS lab, select it in Options, reload with `Ctrl+Alt+Shift+S` [DOC §9.1], and
extend the lab's `gameplay-suite` experiment (synthetic map 9101: 8 centre circles,
`start_ms=8000`, `interval=2000`, `countdown=0` — V: v0.4.2 row 20) with a skin parameter;
probe marker pixels in `gameplay-*` screenshots (identity = top-left marker colour +
dimensions per skin-lab.py design). Audio rows additionally need a manual listening pass
(audio NOT TESTED — V: row 18); skin-lab.py tones are frequency-identifiable by FFT.
Record per `docs/manual-verification.md` into `docs/verification/actual-client-report.md`.

---

## 5. Gameplay — osu!taiko

**Screen contract.** osu!taiko playfield parts can be overridden by a `taiko` folder inside
the skin; the user must explicitly enable "Use Taiko skin for Taiko mode" in Options,
otherwise default skin elements are used [DOC §4]. Positioning of drum/bar elements
changes at version 2.1 [DOC §2.1, §4.5; REF L§2 gate `>= 2.1` `LegacyInputDrum.load`] —
nagoya implements **no version gates** [INS audit]. Several taiko elements'
beatmap-skinnable status is flagged on the wiki as "suspected to be a bug" [DOC §12.8] —
treated as ambiguous. Shared elements (`approachcircle.png`, `lighting.png`,
`sliderscorepoint.png`, `spinner-circle.png`, `spinner-approachcircle.png`) are listed in
section 4.

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `taikohitcircle.png` | Normal note; tints: Don (235,69,44), Katu (68,141,171), drumroll start (252,83,6). [gameplay] | Centre · 118x118, Multiplicative | No | All | DOC §4.3 | P (registry rep, name matches; **no taiko render path exists** [INS render crate]) |
| `taikohitcircleoverlay.png` | Foreground overlay; 2 frames; BPM-dependent; starts at combo 50, speeds up at 150. [gameplay] | Centre · 118x118 | Yes — `taikohitcircleoverlay-{n}.png` | All | DOC §4.3 | P (registry rep; not rendered) |
| `taikobigcircle.png` | Finisher/big notes; upscaled automatically; also used on the hit position; same tints. [gameplay] | Centre · 118x118, Multiplicative | No | All | DOC §4.3 | P (registry rep; not rendered) |
| `taikobigcircleoverlay.png` | Big-note overlay; 2 frames; combo 50/150 behavior. [gameplay] | Centre · 118x118 | Yes — `taikobigcircleoverlay-{n}.png` | All | DOC §4.3 | P (registry rep; not rendered) |
| `taiko-glow.png` | Kiai glow behind the hit position; tinted yellow; expands when notes are hit; BMS status suspected bug. [gameplay] | Centre · —, Multiplicative | No | All | DOC §4.3, §12.8 | U |
| `pippidonidle{n}.png` | Pippidon idle state (breaks, waiting); BPM-dependent rate. [cosmetic] | BottomLeft · — | Yes — **no hyphen** | All | DOC §4.1 | U (**name mismatch**: registry has `pippidon-idle` [INS `registry.rs`] vs documented `pippidonidle{n}.png`) |
| `pippidonfail{n}.png` | Pippidon fail state (miss or low health in break); overrides kiai on a miss during kiai. [cosmetic] | BottomLeft · — | Yes — no hyphen | All | DOC §4.1 | U (registry `pippidon-hit` does not match) |
| `pippidonkiai{n}.png` | Pippidon kiai state. [cosmetic] | BottomLeft · — | Yes — no hyphen | All | DOC §4.1 | U (registry `pippidon-kiai` does not match) |
| `pippidonclear{n}.png` | Plays once on combo milestone; up to 7 frames (0–6), recommended all 7; frame order `0 1 2 3 4 5 6 5 6 5 4 3 2 1 0`. [cosmetic] | BottomLeft · — | Yes — no hyphen | All | DOC §4.1 | U (no registry counterpart) |
| `taiko-hit0.png`, `taiko-hit100.png`, `taiko-hit100k.png`, `taiko-hit300.png`, `taiko-hit300k.png` | Hit bursts; if animated, the default static effect is not disabled. [gameplay] | Centre · — | Yes — `taiko-hit*-{n}.png` | All | DOC §4.2 | U |
| `taiko-hit300g.png` | **Ranking screen only** (instead of `taiko-hit300k`); animated but zeroth frame only; not beatmap-skinnable. [gameplay] | Centre · — | zeroth frame only | All | DOC §4.2 | U |
| `taiko-slider.png` | Upper playfield scroller; seamless right→left loop; disabled if the beatmap has a storyboard; upscaled 1.4x; BMS suspected bug. [cosmetic] | TopLeft · 776x162 | looped scroll | All | DOC §4.4 | U |
| `taiko-slider-fail.png` | Fail-state scroller (miss or health < 50% during break); not beatmap-skinnable; storyboard-disabled; 1.4x. [cosmetic] | TopLeft · 776x162 | looped scroll | All | DOC §4.4 | U |
| `taiko-flower-group.png` (+ `taiko-flower-group-{n}.png`) | Comboburst-like; expands/fades in from behind pippidon on clear state. [cosmetic] | Bottom · — | set selection | All | DOC §4.4 | U |
| `taiko-bar-left.png` | Where the drum goes; positioned (0,216); BMS suspected bug. [gameplay] | TopLeft · 181x200 | No | All | DOC §4.5 | P (registry rep; not rendered) |
| `taiko-bar-right.png` | Normal scrolling bar; stretched to screen width; v1.0–2.0: 843x200 at (181,216); v2.1+: 1024x200 at (0,216). [gameplay] | TopLeft · version-dependent | No | 2.1 boundary | DOC §4.5, §2.1 | P (registry rep; no version gate [INS audit]) |
| `taiko-bar-right-glow.png` | Kiai state of the scrolling bar; overlays `taiko-bar-right`; same geometry. [gameplay] | TopLeft · version-dependent | No | 2.1 boundary | DOC §4.5 | U |
| `taiko-drum-inner.png` | Drum inner (press flash); v1–2.0 max width 56 px at (29,266) ((86,266) mirrored); v2.1+ 90x200 at (0,216) ((90,216) mirrored). [gameplay] | TopLeft · version-dependent | No | 2.1 boundary | DOC §4.5 | U |
| `taiko-drum-outer.png` | Drum outer; v1–2.0 max width 72 px at (85,253) ((13,253) mirrored); v2.1+ 90x200 at (90,216) ((0,216) mirrored). [gameplay] | TopLeft · version-dependent | No | 2.1 boundary | DOC §4.5 | U |
| `taiko-barline.png` | Measure barlines on the playfield (unless omitted by a timing point); not beatmap-skinnable. [gameplay] | Centre · 4x175 | No | All | DOC §4.5 | U |
| `taiko-roll-middle.png` | Drumroll track where `sliderscorepoint.png` ticks are placed; **SD width must be exactly 1 px**; tint shifts yellow→red. [gameplay] | TopLeft · 1x128, Multiplicative | No | All | DOC §4.6 | U |
| `taiko-roll-end.png` | Drumroll end part; same tinting. [gameplay] | TopLeft · 64x128, Multiplicative | No | All | DOC §4.6 | U |
| `spinner-warning.png` | Shaker (spinner) indicator. [gameplay] | Centre · — | No | All | DOC §4.7 | U |
| taiko samples `taiko-normal-hitnormal/hitclap/hitfinish/hitwhistle.wav`, `taiko-soft-*.wav`, `taiko-drum-*.wav` (drum set only when mapped and included) | Taiko hitsounds; lazer inserts `taiko-` into every candidate lookup name [REF L§6.3 `TaikoLegacySkinTransformer.GetSample`]. [gameplay] | — | — | All | DOC §8.5; REF L§6.3 | U (no taiko sample wiring [INS audit]) |

**Nagoya status:** no taiko render path exists at all [INS render crate]; registry
representatives are resolvable but several registry names do not match the documented
filenames (pippidon family), so even resolution-level support is Partial at best.
Stable verification: **NOT TESTED** (no taiko beatmap exists in the lab; the synthetic set
9101 is osu!-only — V: v0.4.2 row 20).

**Verification procedure (macOS stable lab):** prerequisites — (a) new skin-lab.py family
(proposed `f15-taiko`) emitting the documented filenames above (including the no-hyphen
pippidon frames and 1-px-wide `taiko-roll-middle.png`); (b) a synthetic `.osu` taiko
beatmap (lab currently has none). Then install skin, enable "Use Taiko skin for Taiko
mode" in Options [DOC §4], play the synthetic taiko map via an extended `gameplay-suite`,
and probe markers. Record per `docs/manual-verification.md`.

---

## 6. Gameplay — osu!catch

**Screen contract.** Version 2.3 replaced the old catcher (`fruit-ryuuta.png` no longer
works from 2.3 forward) and introduced catch-specific combobursts (`comboburst-fruits.png`;
osu! combobursts no longer used for catch) [DOC §2.1]. Lazer gates the old-style catcher
to version < 2.3 [REF L§2 `CatchLegacySkinTransformer`]. Fruit texture names do not match
fruit names in lazer (Pineapple→`fruit-apple`, Raspberry→`fruit-orange`) [REF L§9.3
`LegacyFruitPiece.setTexture`; L§10.11] — recorded alongside the wiki's fruit ordering
notes [DOC §5.3].

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `fruit-catcher-idle-{n}.png` | Catcher idle/catching state; should face right; first 16 px at top transparent; width should cover two fruits at CS0. [gameplay] | — | Top · min width 302 px | Yes | 2.3+ | DOC §5.1 | U (**name mismatch**: registry `catcher-idle` [INS `registry.rs`]) |
| `fruit-catcher-fail-{n}.png` | "Missed" state; overrides kiai on a miss during kiai. [gameplay] | — | Centre · — | Yes | 2.3+ | DOC §5.1 | U (registry `catcher-fail` mismatch) |
| `fruit-catcher-kiai-{n}.png` | Kiai state; overridden by fail on miss. [gameplay] | — | Centre · — | Yes | 2.3+ | DOC §5.1 | U (registry `catcher-kiai` mismatch) |
| `fruit-ryuuta-{n}.png` | Old catcher; beatmap-skinnable if player skin is v2.2-. [gameplay] | — | Centre · — | Yes | 2.2- | DOC §5.1, §2.1 | P (registry `fruit-ryuuta` name matches; no version gate, not rendered) |
| `comboburst-fruits.png` (+ `-{n}`) | Catch comboburst at milestones; on v2.2- `comboburst.png` is used instead; can be disabled in Options; should face right. [gameplay] | `CustomComboBurstSounds` | BottomLeft · max height 768 | set selection | 2.3+ | DOC §5.2 | P (registry rep; not rendered) |
| `fruit-pear.png` / `fruit-pear-overlay.png` | First fruit; hyperdash outline; combo-colour tint (base Multiplicative, overlay Normal, untinted). [gameplay] | `HyperDashFruit` | Centre · 128x128 | No | All | DOC §5.3 | U |
| `fruit-grapes.png` / `fruit-grapes-overlay.png` | Second fruit; same rules. [gameplay] | `HyperDashFruit` | Centre · 128x128 | No | All | DOC §5.3 | U |
| `fruit-apple.png` / `fruit-apple-overlay.png` | Third fruit; same rules. [gameplay] | `HyperDashFruit` | Centre · 128x128 | No | All | DOC §5.3 | U |
| `fruit-orange.png` / `fruit-orange-overlay.png` | Fourth (last) fruit; animatable but zeroth frame only; **ranking screen: tinted orange for collected, light grey for missed**. [gameplay] | `HyperDashFruit` | Centre · 128x128 | zeroth frame only | All | DOC §5.3 | U |
| `fruit-bananas.png` / `fruit-bananas-overlay.png` | "Spinner" (banana shower); tinted yellow; hyperdash outline. [gameplay] | — | Centre · 128x128 | No | All | DOC §5.3 | U |
| `fruit-drop.png` / `fruit-drop-overlay.png` | "Slider" (juice stream) droplets; combo tint; drop overlay **not used on the ranking screen**; drop animatable zeroth frame only. [gameplay] | — | Centre · 128x128 | zeroth frame only (drop) | All | DOC §5.3 | U |
| `lighting.png` | Pulsates on the catch line at the fruit's landing location during kiai; combo tint; can be disabled in Options. [gameplay] | — | Centre · 100x100, Additive | No | All | DOC §5.3 | P (shared registry entry; not rendered) |
| `HyperDash` / `HyperDashFruit` / `HyperDashAfterImage` colours | Dash (catcher) colour (default `255,0,0`, default alpha), fruit outline colour (falls back to `HyperDash`), afterimage colour (falls back to `HyperDash`). [gameplay] | `[CatchTheBeat]` keys | — | — | All | DOC §2.5; REF L§3 `CatchSkinColour` | P (all three parsed [INS `config.rs`]; nagoya honors RGBA — wiki documents RGB with default alpha, lazer parses any key in the section as colour with alpha [REF L§1.2]: minor profile difference) |
| registry `hyperdash` / `hyperdash-overlay` | **No documented counterpart** — the documented hyperdash effect is colour/outline-based, not a texture [DOC §5.3; REF L§9.3]. | — | — | — | — | INS `registry.rs` vs DOC | U (registry entries do not correspond to documented elements — flagged as a mapping defect) |

**Nagoya status:** Partial at resolution level only (`fruit-ryuuta`, `comboburst-fruits`,
shared `lighting`, `[CatchTheBeat]` colours); the fruit list, catcher states (documented
names), and overlays are Unsupported; no catch render path exists [INS render crate].
Stable verification: **NOT TESTED** (no catch beatmap in the lab).

**Verification procedure (macOS stable lab):** proposed skin-lab.py family `f16-catch`
(documented `fruit-*` filenames incl. overlays and `fruit-catcher-*` frames) + a synthetic
catch `.osu` beatmap (none exists). Install skin, play, probe markers on catcher and
fruits; verify the v2.2/v2.3 catcher and comboburst switch with `f02-v2.0` vs `f02-v2.7`
skins. Record per `docs/manual-verification.md`.

---

## 7. Gameplay — osu!mania

**Screen contract.** Since v2.5 skinners can fully customise notes and stage via
`skin.ini` [DOC §6]. Horizontal positions are based on a 480 px height [DOC §2.6]. Each
keycount must start a new `[Mania]` section beginning with `Keys: <n>` [DOC §2.6]. Lazer
applies a 1.6 scale factor to most mania values, clamps `HitPosition` to [240,480] before
flipping, and defaults `ColumnWidth` to 30×1.6=48 [REF L§8.1 `LegacyManiaSkinDecoder`] —
**nagoya implements none of this** (default 30, no clamp, no scale) [INS `config.rs`:
profile difference]. Ranking-screen hit bursts use the root-directory file and ignore
skin.ini paths [DOC §9.6].

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `mania-key1.png` / `mania-key1D.png`, `mania-key2.png` / `mania-key2D.png`, `mania-keyS.png` / `mania-keySD.png` | Idle/pressed key images per column (S = special column); stretched/compressed to column width; not beatmap-skinnable. [gameplay] | `KeyImage{N}`, `KeyImage{N}D` | Bottom · 50x107 | No | All | DOC §6.3, §2.6 | P for `mania-key1` only (registry rep); U for the other five |
| `mania-note1.png`, `mania-note2.png`, `mania-noteS.png` | Single notes; scaled to fit individual columns (smallest width scales correctly, others compressed to match height). [gameplay] | `NoteImage{N}`, `WidthForNoteHeightScale` | Bottom · — | Yes — `mania-note*-{n}.png` | All | DOC §6.4 | P for `mania-note1` only; U for note2/noteS |
| `mania-note1H.png`, `mania-note2H.png`, `mania-noteSH.png` | Hold-note heads; by default also used as the tail (flipped for v2.5+ unless `NoteFlipWhenUpsideDownT`=0). [gameplay] | `NoteImage{N}H` | Bottom · — | Yes | All | DOC §6.5 | U (config key missing [INS `config.rs`]) |
| `mania-note1L.png`, `mania-note2L.png`, `mania-noteSL.png` | Hold-note bodies; animation starts when pressed, stops on release; `NoteBodyStyle` changes behaviour. [gameplay] | `NoteImage{N}L`, `NoteBodyStyle(#)` | Bottom · — | Yes (press-driven) | 2.5+ for styles | DOC §6.6 | U |
| `mania-note1T.png`, `mania-note2T.png`, `mania-noteST.png` | Hold-note tails; head notes used by default; flipped by default for 2.5+. [gameplay] | `NoteImage{N}T`, `NoteFlipWhenUpsideDown#T` | Bottom · — | Yes | 2.5+ flip default | DOC §6.7 | U |
| default key layout (1K–9K column → note-family mapping) | Which of `mania-note1*`/`mania-note2*`/`mania-noteS*` each column uses per keycount (table in DOC §6.8). [gameplay] | — | — | — | All | DOC §6.8 | U (not implemented) |
| `mania-stage-left.png` / `mania-stage-right.png` | Stage side borders; stretched to fit stage height. [gameplay] | `StageLeft`/`StageRight` | BottomRight · max height 768 | No | All | DOC §6.9 | U |
| `mania-stage-bottom.png` | Stage bottom (top if upside down); 0.625x stage width; **not** stretched; overlays the entire stage including notes. [gameplay] | `StageBottom` | Bottom · — | Yes — `mania-stage-bottom-{n}.png` | All | DOC §6.9 | U |
| `mania-stage-light.png` | Column lighting when a key is pressed; underneath notes; tinted white by default. [gameplay] | `StageLight`, `LightPosition`, `ColourLight{N}` | Bottom · max height 768, Multiplicative | Yes | All | DOC §6.9 | U |
| `mania-stage-hint.png` | Graphical judgement line; drawn for the entire stage width; stretched to fit. [gameplay] | `StageHint`, `HitPosition` | Centre · — | No | All | DOC §6.9 | U |
| `mania-warningarrow.png` | Warning arrow before map start (if enough time); points downwards; flipped horizontally if upside down. [gameplay] | `WarningArrow` | Centre · — | No | All | DOC §6.9 | U |
| `lightingN.png` / `lightingL.png` | Note / hold-note lighting at the judgement-line×lane-centre crossing; flipped horizontally if upside down; not beatmap-skinnable. [gameplay] | `LightingN`/`LightingL`, `LightingNWidth`/`LightingLWidth` | Centre · —, Additive | Yes — `lighting{N/L}-{n}.png` | All | DOC §6.10 | P (registry reps `lightingN`/`lightingL`; not rendered) |
| `mania-hit0.png`, `mania-hit50.png`, `mania-hit100.png`, `mania-hit300.png` | Judgement bursts; fixed **looped** 60 FPS; ranking screen uses the root-directory file (skin.ini path ignored). [gameplay] | `Hit0/50/100/300` | Centre · — | Yes, looped 60 fps | All | DOC §6.1, §9.6 | P (registry reps; not rendered) |
| `mania-hit200.png`, `mania-hit300g.png` | Judgement bursts (200, 300g). [gameplay] | `Hit200`/`Hit300g` | Centre · — | Yes, looped 60 fps | All | DOC §6.1 | U (absent from registry) |
| `comboburst-mania.png` (+ `-{n}`) | Mania comboburst on the right side of the stage (v2.7); all edges should not be clipped; can be disabled in Options. [gameplay] | `ComboBurstStyle` (0 Left / 1 Right / 2 Both) | BottomLeft · max height 768 | set selection | 2.7 | DOC §6.2, §2.1 | P (registry rep; not rendered) |
| `[Mania]` config breadth | ~59 documented keys per keycount: `Keys`, `ColumnStart`, `ColumnRight`, `ColumnSpacing`, `ColumnWidth`, `ColumnLineWidth`, `BarlineHeight`, `LightingNWidth`, `LightingLWidth`, `WidthForNoteHeightScale`, `HitPosition`, `LightPosition`, `ScorePosition`, `ComboPosition`, `JudgementLine`, `LightFramePerSecond`, `SpecialStyle`, `ComboBurstStyle`, `SplitStages`, `StageSeparation`, `SeparateScore`, `KeysUnderNotes`, `UpsideDown`, `KeyFlipWhenUpsideDown(#/#D)`, `NoteFlipWhenUpsideDown(#/#H/#L/#T)`, `NoteBodyStyle(#)`, `Colour#`, `ColourLight#`, `ColourColumnLine`, `ColourBarline`, `ColourJudgementLine`, `ColourKeyWarning`, `ColourHold`, `ColourBreak`, `KeyImage#(#D)`, `NoteImage#(#H/#L/#T)`, `StageLeft/Right/Bottom/Hint/Light`, `LightingN/L`, `WarningArrow`, `Hit0/50/100/200/300/300g`. [gameplay] | `[Mania]` section | — | — | 2.4/2.5 gates | DOC §2.6; REF L§8 | P — nagoya implements **only** `Keys`, `ColumnWidth` (default 30 vs reference 48), `NoteImage{N}`, `KeyImage{N}` (0-based columns); ~55 keys missing; no 1.6 scale, no HitPosition clamp [INS `config.rs`; audit] |

Wiki internal conflict recorded: `Colour#`/`ColourLight#` index base — main page says `#`
starts at 1, Blank templates start at 0 [DOC §12.3] — **CONFLICTING** (source-internal).

**Nagoya status:** Partial at resolution level for the 9 name-matching representatives and
4 parsed config keys; everything else Unsupported; no mania render path exists [INS render
crate]. Stable verification: **NOT TESTED** (no mania beatmap in the lab).

**Verification procedure (macOS stable lab):** existing family `f07-mania` covers
`Keys`/`ColumnWidth`/hold-part lookups/`HitPosition` expectations (its manifest already
flags the nagoya default-30 vs reference-48 profile difference); extend with proposed
`f17-mania-stage` (stage/lighting/hold-part filenames) + a synthetic mania `.osu` beatmap
per keycount. Install skin, play, probe markers; verify per-keycount `[Mania]` section
selection. Record per `docs/manual-verification.md`.

---

## 8. Pause overlay

**Screen contract.** When paused, the playfield is dimmed and the overlay is drawn on top
[DOC §7.10]. `pause-overlay.png` does **not** stretch: full image height is 768 px; smaller
images get transparent borders, larger images are partially shown; `.jpg` also accepted
(`.png` preferred) [DOC §7.10].

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `pause-overlay.png` | Dim overlay when paused. [cosmetic] | Centre · 1366x768 (no stretch) | No | All | DOC §7.10 | P (registry rep; **no pause screen exists** [INS audit]) |
| `pause-back.png` | "Back to Menu" button; 576 px height; seen in fail and pause screens. [cosmetic] | Centre · — | No | All | DOC §7.10 | U |
| `pause-continue.png` | "Continue" button; 224 px height; pause screen. [cosmetic] | Centre · — | No | All | DOC §7.10 | U |
| `pause-retry.png` | "Retry"; pause/fail screen: Centre at 400 px; ranking screen: Right at 576 px. [cosmetic] | (varies) · — | No | All | DOC §7.10 | U |
| `pause-replay.png` | Ranking screen only (after finishing a map or viewing a score); Right origin; 672 px height, or 576 px if `pause-retry.png` is unavailable; not beatmap-skinnable. [cosmetic] | Right · — | No | All | DOC §7.10 | U |
| `arrow-pause.png` | Pause/fail screen warning arrow; overrides `play-warningarrow.png` if skinned; not tinted. [gameplay] | Centre · — | No | 2.6+ preferred | DOC §7.6 | U |
| `pause-loop.wav` | Played when paused; **looped**; fades out when the client loses focus. [cosmetic] | — | looped | All | DOC §8.4 | U |
| `pause-back-click/hover.wav`, `pause-continue-click/hover.wav`, `pause-retry-click/hover.wav`, `pause-hover.wav` (usage cell blank on the wiki [DOC §12.12]) | Pause menu button sounds. [cosmetic] | — | — | All | DOC §8.1 | U |

**Nagoya status:** Unsupported as a screen; `pause-overlay` asset resolution Partial.
Stable verification: **NOT TESTED** (pausing was not exercised in any lab run; gameplay
runs completed without pause — V: v0.4.2 row 22).

**Verification procedure (macOS stable lab):** proposed family `f18-pause` (marker
`pause-overlay.png` at exactly 1366x768 and a smaller size to test the no-stretch
transparent-border rule, button markers, `pause-loop.wav` tone). Install skin, start the
synthetic map 9101, press Esc via lab input, probe overlay/button markers, resume, retry.
Record per `docs/manual-verification.md`.

---

## 9. Fail overlay

**Screen contract.** When the player fails, the playfield is dimmed and
`fail-background.png` overlays it; unlike `pause-overlay.png` it **stretches** to fit;
`.jpg` accepted (`.png` preferred) [DOC §7.10].

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `fail-background.png` | Dim overlay on fail; stretches to fit. [cosmetic] | Centre · 1366x768 | No | All | DOC §7.10 | P (registry rep; no fail screen exists [INS audit]) |
| `pause-back.png` / `pause-retry.png` | Shared fail-screen buttons (section 8). [cosmetic] | Centre · — | No | All | DOC §7.10 | U |
| `arrow-pause.png` | Fail-screen arrow (section 8). [gameplay] | Centre · — | No | 2.6+ preferred | DOC §7.6 | U |
| `section-fail.png` | Low-HP break indicator (gameplay, section 4.6) — distinct from the fail screen. [gameplay] | Centre · — | No | All | DOC §7.6 | U |
| `failsound.wav` | Played on fail; should not exceed the ~5 s fail animation; loaded on every play even if never failed; keep to a few KB. [gameplay] | — | — | All | DOC §8.2 | U |

**Nagoya status:** Unsupported as a screen; `fail-background` resolution Partial. Stable
verification: **NOT TESTED** (failed-play screens are explicitly distinct from passed
results in the lab tooling — V: v0.4.2 "Verified flow" note 7 — but no fail run with a
custom skin exists).

**Verification procedure (macOS stable lab):** proposed family `f19-fail` (marker
`fail-background.png` in two sizes to test the stretch rule, `failsound.wav` tone).
Install skin, start map 9101, deliberately miss all objects to fail, probe the overlay
marker and listen for the tone (manual pass — audio NOT TESTED, V: row 18). Record per
`docs/manual-verification.md`.

---

## 10. Ranking and results (incl. extended/online results)

**Screen contract.** Results/ranking screen functional description:
`wiki/Client/Interface/en.md` "Results screen" + "Extended results screen" [DOC CI].
Version-dependent positioning: v1.0 vs v2.0+ coordinates differ for most elements
[DOC §7.13, §7.14; REF L§2 gate `> 1` `LegacySkin.GetDrawableComponent`]. Hit-burst
hierarchy on the ranking screen: static image → zeroth animation frame → default image;
**osu!mania exception**: zeroth frame in root directory → static root image → default, and
skin.ini paths are ignored [DOC §9.6].

| Element (file) | UI state / visibility | Origin · suggested SD | Animation | Version | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `ranking-panel.png` | Main results panel; v1.0 max height 694 at (0,74); v2.0+ max height 666 at (0,102). [cosmetic] | Top Left · version-dependent | No | 1.0 / 2.0+ | DOC §7.14 | U |
| `ranking-title.png` | Title; x-position 32 px from the right side. [cosmetic] | Top Right · — | No | All | DOC §7.14 | U |
| `ranking-accuracy.png` | Accuracy label; v1.0 (291,500), v2.0+ (291,480); animatable but zeroth frame only. [cosmetic] | Top Left · — | zeroth frame only | 1.0 / 2.0+ | DOC §7.14 | U |
| `ranking-maxcombo.png` | Max combo label; v1.0 (8,500), v2.0+ (8,480); zeroth frame only if animated. [cosmetic] | Top Left · — | zeroth frame only | 1.0 / 2.0+ | DOC §7.14 | U |
| `ranking-perfect.png` | "Perfect" label; v1.0 (320,688), v2.0+ (416,688); zeroth frame only. [cosmetic] | Centre · — | zeroth frame only | 1.0 / 2.0+ | DOC §7.14 | U |
| `ranking-graph.png` | Score graph; box 301x141; first 7 px at top and left transparent (v1.0 shifted down 8 px); v1.0 min 308x156 at (256,576), v2.0+ min 308x148 at (256,608). [cosmetic] | Top Left · version-dependent | No | 1.0 / 2.0+ | DOC §7.14 | U |
| `ranking-XH.png`, `ranking-X.png`, `ranking-SH.png`, `ranking-S.png`, `ranking-A.png`, `ranking-B.png`, `ranking-C.png`, `ranking-D.png` | Large grades; 192 px from the right border at 272 px height (v1.0) / 320 px (v2.0+); not beatmap-skinnable. [cosmetic] | Centre · — | No | position 1.0 / 2.0+ | DOC §7.13 | U |
| `ranking-XH-small.png`, `ranking-X-small.png`, `ranking-SH-small.png`, `ranking-S-small.png`, `ranking-A-small.png`, `ranking-B-small.png`, `ranking-C-small.png`, `ranking-D-small.png` (8 files) | Small grades (Break: Centre, Song Select panel: Left, User scores: Centre); beatmap-skinnable. [cosmetic] | (varies) · 34x40 | No | All | DOC §7.13 | U |
| `ranking-replay.png` | **Version-exclusive (v1.0)** ranking button; 672 px height or 576 px if retry unavailable. [cosmetic] | Right · — | No | 1.0 only | DOC §7.14, §2.1 | U |
| `ranking-retry.png` | Ranking retry button; 576 px; overrides `pause-retry.png` if skinned. (Changelog calls both replay/retry "version exclusive" while the table lists retry as "All" [DOC §12.13] — CONFLICTING source-internal.) [cosmetic] | Right · — | No | ambiguous | DOC §7.14, §12.13 | U |
| `pause-replay.png` / `pause-retry.png` | Shared buttons appearing on the ranking screen (section 8). [cosmetic] | Right/Centre · — | No | All | DOC §7.10 | U |
| `ranking-winner.png` | **Multiplayer only** winner marker. [cosmetic] | Top Left · 200x214 | No | All | DOC §7.14 | U |
| hit bursts on the ranking screen | `hit300k.png` **not shown**; `taiko-hit300g.png` used instead of `taiko-hit300k`; mania root-directory rule; `fruit-orange.png` tinted orange (collected) / light grey (missed); static-over-animated hierarchy. [gameplay] | Centre · — | per hierarchy | All | DOC §7.8, §4.2, §9.6, §5.3 | U (only the gameplay-side registry reps exist) |
| `score-pp.png` | pp display on results. **[lazer-only]** | (varies) · — | No | All | DOC §7.12 | U |
| `applause.wav` | Played on the ranking screen after clearing a map; `.mp3`/`.ogg` for ranked maps; stable always plays `applause.wav` (lazer can configure per grade — no effect in stable). [cosmetic] | — | — | All | DOC §8.4 | U |
| `applause-{g}.wav` (`S/A/B/C/D`; no `F` — the results screen is never reached on fail) | Per-grade applause. **[lazer-only in effect]** | — | — | All | DOC §8.4 | U |
| extended/online results screen | User panel, save-replay, favourite, local leaderboard, beatmap/overall ranking sections, beatmap info, rating [DOC CI] — **no dedicated skin elements documented**; shared elements above apply where used [INFERRED]. | — | — | — | UNKNOWN (surface), DOC CI (function) | V |

**Nagoya status:** Unsupported — no ranking/results screen and no ranking registry
elements [INS audit, `registry.rs`]. Stable verification: **NOT TESTED** for skin behavior;
the results screen itself was reached with the default skin (OBSERVED — V: v0.4.2 row 22,
`gameplay-result.json`).

**Verification procedure (macOS stable lab):** proposed family `f20-ranking` (markers for
all §7.13/§7.14 filenames in v1.0 and v2.0+ positions, `applause.wav` tone). Install skin,
complete map 9101 via the lab's gameplay suite (already PASS with default skin — OBSERVED
V: row 22), probe panel/grade/button markers at both version settings (`f02-v1.0` vs
`f02-v2.0` skins), scroll to the extended results and record which shared elements render.
Record per `docs/manual-verification.md`.

---

## 11. Replay playback controls

**Screen contract.** The pinned wiki Skinning catalog documents **no dedicated
replay-playback control elements** [UNKNOWN — absence in wiki `Skinning/Interface` and `Skinning/Sounds`]. What is
documented: `pause-replay.png` appears on the ranking screen after finishing a map or
viewing a score [DOC §7.10]; watching a replay re-uses the gameplay screen, so the
gameplay element contracts of sections 4–7 apply [INFERRED]. Whether the cursor, input
overlay, or skip button render during replay playback is **UNKNOWN**. The lazer reference
inspection recorded no replay-control legacy components [REF L§9 — absence noted].

| Element (file) | UI state / visibility | Ev. | Nagoya |
| :-- | :-- | :-- | :-- |
| (none documented) | Replay playback chrome (seek bar, playback speed, pause during replay) | UNKNOWN | V |
| `pause-replay.png` | Ranking-screen "watch replay" button (sections 8/10) | DOC §7.10 | U |
| gameplay elements during playback | Playfield renders the recorded play [INFERRED from DOC §3–§7] | INFERRED | P (same as gameplay sections) |

**Nagoya status:** Unverified (no documented contract) / Unsupported (no replay screen).
Stable verification: **NOT TESTED**. A replay download endpoint exists server-side
(ADR-0011, v0.4.1 — V: actual-client-report v0.4.1 section), so a replay file can be
produced for lab use.

**Verification procedure (macOS stable lab):** save a replay from a completed map 9101 run
(results screen "Save replay" — V: v0.4.2 row 22 flow), reload it with a marker skin
installed (proposed family `f21-replay` reusing gameplay markers), and record which
elements render during playback (cursor? input overlay? skip button? pause overlay on
Esc?). This run simultaneously converts several INFERRED/UNKNOWN cells above into
OBSERVED or documents them as absent. Record per `docs/manual-verification.md`.

---

## 12. Multiplayer (room lobby, gameplay, results)

**Screen contract.** Lobby functional description: `wiki/Client/Interface/en.md`
"Multiplayer lobby" [DOC CI]. Documented skin touchpoints are sparse.

| Element (file) | UI state / visibility | Origin · suggested SD | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- |
| `menu-button-background.png` | Selected-beatmap button while waiting in a multiplayer room (also song select etc., section 3). [cosmetic] | Bottom Left · min 690x85 | DOC §7.16 | U |
| `multi-skipped.png` | In multi games, shown next to the player's score (on the sides) when the player votes to skip the beatmap intro. [gameplay] | Bottom Right · 60x30 | DOC §7.6 | U |
| `scoreentry-percent.png` | In-game leaderboards in Multi games when the win condition is Accuracy. [gameplay] | Top Left · 12x14 | DOC §7.15 | U |
| `ranking-winner.png` | Multiplayer results winner marker. [cosmetic] | Top Left · 200x214 | DOC §7.14 | U |
| `match-confirm.wav` / `match-join.wav` / `match-leave.wav` / `match-notready.wav` / `match-ready.wav` / `match-start.wav` | Room events (all-ready, join, leave, unready, ready, start; `match-start.wav` is also the chat highlight sound). [cosmetic] | — | DOC §8.1 | U |
| lobby chrome (room list, player slots, chat) | Described functionally [DOC CI]; no skin elements documented | — | UNKNOWN | V |
| gameplay/results in multi | Re-uses ruleset gameplay elements (sections 4–7), scorebar, scoreentry leaderboards, and ranking elements (section 10) [INFERRED from DOC §7.6/§7.14/§7.15 usage notes] | — | INFERRED | P/U per those sections |

**Nagoya status:** Unsupported (no multiplayer screen; server-side spectator/multiplayer
SignalR hubs answer 404 for lazer per known gaps — V: actual-client-report "Known
gaps"; stable multiplayer untested). Stable verification: **NOT TESTED**.

**Verification procedure (macOS stable lab):** blocked upstream of skinning — a
multiplayer room requires server-side multiplayer support not yet verified with any actual
client. When available: proposed family `f22-multi` (markers for `multi-skipped.png`,
`ranking-winner.png`, `match-*.wav` tones), two lab accounts in one room, skip-vote and
start flow, probe markers. Record per `docs/manual-verification.md`. Until then these rows
remain NOT TESTED with the dependency stated.

---

## 13. Settings/options and skin selection screen

**Screen contract.** Options functional description: `wiki/Client/Interface/en.md` +
`wiki/Client/Options/` [DOC CI]. Documented exception: `menu-back.png` overrides the back
button **everywhere except Options** [DOC §7.16]. Skin management: skins are selected in
Options; missing elements fall back to defaults; reload shortcut `Ctrl+Alt+Shift+S`;
export via Options → "Export as .osk" [DOC §9.1]. The skin selector uses **folder names**,
not the `skin.ini` `Name` value [DOC §2.2] (lazer shows `<Name> (<Author>)` and imports
`.osk` with root-folder normalization [REF L§appendix `SkinImporter`] — nagoya requires
`skin.ini` at the package root with no root-folder stripping [INS `package.rs`: profile
difference, OPEN]).

| Element (file) | UI state / visibility | Origin · suggested SD | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- |
| `options-offset-tick.png` | Offset wizard tick; tinting varies by tick state. [cosmetic] | Centre · —, Multiplicative | DOC §7.5 | U |
| `metronomelow.wav` | Offset wizard metronome (also catch bananas). [cosmetic] | — | DOC §8.1 | U |
| `check-on.wav` / `check-off.wav` | Enabling/disabling a checkbox or mod. [cosmetic] | — | DOC §8.1 | U |
| `sliderbar.wav` | Dragging an options slider. [cosmetic] | — | DOC §8.1 | U |
| `whoosh.wav` | **Disabled as of now** per the wiki. [removed-ish] | — | DOC §8.1 | U (n/a — disabled) |
| `click-short-confirm.wav`, `menu-options-click/hover.wav` | Confirming options; Options button. [cosmetic] | — | DOC §8.1 | U |
| skin selection screen visuals | The selector lists skins by folder name [DOC §2.2]; **no skin-selector-specific image elements are documented** in the pinned catalog | — | UNKNOWN | V |
| `.osk` import/export | Export via Options; import behavior differs between lazer (normalizes) and nagoya (root-required) | — | DOC §9.1; REF L§appendix; INS `package.rs` | P (import + content-hash manifest + security limits exist and are fixture-tested F10/F11 [INS `fixtures.rs`]; no UI) |
| `volume-bg.png`, `volume-bg-effect.png`, `volume-bar.png` | Volume overlay. **[removed]** — removed for an unknown reason; skinning ability of `volume-bar.png` was never verified [DOC §10.1, §12.6] | — | DOC §10.1 | U (n/a — removed) |

**Nagoya status:** Unsupported as screens (no options/skin-selection UI [INS audit]);
the `.osk` import mechanism itself is Partial (section 0.5). Stable verification: **NOT
TESTED** (Options was driven once for Sign Out in the social suite — OBSERVED V: v0.4.2
row 15 — but no skin selection has ever been performed in the lab).

**Verification procedure (macOS stable lab):** proposed family `f23-options` (marker
`options-offset-tick.png`, checkbox/slider tones). Install two skins via the client's skin
folder, open Options, run the offset wizard, select each skin, verify the selector lists
folder names [DOC §2.2], export one skin as `.osk` and re-import it (tests the nagoya
root-folder profile difference against stable's actual behavior — currently UNKNOWN for
stable). Record per `docs/manual-verification.md`.

---

## 14. Global UI resources (notifications, cursors, fonts, sounds, input overlay, volume/offset overlays, frame-time graph)

### 14.1 Cursor family [cosmetic, but gameplay-visible]

| Element (file) | UI state / visibility | skin.ini deps | Origin · suggested SD | Animation | Ev. | Nagoya |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| `cursor.png` | Rotates and expands on click by default; beatmap-skinnable. | `CursorCentre` (1), `CursorExpand` (1), `CursorRotate` (1) | Centre · — | No | DOC §7.3, §2.2; REF L§9.1 `LegacyCursor` | **U** (family entirely absent from registry [INS audit]); keys parsed but unconsumed (P for parse only) |
| `cursormiddle.png` | Above `cursor.png`; does not rotate/expand; **presence enables a longer cursortrail** (use a transparent image if unwanted). | — | Centre · — | No | DOC §7.3, §9.8; REF L§9.1 | U |
| `cursortrail.png` | Underneath `cursor.png`; longer trail if `cursormiddle.png` present; does not rotate by default. | `CursorTrailRotate` (1) | Centre · — | No | DOC §7.3; REF L§9.1 `LegacyCursorTrail` | U (key missing [INS `config.rs`]) |
| `cursor-ripple.png` | On Left/Right-Click key press (defaults Z/X); beatmap-skinnable status "unknown" on the wiki [DOC §12.9]. Lazer **deliberately does not** apply stable's 0.5 scale / 0.2 alpha [REF L§10.2] — CONFLICTING with stable behavior as described in the reference comment. | — | Centre · —, Additive | Yes — `cursor-ripple-{n}.png` [REF L§9.1] | DOC §7.3; REF L§9.1, L§10.2 | U |
| `cursor-smoke.png` | When the smoke key is pressed (default `C`). | — | Centre · — | No | DOC §7.3; REF L§9.1 `LegacySmokeSegment` | U |
| `star2.png` | Cursor particles; `StarBreakAdditive` colour (default `255,182,193`) during breaks; lazer `ScaleAdjust ×= 1.6` [REF L§9.1 `LegacyCursorParticles`]. | `StarBreakAdditive` | Centre · 24x24, Additive | No | DOC §7.16, §2.3; REF L§9.1 | U (key missing [INS `config.rs`]) |

Existing fixture family: skin-lab.py `cursor` (cursor lookups, `cursormiddle` trail-mode
decision, `cursor-ripple-N` frames; expected traces marked REFERENCE).

### 14.2 Input overlay [gameplay]

`inputoverlay-background.png`, `inputoverlay-key.png`, `InputOverlayText` colour, and the
`scoreentry-*` digits used for the overlay numbers (initial button labels not skinnable) —
full contract in section 4.5; osu! and osu!catch only; must be enabled in Options
[DOC §7.9, §7.15, §2.3]. Nagoya: **Unsupported** (no registry entries; `InputOverlayText`
key missing [INS `config.rs`]).

### 14.3 Notifications

No legacy skin elements for notifications are documented in the pinned catalog [UNKNOWN].
Notifications do render in the actual client (OBSERVED — V: v0.4.2 row 6, "Welcome to
Nagoya."), but their skinnability is **UNKNOWN**. Classification: **Unverified**.
Verification: a marker-skin lab run should trigger a notification (login welcome, chat
highlight via `match-start.wav` usage [DOC §8.1]) and record whether any skin element
affects the toast; no fixture family is possible until a contract exists. Record per
`docs/manual-verification.md`.

### 14.4 Fonts

Number-font contracts live with their screens: `default-0..9` (hit circle numbers,
section 4.1), `score-0..9` + `score-comma/dot/percent/x/pp` (section 4.5), `scoreentry-*`
(section 4.5). `[Fonts]` keys: `HitCirclePrefix`/`HitCircleOverlap`,
`ScorePrefix`/`ScoreOverlap`, `ComboPrefix`/`ComboOverlap` [DOC §2.4] — nagoya parses all
six with the `HitCircleOverlap` default mismatch (0 vs -2) [INS `config.rs`]. Lazer
hardcodes the ScoreEntry prefix `scoreentry` with overlap 1 (not configurable)
[REF L§3 `LegacySkinExtensions.GetFontPrefix`]. Classification: **Partial** (parse) /
**Unsupported** (render).

### 14.5 Volume and offset overlays

Volume overlay elements (`volume-bg.png`, `volume-bg-effect.png`, `volume-bar.png`) are
**[removed]** [DOC §10.1] — no longer skinnable; whether any current volume overlay is
skinnable is UNKNOWN. Offset wizard: `options-offset-tick.png` + `metronomelow.wav`
(section 13) — DOCUMENTED, Unsupported in nagoya.

### 14.6 Frame-time graph / FPS counter

`fps-0.png`, `fps-1.png`, `fps-2.png`, `fps-3.png`, `fps-4.png`, `fps-5.png`, `fps-6.png`,
`fps-7.png`, `fps-8.png`, `fps-9.png`, `fps-comma.png`, `fps-fps.png` (12 files) were exclusive to the
Stable (Fallback) stream and were **removed with that stream**; they had to be enabled in
Options [DOC §10.2] — **[removed]**, not skinnable in current stable. Whether any current
frame-time display is skinnable: UNKNOWN. Nagoya: Unsupported (no such overlay exists).

### 14.7 Global interface sounds

Key sounds (`key-press-{n}.wav` n=1..4, `key-confirm.wav`, `key-delete.wav`,
`key-movement.wav`), generic clicks (`click-short.wav`, `click-short-confirm.wav`,
`click-close.wav`, `back-button-click/hover.wav`), `shutter.wav` (screenshot), `menuhit.wav`,
`select-expand.wav` — usage per screen in sections 2–3 and 13 [DOC §8.1]. Format hierarchy
`.wav` > `.mp3` > `.ogg` [DOC §9.4]. Nagoya: **Unsupported** (no interface-sound wiring;
`nagoya-client-audio` has hitsound scheduling only [INS audit]).

---

## 15. Cross-cutting contracts and the verification toolkit

### 15.1 Resolution, fallback, and scaling (all screens)

- Provider chain beatmap → user → default [INS `resolver.rs`; REF L§4.3]. Beatmap-local
  skins never use `@2x` and never report a version in lazer [REF L§4.3
  `LegacyBeatmapSkin`]; nagoya has **no beatmap-local skin provider wiring yet** [INS
  audit — nagoya-client-beatmap parses `.osu`/`.osz` only].
- `@2x` HD sprites: doubled dimensions, used from 800 px window height; LowResolution
  ignores HD, HighResolution prefers HD with SD fallback [DOC §9.5]. nagoya strips `@2x`
  from the requested name and tries `{name}@2x.png` then `{name}.png` **per provider**
  (provider-major: beatmap SD beats user HD) [INS `resolver.rs`].
- Transparent-image suppression: an all-alpha-zero PNG stops the provider chain
  [INS `resolver.rs` `PresentTransparent`]; wiki guidance for removing elements via
  transparent images [DOC §9.8].
- Anchoring/origins and suggested SD sizes are per-element (tables above); the game
  rescales/repositions for other resolutions [DOC §9.3]. nagoya carries **no per-element
  origin/anchor/blend/size metadata** (documented milestone gap SK-F60) [INS
  `registry.rs` module doc; audit].
- Animation: frames `{name}-0..` contiguous from 0, gap terminates the sequence, atomic
  per provider, static fallback [INS `resolver.rs`; REF L§5 `GetTextures`]. Exceptions to
  the hyphen separator: `sliderb{n}.png`, `pippidon*{n}.png` (no hyphen) [DOC §3.4, §4.1,
  §9.7] — nagoya's registry uses a single `-` separator for all assets [INS `registry.rs`
  `def()`: gap]. Frame timing: default 60 fps; `AnimationFramerate` exceptions listed per
  element (circleoverlays, sliderball, pippidon, mania notes/lighting excluded)
  [DOC §2.2]; CONFLICTING non-positive-rate semantics (section 4 preamble).
- Version gates: wiki changelog 1.0–2.7 + `latest` + `User` [DOC §2.1]; lazer implements
  8 numeric gates [REF L§2]; **nagoya implements none** [INS audit].
- Sound format hierarchy `.wav` > `.mp3` > `.ogg` [DOC §9.4; REF L§6.1]; looped samples
  are a property of the consumer, not the lookup [REF L§6.2 `SkinnableSound.Looping`].

### 15.2 Verification toolkit

- **Fixture generation:** `python3 tools/client-lab/scripts/skin-lab.py generate <out-dir>
  [family ...]`; `list-families` shows the available families (`cursor`, `f00-empty-ini`,
  `f01-no-ini`, `f02-*`, `f03-*`, `f04-*`, `f05-*`, `f06-colours`, `f07-mania`, `f08-*`,
  `f09-malformed`, `f10-*`, `f11-a/b`, `gameplay-full`); `manifest <package.osk>` prints
  expected lookup traces derived independently from the documented rules. All assets are
  deterministic synthesized markers (identity = top-left marker colour + dimensions;
  audio identity = sine frequency) with a PROVENANCE entry — no third-party pixels or
  samples.
- **Known fixture gaps** (families proposed in this document, not yet implemented):
  `f12-startup`, `f13-menu`, `f14-songselect`, `f15-taiko`, `f16-catch`,
  `f17-mania-stage`, `f18-pause`, `f19-fail`, `f20-ranking`, `f21-replay`, `f22-multi`,
  `f23-options`.
- **Actual-client procedure (macOS stable lab):** tooling
  `tools/osu-stable-opener-macos/` + `tools/client-lab/macos/lab.py` (commands:
  `up`, `experiment --name … --login/--gameplay-suite/--social-suite`, `qualify --runs 3
  --login`, `down`; work artifacts under the git-ignored `tools/client-lab/work/macos/`)
  — see `docs/verification/actual-client-report.md` v0.4.2 "Reproducibility" and
  `docs/verification/macos-stable-environment.md`. Skin installation uses the client's own
  skin folder + Options selection + `Ctrl+Alt+Shift+S` reload [DOC §9.1].
- **Recording conventions:** for every run record client version, server commit SHA,
  procedure steps, expected result, observed result (`docs/manual-verification.md`);
  classify PASS / FAIL / BLOCKED / NOT TESTED and write results to
  `docs/verification/actual-client-report.md`. Only then may a claim be promoted to
  OBSERVED. The Linux dev host remains BLOCKED for stable (ADR-0012).
