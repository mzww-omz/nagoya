# Client skin conformance report — diagnostic fixtures (v0.4.3)

Scope: actual **osu!stable** and **osu!lazer** comparison using the
original diagnostic skin packages from
`tools/client-lab/scripts/make-skin-fixtures.py` (recipe in
`docs/research/client/skinning.md` §13; expected traces in
`docs/research/client/skin-compatibility.md` §5). Every PNG and WAV in
the fixtures is synthesized deterministically by the generator from
solid colors, discs and sine waves; no client assets, extracted
resources or third-party skin files were copied or redistributed.
Client captures and runtime artifacts remain in the git-ignored
`tools/client-lab/work/macos/` laboratory root; this report contains
only the recipe, hashes, procedures and observed classifications.

Classification follows `docs/research/client/gameplay-verification.md`
§0.2: **PASS / FAIL / BLOCKED / NOT TESTED**. Fields that cannot be
observed through the client UI are explicitly marked **NOT TESTED**
rather than inferred.

## 1. Environment and client builds

| Item | osu!stable | osu!lazer |
|---|---|---|
| Client | Stable40, build `b20261118.1`; `osu!.exe` SHA-256 `512b7f90b4d8a43e7895a029b36b4d18b34b35c0f66b4c463f8c2a9da37f37e6` (4,541,728 B) | Local lab build from pinned ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5` plus lab-test-only commits (`cc5da740...`: development endpoint + process-local lab CA trust in the git-ignored source tree; chain/hostname validation unchanged); `osu!` launcher SHA-256 `1cb712b3ff646a4b0d4a8f0a6f97ceea2beb4c0fe428d60a06ea52c6686b8045` |
| Host | MacBook Air Apple M5 (arm64, 10 CPUs), macOS 27.2.1, 16 GiB, Rosetta 2 | Same host |
| Runtime | Whisky 4.8.11 (Wine 11.19), isolated prefix | .NET 10.0.10 runtime, isolated `HOME` (`lazer-home-fresh`) |
| Window / display | 1470 × 956 pt window | 1366 × 796 pt window |
| Network | Isolated lab TLS proxy on loopback :443 → Nagoya release build; `-devserver localhost` | Same lab server via normal development endpoint; lab CA trusted process-locally only |
| Skin input | Direct folder under `Skins/`; selection by config `Skin` or normal **Options → Skin** dropdown; `HighResolution` 0 and 1 tested for F03; `UseSkinCursor=1` | Normal `.osk` import through the client's file-argument import path; selection by `game.dev.ini` `Skin=<GUID>` (GUIDs read from the client's Realm database with a read-only helper) |
| Beatmap fixture | Original synthetic `9201` / `92011` (`Nagoya Lab Replay [Playback]`, 6 center circles) imported via `osu!.exe`; `HighResolution`/skin captured during real gameplay | Same synthetic map imported normally; solo song select → search → start; captured during real gameplay |

Client-current test materials: Stable experiments
`20261220-125229-skin-F03-sd`, `20261220-133954-skin-F03-hd`,
`20261220-134526-skin-F00`, `20261220-135441-skin-F01`,
`20261220-140609-skin-F02`, `20261220-161012-skin-F09` and
`logs/skin-ui-F04`, `logs/skin-ui-F04b`, `logs/skin-ui-F02b`,
`logs/skin-ui-F07`, `logs/skin-ui-F08`; Lazer runs under
`logs/lazer-skin-F00` … `logs/lazer-skin-F09` (frames plus the captured
client runtime log).

## 2. Fixture manifest (same packages run in both clients)

Generated 2026-12-20; `.osk` archives are byte-identical to the folder
packages installed into Stable. `MANIFEST.json` in the git-ignored
`work/macos/skin-fixtures/` records per-file SHA-256 values too.

| Fixture | Purpose | `.osk` SHA-256 |
|---|---|---|
| `F00-empty-ini` | Empty `skin.ini` (v1.0 defaults); magenta SD cursor, cyan hitcircle | `32714d746b7b809c42a3135709eff1b547abf63faafd6af1fa01a8a8a66e5b2f` |
| `F01-no-ini` | No `skin.ini` (documented `latest`); lime cursor, yellow hitcircle | `8c79e1bd3b81c9e89d2964b2b60a230d12efa0558c50b0ff640e3bc73fd2451a` |
| `F02-colors-alpha` | UTF-8 BOM, comments, unknown section/key, malformed lines, duplicate `Combo1`, RGBA combo values | `367a8677cae53700f6ea258fa6a976fa20da4cc4c1a1ecc5e72c30379ebace54` |
| `F02b-inline-dup` | Inline `//` comments in metadata and color; duplicate `Name` | `680c9e5a20931ef39949815545573d0a7f7f40fbc237458f329daa7597e70941` |
| `F03-sd-hd` | Distinct SD/HD cursor, hitcircle and HD-only approachcircle; `Version: 2.0` | `4c8d87e8c6a3511e38c67f710ee57f3ae452181341ec76afe98d76f3291ae134` |
| `F04-animation` | `scorebar-colour-0/1/3` (red/green/blue, gap at 2), `AnimationFramerate: 0.25`, transparent scorebar background | `e37a473acd6ce0fa942a78267b8418afcd107487b3829a7a7822347d711c2f84` |
| `F04b-static-fallback` | Static `scorebar-colour` (yellow) with `AnimationFramerate: 0.25` | `8735a0e1ed07dc992399a3771f6b93af78870ca5fea7aa80fb38c073e86071e1` |
| `F05-hitsounds` | 100 ms sine hitsounds for normal/soft/drum/universal and suffixes | `3fe2ae6c316482d0c991ee9de1058064950db40aa17e427efa8544352414e096` |
| `F06-mania` | Repeated `[Mania]` `Keys: 4` sections with different widths/colors; per-column key/note images | `bcdfc7c4de23161bde5004e798c1d0f06c0c24426d2db13d5562fd98847fbc43` |
| `F07-malformed` | Truncated/corrupt PNG cursor/hitcircle and WAV `hit300`; malformed INI lines; valid magenta approachcircle | `a121d73e897e480832beefac2374e451aa23d99e037b380f5fd8c7217dfdd9a7` |
| `F08-transparent` | Fully transparent hitcircle/overlay/approachcircle; distinct yellow cursor | `7682a1f0f45b9fd1aa14a4a4136438beb9cf064a6a529a61a1822e7def1589c4` |
| `F09-future-version` | Declared future `Version: 9.9`; orange hitcircle, pink cursor | `d6abf89c3605bae915e48cbeb1ab510a9a9a48aa881909ebfe06bfcfc871a4f4` |

