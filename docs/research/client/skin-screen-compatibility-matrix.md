# Skin screen compatibility matrix — element families vs. the current nagoya implementation

Research deliverable, branch `research/stable-skinning`. Companion to
`skin-screen-coverage.md` (per-screen element contracts and verification procedures —
section references `§N` below point there), `skinning.md`, and `skin-compatibility.md`.
Evidence labels (OBSERVED / INSPECTED / DOCUMENTED / REFERENCE / INFERRED / UNKNOWN /
CONFLICTING) and citation shorthand are defined in `skin-screen-coverage.md` §0.2–0.3 and
follow the committed `skin-implementation-gap-analysis.md` exactly.

**Honest status (summary):** the current implementation renders only osu! hit circles +
approach circles headlessly [INSPECTED — `crates/nagoya-client-render`
`snapshot_to_commands`]. Stable observation is BLOCKED on the Linux dev
host (ADR-0012), but the separate macOS lab ran original diagnostic skin fixtures
against Stable and Lazer. See [client-skin-conformance.md](../../verification/client-skin-conformance.md).
The matrix distinguishes partial reference-client observations from the broader
per-screen test procedures, which remain unexecuted as written. Where a screen was
reached with the default skin, that reachability is not skin evidence.

## 1. Legend

**Nagoya support** (relative to the current implementation; definitions in coverage §0.6):
**S** Supported · **P** Partial · **U** Unsupported · **V** Unverified.

**Stable verification status:**

| Code | Meaning |
| :-- | :-- |
| **NT** | NOT TESTED for the indicated family/procedure; macOS-lab procedure defined in coverage §N. |
| **PART** | Partial actual Stable observation from the separate Mac F-series report; broader family/remaining semantics NOT TESTED. |
| **NT\*** | NOT TESTED for skin behavior, but the screen itself was reached/rendered with the default skin [OBSERVED — V: v0.4.2 row N cited]. |
| **BLK** | BLOCKED on an upstream dependency (stated in Notes): multiplayer server support not verified with any actual client; audio capture NOT TESTED (V: v0.4.2 row 18, manual listening required). |

**Priority:** **P0** required for playable osu! gameplay parity · **P1** gameplay-visible
breadth (other rulesets, spinners, pause/fail, cursor/input overlay, countdown) · **P2**
screen chrome outside gameplay (menu, song select, ranking, replay, skin selection) ·
**P3** cosmetic detail, removed elements, undocumented surfaces.

## 2. Compatibility matrix