## 3. Procedure

- **Stable**: verified the running client was focused and frontmost;
  installed the folder package as a normal skin; selected it through
  the normal UI (or config `Skin` for F03 SD/HD and F09) without
  modifying client validation; imported `9201.osz` and entered the
  synthetic map from song select; captured window frames every
  ~0.35 s and a parked-cursor frame with mouse away from the playfield
  center. Cursor position was parked away from login/UI fields before
  OCR. F03 SD and HD were separate launches with `HighResolution = 0`
  and `HighResolution = 1` respectively (config retained after exit).
- **Lazer**: imported every `.osk` through the client's normal
  file-argument import path into an isolated client home; selected each
  skin via the client's normal skin setting (`game.dev.ini`
  `Skin=<GUID>` persisted by the client) with an isolated restart;
  entered solo song select, filtered to `Nagoya Lab Replay [Playback]`,
  started the map with normal keyboard input, and captured frames from
  gameplay. Skin names and GUIDs were read from the client's Realm
  database in a read-only helper.
- Evidence was analyzed as marker pixel colors/sequences in the
  git-ignored captures: cursor square color, hitcircle/approachcircle
  tint, combo-number visibility and scorebar color over time. No
  proprietary screen design is compared; only format behavior is
  recorded. Tints are the clients' normal combo-color multiplication
  of the skin texture (default first-combo index selects the second
  available combo color in both clients; with default colors that is
  green, so cyan/yellow/orange markers can appear green/dark-green when
  multiplied).

## 4. Results (actual clients)

| Fixture / assertion | osu!stable | osu!lazer | Observed logical outcome and evidence |
|---|---|---|---|
| **F00** empty INI loads; cursor/hitcircle resolve | **PASS** | **PASS** | Stable parked cursor pure magenta `(248,0,248)`; gameplay hitcircle and combo number rendered (cyan texture × default combo tint → green shades). Lazer cursor magenta; hitcircle rendered (green-tinted). Exact resolved `1.0` version and internal diagnostics **NOT TESTED** (not exposed in client UI). |
| **F01** missing INI loads; cursor/hitcircle resolve | **PASS** | **PASS** | Stable cursor pure lime `(0,248,0)`, hitcircle rendered; Lazer cursor lime-ish `(112,240,64)` with green-tinted hitcircle. Exact resolved `latest` numeric value/diagnostic **NOT TESTED**. |
| **F02** BOM/comments/unknown section/bad lines; duplicate `Combo1`; RGBA | **PASS** (loads/isolates) | **PASS** (loads/isolates) | Both loaded playable skin and rejected `Combo3: 999,0,0` while retaining valid settings. Lazer import log: `Unknown section "[UnknownSection]"`, `Failed to process line 13 "Combo3: 999,0,0" ... Color must be specified with 8-bit integer components`, `Unknown section "[Garbage]"`; `[UnknownSection]`/`[Garbage]` also logged for the mania decoder. First-object hitcircle color: Stable **green** (consistent with duplicate `Combo1` replacing/last-wins → `[blue, green]`, first combo index 1 selects green); Lazer **blue** (consistent with both `Combo1` lines appended → `[red, blue, green]`, first combo index 1 selects blue). **Cross-client divergence found (OPEN-03): duplicate combo-color lines are handled differently.** |
| **F02b** inline `//`, duplicate `Name` | **PASS** (loads) | **PASS** (loads) | Lazer import displays `F02b Inline [F02b-inline-dup]` — duplicate `Name` last value wins and trailing inline comment is stripped in the skin configuration (General section); no color parse error logged for `Combo1: 255,0,0 // trailing comment`. Stable loaded with no warning; cursor cyan; first-object hitcircle rendered green (Combo2 / default tint; Combo1 identity not isolated by first-combo index 1). |
| **F03** SD/HD selection; `@2x` lookup | **PASS** (selection) / hitcircle HD color **NOT TESTED** | **PASS** (`@2x`) / hitcircle HD color **NOT TESTED** | Stable `HighResolution=0`: blue HD cursor square (`@2x`) used, green **SD** hitcircle visible, HD-only approachcircle not selected (default ring used). Stable `HighResolution=1`: blue HD cursor used and HD-only approachcircle selected (green-tinted filled HD disc; it covers the hitcircle marker at 1×). Lazer (HD sprites always enabled for legacy user skins): blue HD cursor used; HD-only filled approachcircle rendered green-tinted and overlapped the hitcircle marker. Direct pixel isolation of `hitcircle@2x` under the filled approachcircle marker was not possible with this fixture design → hitcircle-specific HD magnitude **NOT TESTED**; SD-vs-HD selection is proven by the HD-only approachcircle and cursor differences. Stable 800-pixel threshold not probed (config was explicit 0/1 at 956-pt window height). |
| **F04** animation contiguous prefix and gap | **PASS** (prefix/gap); exact frame timing **NOT TESTED** | **PASS** (prefix/gap); exact frame timing **NOT TESTED** | Both clients rendered frames 0 (red) and 1 (green) of `scorebar-colour`; frame 3 (blue) was **never** rendered across captured gameplay frames (frame 2 gap stops the sequence). Stable logged `Error in [General] Line 3: Expected type int32 (name = AnimationFramerate)` and displayed the skin warning `One or more errors occurred while loading your skin.` for the decimal `0.25` value; Lazer did not log an error for the decimal value (integer config parse failed silently and fell back to `1000 / frame_count` = 500 ms per frame; observed alternating red/green at ~0.5–1 s). No blue marker was seen in either client. Exact selected frame times were sampled at ~0.35–0.6 s resolution → **NOT TESTED** at millisecond precision. |
| **F04b** static fallback for animatable element | **PASS** | **PASS** | Both rendered the constant yellow `scorebar-colour` throughout captured gameplay (Stable also displayed the same decimal `AnimationFramerate` warning as F04). Missing hitcircle/approachcircle in the fixture fell back to the clients' classic/default hitcircle and approach ring. |
| **F05** hitsound identity/audibility | **BLOCKED** / **NOT TESTED** | **BLOCKED** / **NOT TESTED** | Package imports/installs without error (Lazer import log `Imported F05 Hitsounds`; Stable folder installed), but the lab has no calibrated loopback audio capture and automated audible verification is unavailable; bank/suffix/extension selection and PCM identity are **NOT TESTED**. |
| **F06** mania repeated sections/keys/notes | **NOT TESTED** | **NOT TESTED** | Package installs/imports (`Imported F06 Mania`), but no original mania beatmap was generated/driven in this verification window; mania stage/column/key rendering and duplicate-keycount precedence are **NOT TESTED** (not inferred from imports). |
| **F07** malformed assets fallback, no crash | **PASS** (fallback/no crash) | **PASS** (fallback/no crash) | Stable displayed `One or more errors occurred while loading your skin.` and rendered the default classic cursor and hitcircle fallback (corrupt cursor/hitcircle rejected); valid approachcircle is combo-tinted and could not be visually isolated under the default fallback coloring → approach-marker pixel identity **NOT TESTED**. Lazer logged no uncaught exception and rendered default classic cursor/hitcircle fallback without crashing; corrupt assets were rejected rather than partially displayed. |
| **F08** transparent suppression | **PASS** | **PASS** | Both clients left the playfield center free of hitcircle/approachcircle (no fallback circle drawn) while rendering the fixture's yellow cursor; transparent images stop provider fallback as documented. Combo digits still appeared from the fallback digit font where the fixture's font frames were absent/transparent (not a circle fallback). |
| **F09** unknown future version `9.9` | **PASS** (loads/renders) | **PASS** (loads/renders) | Both clients accepted the package without a visible loading warning and rendered its pink cursor and orange hitcircle (dark green after default combo tint). Internal declared-vs-resolved version diagnostics/warning are **NOT TESTED** (not exposed in client UI). |