| # | Screen | Customization surface (element families) | Nagoya | Format-contract evidence | Stable verification | Pri. | Notes / remaining uncertainty |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| M01 | Startup/loading | Welcome elements: `welcome_text.png`, `welcome.wav`, `seeya.wav` | U | DOC §7.1, §8.1 | NT (cov. §1) | P2 | Supporter-gated on stable; no fixture family yet (proposed `f12-startup`). |
| M02 | Startup/loading | Skin loading & missing-element fallback mechanism | P | DOC §2.1, §9.1; REF L§2; INS `package.rs`/`manager.rs`/`resolver.rs` | PART (Mac F00/F01/F07/F09) | P0 | Import + generation switching fixture-tested (F00/F01/F02/F10/F11); nagoya requires `skin.ini` at package root (lazer normalizes — profile difference, OPEN). Foundation for all other rows. |
| M03 | Main menu | Menu images: `menu-background.jpg` (JPG only), `welcome_text.png`, `menu-snow.png` | U | DOC §7.1 | NT (cov. §2) | P2 | `menu-background.jpg` is JPG — marker identity via dimensions/hash, not exact pixels. |
| M04 | Main menu | Shared button chrome: `button-left/middle/right.png` | U | DOC §7.2 | NT (cov. §2) | P2 | Nine-slice splicing is a lazer loader-store special case [REF L§4.2]; stable behavior UNKNOWN. |
| M05 | Main menu | Menu sounds: `menu-*-click/hover.wav`, `heartbeat.wav`, `menuhit.wav`, `click-*.wav`, `shutter.wav` | U | DOC §8.1 | NT + BLK-audio (cov. §2) | P3 | Audio capture NOT TESTED (V r18); needs manual listening pass. |
| M06 | Main menu | `MenuGlow` colour, menu `star2.png`/cursor usage | U | DOC §2.3, §7.16; REF L§4.1 | NT (cov. §2, §14) | P3 | `MenuGlow`/`StarBreakAdditive` keys missing in nagoya [INS `config.rs`]; supporter-gated. |
| M07 | Song select | Chrome: `songselect-top.png`, `songselect-bottom.png`, `selection-tab.png`, `menu-back.png` | U | DOC §7.16 | NT\* V r20/21 (cov. §3) | P2 | Screen reachable with default skin (import + leaderboard rendering OBSERVED); resolution-dependent top-bar repetition untested. |
| M08 | Song select | Selection buttons: `selection-mode/mods/random/options.png` + `_over` variants | U | DOC §7.16 | NT\* V r20 (cov. §3) | P2 | v1.0 vs v2.0+ anchor change; nagoya has no version gates [INS audit]. |
| M09 | Song select | Mode select overlay: `mode-{osu,taiko,fruits,mania}{,-med,-small}.png` (12) | U | DOC §7.17 | NT (cov. §3) | P3 | `mode-*-small` doubles as `menu-snow.png` fallback. |
| M10 | Song select | Mod icons: `selection-mod-*.png` (32 table rows; pinned wiki count is 32 after Phase II recount) | U | DOC §7.4 | NT (cov. §3) | P3 | Source-count discrepancy C-1 resolved to 32; `freemodallowed`/`touchdevice` have no in-game image. |
| M11 | Song select | Panels & ratings: `menu-button-background.png`, `star.png`, `star2.png`, `rank-forum.png`, `ranking-*-small.png` (8), `SongSelectActive/InactiveText` | U | DOC §7.16, §7.13, §2.3 | NT\* V r21 (cov. §3) | P2 | `SongSelect*Text` keys missing [INS `config.rs`]; v2.2+ thumbnail behavior untested. |
| M12 | Song select | User panel & chat overlay visuals | V | UNKNOWN (no documented elements; DOC CI functional only) | NT (cov. §3) | P3 | No format contract exists; a lab run must first establish whether anything is skinnable. |
| M13 | Song select | Song-select & chat sounds: `select-expand/difficulty.wav`, `menuclick.wav`, `menuback.wav`, `key-press-{n}.wav`, `key-confirm/delete/movement.wav`, `click-close.wav` | U | DOC §8.1 | NT + BLK-audio (cov. §3) | P3 | Chat input sounds are the only documented chat-adjacent skin contract. |
| M14 | Gameplay osu! | `hitcircle.png` + `approachcircle.png` | **S** | DOC §3.3 | PART (Mac F00–F03/F07/F08) | P0 | Only elements mapped by the headless renderer, with combo-colour tints [INS render crate]; combo index = circle ordinal (placeholder) [INS audit]. |
| M15 | Gameplay osu! | Circle family remainder: `hitcircleoverlay.png`, `default-0..9.png`, `followpoint.png`, `lighting.png`, `hitcircleselect.png` | P | DOC §3.2–3.3; REF L§9.1 | PART (Mac F02/F08; circle/overlay/digit subset) | P0 | Registered/resolved with default fallbacks, not rendered; `HitCircleOverlap` default 0 vs documented -2 (profile difference); `hitcircleselect` is editor-only. |
| M16 | Gameplay osu! | Slider family: `sliderstart/endcircle(+overlay)`, `reversearrow`, `sliderfollowcircle`, `sliderb/-nd/-spec`, `sliderpoint10/30`, `sliderscorepoint`, `sliderendmiss`/`slidertickmiss` (lazer-only) | P | DOC §3.4, §3.7; REF L§5, L§9.1 | NT\* V r22 (cov. §4) | P0 | `sliderscorepoint` + miss indicators not in registry; `sliderb` frame separator gap (registry `-` vs documented none); no version gates for `sliderpoint*` (v1.0-only). |
| M17 | Gameplay osu! | Spinner family: shared 4 (`spinner-approachcircle/rpm/clear/spin`) + old 4 + new 5 | P | DOC §3.5; REF L§9.1 | NT (cov. §4) | P1 | Only the 4 shared reps registered; old/new families and `SpinnerBackground`/`SpinnerNoBlink`/`SpinnerFadePlayfield`/`SpinnerFrequencyModulate` keys all missing. |
| M18 | Gameplay osu! | Judgements/particles/comboburst: `hit0/50/100/300/300g/300k`, `hit100k`, `particle50/100/300`, `comboburst(+{n})` | P | DOC §7.8, §3.6, §3.1 | NT\* V r22 (cov. §4) | P0 | `hit100k` and all particles absent from registry; `CustomComboBurstSounds` implemented as BOOL vs documented comma-list (type mismatch); `ComboBurstRandom` missing. |
| M19 | Gameplay osu! | HUD: `scorebar-bg/colour/ki/kidanger/kidanger2/marker`, `score-0..9` + `comma/dot/percent/x/pp`, `scoreentry-*` (14), `inputoverlay-background/key` | P | DOC §7.11–7.12, §7.15, §7.9 | PART (Mac F04/F04b scorebar) | P0 | Only `scorebar-bg`/`scorebar-colour` reps + programmatic `score` digits exist; `score-pp` lazer-only; `InputOverlayText` key missing. |
| M20 | Gameplay osu! | Playfield overlays & countdown: `play-skip`, `play-unranked`, `play-warningarrow`, `arrow-pause/warning(/generic?)`, `section-pass/fail`, `masking-border`, `multi-skipped`, `count1/2/3`, `go`, `ready` | U | DOC §7.6–7.7 | NT (cov. §4) | P1 | `arrow-generic.png` named in v2.6 changelog but undocumented as an element [DOC §12.1] — contract ambiguous. |
| M21 | Gameplay osu! | Config keys: `[General]`/`[Colours]`/`[Fonts]` osu!-relevant | P | DOC §2.2–2.4; REF L§3; CONF (framerate semantics) | PART (Mac F02/F02b/F04/F09) | P0 | Profile differences stated in coverage §4.7: combo-colour duplicate handling (last-wins vs append), non-documented fallback defaults, `AnimationFramerate` ≤0 semantics, `HitCircleOverlap` default. |
| M22 | Gameplay osu! | Hitsound banks: `normal/soft/drum-` × `hitnormal/hitclap/hitfinish/hitwhistle/slidertick/sliderslide/sliderwhistle` | P | DOC §8.5; REF L§6 | NT + BLK-audio (cov. §4) | P0 | Banks + 7 kinds registered/resolved [INS `registry.rs`]; no gameplay wiring (volume config, layered hitsounds, custom banks absent) [INS audit]. |
| M23 | Gameplay osu! | Other gameplay sounds: `count*.wav`/`gos`/`readys`, `comboburst(+{n})`/`combobreak`, `failsound`, `sectionpass/fail`, `spinnerspin/bonus(+max, lazer-only)`, `nightcore-*`, `fountain-shoot` (lazer-only), `applause(+{g})`, `pause-loop`, `rank-up/down` (lazer-only) | U | DOC §8.2–8.5 | NT + BLK-audio (cov. §4) | P2 | Lazer-only sounds flagged per wiki; no sample wiring beyond hitsound scheduling. |
| M24 | Gameplay taiko | Circles & notes: `taikohitcircle/taikobigcircle(+overlays)`, `taiko-glow`, shared `approachcircle`/`lighting` | P | DOC §4.3 | NT (cov. §5) | P1 | 4 name-matching registry reps; **no taiko render path exists** [INS render crate]; tint equations OPEN (registry module doc). |
| M25 | Gameplay taiko | Playfield: `taiko-bar-left/right(+glow)`, `taiko-drum-inner/outer`, `taiko-barline`, `taiko-slider(-fail)`, `taiko-flower-group` | P | DOC §4.4–4.5 | NT (cov. §5) | P1 | Only `taiko-bar-left`/`taiko-bar-right` reps registered; v2.1 position split ungated; several BMS flags "suspected bug" [DOC §12.8]. |
| M26 | Gameplay taiko | Pippidon (`pippidonidle/fail/kiai/clear{n}.png`), hit bursts (`taiko-hit*`), drumrolls (`taiko-roll-middle/end`), shaker (`spinner-warning`) | U | DOC §4.1–4.2, §4.6–4.7 | NT (cov. §5) | P2 | Registry `pippidon-idle/hit/kiai` names **do not match** documented filenames (no-hyphen frames) — mapping defect; no registry counterparts for the rest. |
| M27 | Gameplay taiko | Taiko samples: `taiko-normal/soft/drum-*.wav` | U | DOC §8.5; REF L§6.3 | NT (cov. §5) | P2 | Lazer inserts `taiko-` into lookup names; nagoya has no taiko sample wiring. Requires a synthetic taiko beatmap (none in lab). |
| M28 | Gameplay catch | Catcher states: `fruit-catcher-idle/fail/kiai-{n}.png`, `fruit-ryuuta-{n}.png` | P | DOC §5.1 | NT (cov. §6) | P1 | `fruit-ryuuta` name matches (P); registry `catcher-*` names mismatch documented `fruit-catcher-*` (U); v2.3 gate absent. |
| M29 | Gameplay catch | Fruits & overlays: `fruit-pear/grapes/apple/orange/bananas/drop(+overlay)`, `comboburst-fruits`, shared `lighting` | P | DOC §5.2–5.3; REF L§9.3 | NT (cov. §6) | P1 | Only `comboburst-fruits` + shared `lighting` registered; fruit list absent; registry `hyperdash*` entries have no documented counterpart (mapping defect); lazer fruit-name mapping differs [REF L§10.11]. |
| M30 | Gameplay catch | `[CatchTheBeat]` colours: `HyperDash`, `HyperDashFruit`, `HyperDashAfterImage` | P | DOC §2.5; REF L§3 | NT (cov. §6) | P1 | All three parsed [INS `config.rs`]; RGBA honored vs wiki RGB-with-default-alpha (minor profile difference). |
| M31 | Gameplay mania | Keys & notes & holds: `mania-key{1,2,S}(D)`, `mania-note{1,2,S}(H/L/T)` | P | DOC §6.3–6.8 | NT (cov. §7) | P1 | Only `mania-key1`/`mania-note1` reps registered; hold parts and default key-layout table not implemented. |
| M32 | Gameplay mania | Stage & lighting: `mania-stage-left/right/bottom/light/hint`, `mania-warningarrow`, `lightingN/L` | P | DOC §6.9–6.10 | NT (cov. §7) | P1 | Only `lightingN`/`lightingL` reps registered; stage elements absent. |
| M33 | Gameplay mania | Judgements & comboburst: `mania-hit0/50/100/200/300/300g`, `comboburst-mania` | P | DOC §6.1–6.2 | NT (cov. §7) | P1 | `mania-hit200`/`mania-hit300g` absent from registry; ranking-screen root-directory rule unimplemented. |
| M34 | Gameplay mania | `[Mania]` config breadth (~59 documented keys per keycount) | P | DOC §2.6; REF L§8 | NT (cov. §7) | P1 | nagoya implements only `Keys`, `ColumnWidth` (default 30 vs reference 48), `NoteImage{N}`, `KeyImage{N}`; ~55 keys missing; no 1.6 scale factor, no HitPosition clamp [INS `config.rs`]; `Colour#` index-base conflict source-internal [DOC §12.3]. |
| M35 | Pause overlay | `pause-overlay.png`, `pause-back/continue/retry/replay.png`, `arrow-pause.png` | P | DOC §7.10, §7.6 | NT (cov. §8) | P1 | Only `pause-overlay` rep registered; no pause screen exists; no-stretch transparent-border rule untested. |
| M36 | Pause overlay | Pause sounds: `pause-loop.wav` (looped), `pause-*-click/hover.wav` | U | DOC §8.4, §8.1 | NT + BLK-audio (cov. §8) | P2 | `pause-hover.wav` usage blank on wiki [DOC §12.12]. |
| M37 | Fail overlay | `fail-background.png` (stretches), shared `pause-back/retry`, `arrow-pause`, `failsound.wav`, `section-fail.png` | P | DOC §7.10, §7.6, §8.2 | NT (cov. §9) | P1 | Only `fail-background` rep registered; stretch-vs-no-stretch contrast with pause overlay untested. |
| M38 | Ranking/results | Panel/labels/graph: `ranking-panel/title/accuracy/maxcombo/perfect/graph.png` | U | DOC §7.14 | NT\* V r22 (cov. §10) | P2 | Results screen reachable with default skin (OBSERVED); v1.0 vs v2.0+ coordinates ungated in nagoya. |
| M39 | Ranking/results | Grades: `ranking-XH/X/SH/S/A/B/C/D.png` + `-small` (16) | U | DOC §7.13 | NT\* V r22 (cov. §10) | P2 | Small grades also appear in song select/breaks (cross-screen origins). |
| M40 | Ranking/results | Buttons: `ranking-replay.png` (v1.0-only), `ranking-retry.png`, `pause-replay/retry.png`, `ranking-winner.png` (multi) | U | DOC §7.14, §7.10 | NT\* V r22 (cov. §10) | P2 | `ranking-retry` version exclusivity is source-internal CONFLICTING [DOC §12.13]. |
| M41 | Ranking/results | Ranking hit-burst hierarchy + `applause.wav`/`applause-{g}.wav` | U | DOC §9.6, §7.8, §8.4 | NT (cov. §10) | P2 | Static-over-animated hierarchy and mania root-directory exception unimplemented; per-grade applause lazer-only in effect. |
| M42 | Ranking/results | Extended/online results screen | V | UNKNOWN (surface); DOC CI (function) | NT (cov. §10) | P3 | No dedicated elements documented; shared elements apply where used [INFERRED]. |
| M43 | Replay playback | Replay playback controls (seek/speed/pause chrome) | V | UNKNOWN (no documented elements) | NT (cov. §11) | P2 | No format contract; gameplay elements re-used during playback [INFERRED]; replay download endpoint exists server-side (ADR-0011) for lab use. |
| M44 | Multiplayer | Lobby: `menu-button-background.png` (waiting-room button), `match-*.wav` (6), lobby chrome | U (chrome V) | DOC §7.16, §8.1; UNKNOWN (chrome) | BLK (cov. §12) | P3 | Blocked upstream: multiplayer rooms need server support not verified with any actual client (lazer hubs 404 per known gaps). |
| M45 | Multiplayer | In-match & results: `multi-skipped.png`, `scoreentry-percent.png`, `ranking-winner.png` + re-used gameplay/ranking elements | U | DOC §7.6, §7.15, §7.14; INFERRED (re-use) | BLK (cov. §12) | P3 | Same upstream blocker as M44. |
| M46 | Settings/options | Offset wizard & options sounds: `options-offset-tick.png`, `metronomelow.wav`, `check-on/off.wav`, `sliderbar.wav`, `whoosh.wav` (disabled), `menu-options-*` | U | DOC §7.5, §8.1 | NT (cov. §13) | P3 | `menu-back.png` explicitly does NOT override the Options back button [DOC §7.16]. |
| M47 | Settings/options | Skin selection UI & `.osk` import/export | P | DOC §2.2, §9.1; REF L§appendix; INS `package.rs` | PART (Mac normal folder selection; archive normalization untested) | P2 | Import mechanism fixture-tested (F10/F11) but no UI; selector uses folder names [DOC §2.2]; root-folder profile difference vs lazer OPEN; stable import behavior UNKNOWN. |
| M48 | Settings/options | Volume overlay: `volume-bg.png`, `volume-bg-effect.png`, `volume-bar.png` | U (n/a) | DOC §10.1 (**removed**) | NT (cov. §13–14) | P3 | Removed from skinning for an unknown reason; current volume overlay skinnability UNKNOWN. |
| M49 | Global | Cursor family: `cursor.png`, `cursormiddle.png`, `cursortrail.png`, `cursor-ripple.png`, `cursor-smoke.png`, `star2.png` | U | DOC §7.3, §7.16; REF L§9.1; CONF (ripple scale/alpha, REF L§10.2) | PART (Mac F00/F01/F03/F07–F09 cursor only) | P1 | Family entirely absent from registry [INS audit]; `CursorCentre/Expand/Rotate` parsed but unconsumed; `CursorTrailRotate` missing; existing skin-lab.py `cursor` family (REFERENCE traces). Gameplay-visible → P1. |
| M50 | Global | Input overlay: `inputoverlay-background.png`, `inputoverlay-key.png`, `InputOverlayText`, `scoreentry-*` digits | U | DOC §7.9, §7.15, §2.3 | NT (cov. §14) | P2 | osu!/catch only; Options-gated; key missing in nagoya. |
| M51 | Global | Notifications | V | UNKNOWN (no documented elements) | NT\* V r6 (cov. §14) | P3 | Notifications render in the actual client (OBSERVED, default skin) but skinnability UNKNOWN; no fixture family possible until a contract exists. |
| M52 | Global | Frame-time graph / FPS counter: `fps-0..9.png`, `fps-comma.png`, `fps-fps.png` | U (n/a) | DOC §10.2 (**removed** with Stable Fallback stream) | NT (cov. §14) | P3 | Not skinnable in current stable; any current frame-time display skinnability UNKNOWN. |
| M53 | Global | Global interface sounds: `key-press-{n}.wav`, `click-short(-confirm).wav`, `click-close.wav`, `back-button-*.wav`, `shutter.wav`, `menuhit.wav`, `select-expand.wav` | U | DOC §8.1, §9.4 | NT + BLK-audio (cov. §14) | P3 | No interface-sound wiring in `nagoya-client-audio` [INS audit]. |