## 5. Unresolved-question evidence carried forward

- **OPEN-01 (future version):** F09 `Version: 9.9` loaded and rendered in
  both actual clients without rejecting the package; no visible warning
  was observed. Exact internal version resolution remains **NOT TESTED**.
- **OPEN-02/OPEN-03 (inline comments, duplicate values/combo order):**
  F02b confirms inline `//` is stripped from General metadata and colors
  in Lazer and the duplicate `Name` last value wins; F02 shows both
  clients tolerate BOM/comments/unknown sections/bad lines, but they
  differ on duplicate `Combo1` handling (Stable appears last-wins,
  Lazer appends). First-object combo color uses combo index 1 (the
  second entry) in both actual clients, which must be reflected in
  fixture expectations; `Combo1`-only color assertions are masked by
  this offset.
- **OPEN-05 (SD/HD threshold):** explicit Stable `HighResolution=0`
  ignored `approachcircle@2x` (SD/default ring) while `HighResolution=1`
  and Lazer selected the `@2x` approachcircle/cursor; the 800-pixel
  auto-threshold was not separately probed. Hitcircle `@2x` pixel color
  was overlapped by the diagnostic filled approachcircle and is
  **NOT TESTED** in isolation.
- **OPEN-06 (animation/gap/timing):** both clients stop at the first
  missing frame (frame 3 unused) and support static fallback; decimal
  `AnimationFramerate` is rejected/warned by Stable (`Expected type
  int32`) and silently ignored by Lazer. Precise BPM/event timing remains
  **NOT TESTED**.
- **OPEN-08 (mania):** actual-client mania testing remains **NOT TESTED**.
- **OPEN-12 (malformed decode):** corrupt PNGs did not crash either
  client; both fell back to original defaults for affected elements with
  no partial-resource display. Corrupt WAV behavior was not audibly
  tested (**BLOCKED/NOT TESTED**).

## 6. Limitations and evidence retention

- No audio capture device/loopback path was available in the lab, so
  F05 hitsound identity and corrupt-WAV playback are **BLOCKED/NOT
  TESTED**; output-device presence is not audible verification.
- No just-in-time mania beatmap fixture was produced in this run, so
  F06 is **NOT TESTED**; no claim is promoted from its successful import.
- Screenshot sampling (~0.35–0.6 s) cannot establish millisecond
  animation timing; only logical frame inclusion/exclusion and static
  fallback are claimed.
- Combo-color multiplication by the clients' first combo color (index
  1) changes marker hues; results above state both raw marker identity
  and observed tinted color rather than comparing proprietary screen
  design.
- Raw frame captures, client logs, `MANIFEST.json` and lab helpers stay
  in the git-ignored `tools/client-lab/work/macos/` root; only this
  report, the fixture generator
  (`tools/client-lab/scripts/make-skin-fixtures.py`) and its documented
  hashes are committed.

---

## 7. Phase II diagnostic probes (2026-12-21, macOS/Wine host-specific)

Scope: five additional original synthetic fixtures (`F10`–`F14`, generated
by the committed `make-skin-fixtures.py`, recipe in `skinning.md` §13)
run against the actual Stable client on the macOS laboratory host
(`Stable40` build `b20261118.1`, `osu!.exe` SHA-256
`512b7f90…37f37e6`, Whisky 4.8.11 / Wine 11.19, macOS 27.2.1 arm64,
1470×956 logical window, guest mode, `HighResolution=0`,
`UseSkinCursor=1`).

**Host-specific evidence policy.** These are **RUNTIME-OBSERVED** results
on a Wine/macOS host. The mission owner confirmed that fine-grained
stable behavior can differ from the Windows target; readable
reverse-engineered binary evidence (`binary-evidence-index.md`) is the
source of truth where available. None of the results below is promoted
to a universal Windows-stable contract.

### 7.1 Fixture hashes (committed generator; same `.osk` byte identity)

| Fixture | Purpose | `.osk` SHA-256 |
|---|---|---|
| `F10-combo-dup-order` | Out-of-order `Combo2`/`Combo1` + duplicate `Combo1`; white hitcircle for tint probing | `8e70e6d398277bc12f306dcbbe7b7af27a0a82f0fc06134c4f2dac5d3db56184` |
| `F11-inline-color` | `Combo2: 0,255,0 // trailing comment`; white hitcircle | `e8fadda59b53b0d641323efae6032e665a1d4d7cc700bed2f3dbd9601e323a6a` |
| `F12-animation-timing` | Scorebar 3-frame R/G/B contiguous animation; `AnimationFramerate: 1` | `336eea7c81c35398ec72dd3954f03793893a37973c325ea7df5fe3075958cc3e` |
| `F13-palette-transparent` | Palette+tRNS fully transparent hitcircle/approachcircle; yellow cursor | `c862cde55bbe5638ef3b4a3859001328f89095a37d35e1c25478fd1d23b28fc1` |
| `F14-reload-base` | Reload base: red cursor, white hitcircle | `317ce2f1d1eeeb1601b644f5dc1b4701d6bd42021da949f93e1d81b0a3418cdd` |
| `F14-reload-updated` | Same filenames: green cursor, cyan hitcircle | `cff2c9a656208c368214b84627f52ad37403f9de42d0cd807c6ac8e842d2332b` |

Generator command: `python3 tools/client-lab/scripts/make-skin-fixtures.py`
(18 fixtures total; deterministic bytes; no external assets). Raw
captures/logs are under `tools/client-lab/work/macos/logs/skin-phase2-*`
and `experiments/*-skin-phase2-*` (git-ignored).