## 3. Summary counts

### 3.1 Matrix rows (element families) per support class, per screen

| Screen | Supported | Partial | Unsupported | Unverified | Rows |
| :-- | :-: | :-: | :-: | :-: | :-: |
| Startup/loading | 0 | 1 (M02) | 1 (M01) | 0 | 2 |
| Main menu | 0 | 0 | 4 (M03–M06) | 0 | 4 |
| Song select | 0 | 0 | 6 (M07–M11, M13) | 1 (M12) | 7 |
| Gameplay osu! | 1 (M14) | 7 (M15–M19, M21, M22) | 2 (M20, M23) | 0 | 10 |
| Gameplay osu!taiko | 0 | 2 (M24, M25) | 2 (M26, M27) | 0 | 4 |
| Gameplay osu!catch | 0 | 3 (M28–M30) | 0 | 0 | 3 |
| Gameplay osu!mania | 0 | 4 (M31–M34) | 0 | 0 | 4 |
| Pause overlay | 0 | 1 (M35) | 1 (M36) | 0 | 2 |
| Fail overlay | 0 | 1 (M37) | 0 | 0 | 1 |
| Ranking/results | 0 | 0 | 4 (M38–M41) | 1 (M42) | 5 |
| Replay playback | 0 | 0 | 0 | 1 (M43) | 1 |
| Multiplayer | 0 | 0 | 2 (M44, M45) | 0 | 2 |
| Settings/skin selection | 0 | 1 (M47) | 2 (M46, M48) | 0 | 3 |
| Global UI resources | 0 | 0 | 4 (M49, M50, M52, M53) | 1 (M51) | 5 |
| **Total** | **1** | **20** | **28** | **4** | **53** |

### 3.2 Element-level registry coverage vs. the documented catalogs [INSPECTED — `crates/nagoya-client-skin/src/registry.rs`]

| Catalog (pinned wiki pages; counts per `skin-resource-catalog.md` §1.3) | Documented elements | Registry / programmatic representation | Mapped by renderer |
| :-- | :-: | :-: | :-: |
| `Skinning/osu!/en.md` | 47 | 32 (22 registry + 10 programmatic `default-0..9`) | 2 (`hitcircle`, `approachcircle`) |
| `Skinning/Interface/en.md` | 161 | 20 (4 interface reps + 6 of 7 `hit*` bursts + 10 programmatic `score-0..9`) | 0 |
| `Skinning/osu!taiko/en.md` | 32 | 6 name-matching (+3 `pippidon-*` entries with non-matching names) | 0 |
| `Skinning/osu!catch/en.md` | 18 | 2 name-matching (+3 `catcher-*` name mismatches, +2 `hyperdash*` with no documented counterpart) | 0 |
| `Skinning/osu!mania/en.md` | 33 | 9 name-matching | 0 |

Representation ≠ support: only the two rendered elements are **Supported**; all other
represented elements are **Partial** (resolution + default fallback + conformance
fixtures, no render path). Registry name mismatches (pippidon, catcher, hyperdash) are
mapping defects that must be fixed before those families can even reach Partial.