### 7.2 Procedure

Committed driver:
`python3 tools/client-lab/macos/skin_phase2_probe.py <fixture> --tag <tag>
--seconds <n> --interval <s> [--reload-updated <fixture>]`.

It installs the fixture as a normal folder under the lab prefix `Skins/`,
selects it via configuration (`Skin`, `HighResolution`, `UseSkinCursor`),
launches the actual client through `lab.py` without requiring login,
imports/uses the synthetic `9201` beatmap through the client's normal
file-argument path, enters song select, selects `Nagoya Lab Replay`,
captures parked-cursor frames and timestamped gameplay frames, and for
`--reload-updated` overwrites the same skin folder and sends
`Ctrl+Alt+Shift+S` at song select. No client binary, validation or
integrity check was modified.

Procedure notes: stable song-select search filters when the query is
committed with Return; the driver selects the map panel directly first
and only falls back to search. All observations are from captured
window frames (pixel classification) and OCR.

### 7.3 Results

| Fixture / assertion | Result | Observed logical outcome | Evidence class / limitation |
|---|---|---|---|
| **F10** duplicate/out-of-order combo colour model | **PASS** (observation) | First hit circle (combo number 1) rendered **green** `(0,255,0)`, consistent with slot model `[Combo1 last-wins=yellow, Combo2=green]` and first-object combo index 1 selecting green; append model `[green, red, yellow]` would select red. | RUNTIME-OBSERVED macOS/Wine. Matches prior macOS Stable F02 and conflicts with lazer append reference. Stable Windows contract remains UNKNOWN; strict/legacy/lazer profiles stay selectable. |
| **F11** inline `//` comment on colour value | **PASS** (observation) | `Combo2: 0,255,0 // trailing comment` parsed (first hit circle green), i.e. inline comment stripped before value parse. | RUNTIME-OBSERVED macOS/Wine; matches REFERENCE `LegacyDecoder.StripComments`. Stable contract still UNKNOWN until Windows/binary evidence. |
| **F12** integer `AnimationFramerate: 1` timing | **PASS** (timing observation) | Scorebar-colour cycled R→G→B→R… with ~0.88–0.90 s sampled duration per frame at 0.1 s capture cadence (~1 s per frame expected from `1000/rate`). Three contiguous frames looped; no gap. | RUNTIME-OBSERVED macOS/Wine; capture cadence 0.1 s, not millisecond-precise. Non-positive/absent rate semantics NOT TESTED; per-element exceptions remain REFERENCE/UNKNOWN. |
| **F13** palette+tRNS transparent suppression | **PASS** | Fully transparent palette+tRNS hitcircle/approachcircle produced no circle and no fallback classic circle; cursor rendered. | RUNTIME-OBSERVED macOS/Wine. Confirms documented suppression extends to palette+tRNS on this host; Nagoya implementation still lacks detection (GAP-R12). |
| **F14** skin reload via `Ctrl+Alt+Shift+S` at song select | **BLOCKED / INCONCLUSIVE** | Folder files were replaced (cursor red→green, hitcircle white→cyan) and the chord was delivered (`keycode 1` with Control+Option+Shift); parked cursor remained **red** before and after; no visible reload. | RUNTIME-OBSERVED negative on macOS/Wine; cannot distinguish host/chord delivery from stable reload caching/deferral. Do not conclude Windows behavior. Reload scope remains UNKNOWN (M12). |
| **Audio / mania / other screens** | **NOT TESTED / BLOCKED** | No calibrated audio capture; no mania map driven; broader screen families not run. | Standing limitations §6. |

### 7.4 Evidence retention and limits

- Captures, logs and `result.json` remain git-ignored; this report commits
  only fixture recipes, hashes, procedures and classifications.
- Frame classification used pure-colour pixel counts in the central
  playfield and scorebar regions; marker colours are synthesized and
  distinct.
- macOS/Wine observations are not used to close OPEN items as universal
  stable facts. They refine host-specific behavior and corroborate
  reference/binary metadata where aligned.