## 4. Verification roadmap (macOS stable lab)

Ordered procedures to promote rows from NOT TESTED. Every run records client version,
server commit SHA, procedure steps, expected result, observed result per
`docs/manual-verification.md`, classifies PASS/FAIL/BLOCKED/NOT TESTED, and writes results
to `docs/verification/actual-client-report.md`; only then may a claim be promoted to
OBSERVED. Fixture generation: `python3 tools/client-lab/scripts/skin-lab.py generate
<out-dir> <families>`; expected traces via `skin-lab.py manifest <pkg.osk>`. Lab tooling:
`tools/osu-stable-opener-macos/` + `tools/client-lab/macos/lab.py` (see coverage §15.2).
Skin install: client skin folder + Options selection + `Ctrl+Alt+Shift+S` reload
[DOC §9.1].

1. **Lab re-qualification (foundation).** Re-run `qualify --runs 3 --login` to confirm the
   macOS stable lab is still green (baseline: V: v0.4.2). No skin involved; protects all
   later rows from environment rot.
2. **Skin loading & selection (M02, M47).** Generate `f00`/`f01`/`f02-*`/`f10`/`f11`
   packages; install via skin folder and via `.osk` import; verify folder-name listing
   [DOC §2.2], reload shortcut, fallback to defaults, and the root-folder import behavior
   of stable (currently UNKNOWN — resolves the nagoya/lazer profile difference).
   Proposed new family: `f12-startup` for M01.
3. **Gameplay osu! core (M14–M16, M18, M21, M22).** Generate `gameplay-full`, `f03-*`,
   `f04-*`, `f06-colours`, `f08-*`; extend the lab `gameplay-suite` (synthetic map 9101)
   with a skin parameter; probe marker pixels in `gameplay-*` screenshots; hitsounds via
   FFT of a captured recording plus a manual listening pass (audio currently NOT TESTED,
   V r18).
4. **HUD, countdown, pause, fail (M19, M20, M35–M37).** Proposed families `f18-pause`,
   `f19-fail` plus HUD markers; drive Esc-pause, deliberate fail, and break sections on
   map 9101 (or a new synthetic map with a break); test the pause no-stretch vs fail
   stretch contrast with two marker sizes.
5. **Spinner families & version gates (M17, M20 arrows, M08/M38–M40 version splits).**
   Generate `f02-v1.0` vs `f02-v2.0` vs `f02-v2.7` skins differing only in version;
   observe old/new spinner style selection, `sliderpoint*` presence, countdown style,
   selection-button anchors, and ranking coordinates. This run converts the
   version-gate absence in nagoya into concrete stable evidence.
6. **Rulesets taiko/catch/mania (M24–M34).** Prerequisite: synthetic `.osu` beatmaps per
   ruleset (lab has only osu! map 9101). Proposed families `f15-taiko`, `f16-catch`,
   `f17-mania-stage` (extend `f07-mania`); enable "Use Taiko skin for Taiko mode"
   [DOC §4]; probe markers per ruleset; verify v2.1/v2.3/v2.5/v2.7 gates with paired
   version skins.
7. **Cursor & input overlay globals (M49, M50).** Existing `cursor` family + input-overlay
   markers; enable the input overlay in Options; probe cursor/trail/ripple markers during
   menu and gameplay; resolves the `cursor-ripple` scale/alpha CONFLICTING item
   (REF L§10.2) against stable.
8. **Menu & song select chrome (M03–M13).** Proposed families `f13-menu`,
   `f14-songselect`; cold launch, mode dropdown, mod screen (F1), panel/star/grade
   probes; establishes whether the user panel/chat overlay (M12) is skinnable at all.
9. **Ranking, results & replay (M38–M43).** Proposed families `f20-ranking`,
   `f21-replay`; complete map 9101, probe panel/grade/button markers at v1.0 and v2.0+,
   scroll to extended results (M42), save and reload a replay (ADR-0011 endpoint) and
   record which elements render during playback (M43).
10. **Multiplayer (M44, M45) — blocked upstream.** Requires server-side multiplayer
    support verified with an actual client first (lazer spectator/multiplayer hubs
    currently 404 per known gaps; stable multiplayer untested). Then proposed family
    `f22-multi` with two lab accounts.
11. **Notifications & removed elements (M51, M48, M52).** Trigger a notification with a
    marker skin installed and record whether any skin element affects it (M51 — no
    contract exists yet); confirm the removed volume/fps elements have no effect
    [DOC §10.1–10.2] (M48, M52 — expected no-ops, recorded as evidence).

**Standing blockers:** Linux dev host stable observation BLOCKED (ADR-0012); audio capture
NOT TESTED (V r18 — manual listening required for all sound rows); stable score submission
BLOCKED (ADR-0005, V r23 — does not block skin rows but limits ranked-play flows);
multiplayer rows blocked on server support (step 10).

## 5. Phase II evidence reconciliation (2026-12-21)

The Phase II macOS/Wine probes (see
`docs/verification/client-skin-conformance.md` §7) add host-specific
RUNTIME-OBSERVED evidence for isolated format contracts only: duplicate
combo ordering (F10), inline colour comment (F11), integer animation rate
(F12), palette transparency suppression (F13), and an inconclusive reload
attempt (F14). They do not promote any screen row to Stable-verified:
audio/mania/multiplayer/ranking/menu screens remain NOT TESTED or BLOCKED,
and macOS/Wine behavior is not generalized to the Windows target. Binary
metadata evidence is indexed in `binary-evidence-index.md`; the normative
decision tables are in `skinning.md` §16. Element counts now use the
pinned-wiki values (Interface 161 / 32 mod icons; Sounds 107 concrete + 3
templates).
