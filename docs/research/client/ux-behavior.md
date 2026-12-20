# Observable UX behavior of the legacy client — interaction characteristics and usability principles

Extended-scope research on the **observable interaction characteristics and
usability principles of the osu!stable legacy client**, conducted within the
research scope defined by AGENTS.md section 3 ("Permitted reverse engineering
and client research"). This document **extends** — and deliberately does not
repeat — two existing research documents:

- [stable-behavioral-study.md](stable-behavioral-study.md) ("SBS") — measured
  and documented stable behavior with OBSERVED-LAB/OBSERVED-PUB/OBSERVED-REF/
  DERIVED/HYPOTHESIS/NOT MEASURED labels, benchmark tables, requirements
  REQ-IN/TI/AU/UX/ST/INT, and measurement procedures M1–M6. Cited here as
  `SBS §n`.
- [ux-principles.md](ux-principles.md) ("UXP") — original nagoya! UX
  proposals. Cited here as `UXP §n`.

Where this document needs a fact already established in SBS (frame limiter
modes, judgement windows, hotkey lists), it **cites the SBS section** instead
of restating the table. New material here: screen lifecycle detail, transition
interruption, animation responsiveness vs frame rate, scrolling, hover/
selection feedback, per-screen keyboard coverage, loading/error states, audio
feedback, replay controls, skin switching/reloading, new measurement
procedures **M7–M14**, and a usability-principles summary.

No proprietary binaries were decompiled, no assets extracted, no integrity
checks bypassed. Nothing here reproduces proprietary screen designs or
artwork; only functional interaction contracts (public documentation, lab
observations, open-source reference behavior) are recorded.

## 0. Evidence labels used in this document

| Label | Meaning |
|---|---|
| **[DOCUMENTED]** | Stated in the pinned public osu! wiki clone (`tools/client-lab/work/wiki/`, commit `f7a76278`); cited by page path relative to that clone, e.g. `wiki/Client/Options/en.md`. Community-edited documentation is not primary evidence about the closed stable binary. |
| **[REFERENCE]** | Behavior of the pinned open-source reference ppy/osu @ `88a1332` (MIT), cited `file:symbol` inline (curated in `skinning.md` §15 and the `skin-resource-catalog.md` §2.2 section map). Lazer behavior is not automatically stable behavior. |
| **[OBSERVED]** | Actual-client laboratory evidence that **already exists** in `docs/verification/actual-client-report.md` (macOS Stable lab, build `b20261118.1`); cited by report version and row/finding, cross-cited via SBS. **No new stable observations were made on the Linux dev host while writing this document** — stable actual-client observation is BLOCKED there (ADR-0012: Wine `AccessViolation` crashes; the working stable lab is a separate macOS host). |
| **[INSPECTED]** | Authorized inspection of the nagoya! implementation (`crates/nagoya-client-*/src/*.rs`); audited state in `skin-implementation-gap-analysis.md`. |
| **[DERIVED]** | Arithmetic derived from cited values. |
| **[INFERRED]** | Plausible conclusion from cited evidence; not verified. |
| **[UNKNOWN]** | Not documented, not measured, no existing lab evidence. Every UNKNOWN has a concrete reproducible procedure in section 12 (M7–M14). |
| **[CONFLICTING]** | Sources disagree; both described. |
| **[PROPOSED]** | Original nagoya! design implication. Not yet implemented or measured. |

---

## 1. Screen lifecycle and state transitions

### 1.1 Documented screen flow

**[DOCUMENTED]** `wiki/Client/Interface/en.md` (Main menu, Song select,
Results screen, Extended results screen) and
`wiki/Client/Keyboard_shortcuts/en.md` (Main menu, Song select, Play mode):

```text
startup loading
  │  [OBSERVED] may block on a modal (report v0.4.2 row 3) — §1.3
  │  [DOCUMENTED] sign-in gate may auto-open options (Options/en.md) — §8
  ▼
main menu (cookie pulses to music BPM; 60 BPM when idle)
  │  P / E / O open play menu; P×3 = Solo; P×2,M = Multi; E×2 = Edit
  │  Q or Esc (menus closed) = exit prompt; Alt+Enter = fullscreen toggle
  ▼
song select (type-to-search; carousel; rankings panel; gameplay toolbox)
  │  Enter = play difficulty; Ctrl+Enter = Auto; Ctrl+Shift+Enter = Cinema
  │  Esc / Back button = return to main menu
  ▼
gameplay (Space = skip intro; Esc = pause)
  │  Ctrl+R / backtick (held briefly) = quick retry, skips intro on retry
  ▼
pause overlay ──Continue──▶ gameplay ──Retry──▶ gameplay (intro skipped)
  │
  ▼
results (passed) — distinct from the failed-play screen [OBSERVED]
  │  scroll down / button = extended (online) results
  ▼
extended results (user panel, save replay, local + online leaderboards)
  │  return to song select
```

**[DOCUMENTED]** Back-navigation semantics: `Esc` goes back or cancels
(Keyboard_shortcuts, Main menu); in song select `Esc` or the Back button
returns to the main menu (Interface/en.md, Song select); `Alt+F4` during
gameplay or the editor returns to song selection / main menu **instead of
closing the client** (Keyboard_shortcuts, Game-wide).

**[DOCUMENTED]** Sign-in gate: if not signed in, the options menu opens
automatically on startup prompting sign-in; continuing as **Guest** disables
online score fetch/submission and multiplayer (`wiki/Client/Options/en.md`,
Sign-in).

### 1.2 Retry loops

**[DOCUMENTED]** `Ctrl+R` or backtick — *"Must be held briefly. Quick retry
the current map (skips the intro upon retry)"*
(`wiki/Client/Keyboard_shortcuts/en.md`, Play mode). The hold requirement is
consistent with per-frame key-state sampling (SBS §3.1, which records the
corroborating lab observation and the DERIVED frame-time analysis; see §2.1
below).

**[UNKNOWN]** Whether repeated retry inputs during the retry transition
queue, coalesce, or are dropped; whether retry during the pause overlay's
own open animation behaves identically to retry from steady-state gameplay.
→ procedure **M7**.

### 1.3 The modal-blocked startup state pattern

**[OBSERVED]** `docs/verification/actual-client-report.md` v0.4.2 row 3
(cross-cited in SBS §3.4 and §5.5): the startup *"Unsupported operating
system"* modal **blocked launch readiness until acknowledged through a normal
GUI click** on the OCR-located OK button; `modals.jsonl` + `modals/*.png`
record warning/OCR/coordinates/readiness re-evaluation; readiness stayed
blocked until dismissal; the restriction was recorded and **never bypassed**.
SBS §5.5 records the same pattern as an observable **blocking state** worth
mirroring honestly (REQ-ST-04).

**[DOCUMENTED]** A second blocking-style gate exists by design: the sign-in
prompt auto-opens on startup when signed out (`wiki/Client/Options/en.md`),
but unlike the modal it can be dismissed with `Esc`/back and play continues
as Guest.

**[INFERRED]** Stable therefore has (at least) two distinct blocking-state
classes: hard modals (readiness blocked until explicit acknowledgement) and
soft gates (dismissible, degraded mode continues). The exact enumeration of
hard modals (updater, repair, connection failure) is **[UNKNOWN]** →
procedure **M14**.

### 1.4 State preservation across navigation

**[UNKNOWN]** No public documentation states what song-select state (search
query, sort/group mode, scroll position, selected beatmap/difficulty) is
preserved when navigating main menu → song select → gameplay → back.
→ procedure **M13**.

---

## 2. Input responsiveness

### 2.1 Gameplay input is frame-polled; UI input appears event-driven

**[OBSERVED]** Report v0.4.2, "Verified flow and fixes" finding 7 (cited in
SBS §3.1): *"Stable gameplay polls key state per frame (UI buttons saw
discrete key events, but 15 ms taps were missed)."* The same run's keyboard
protocol uses 75 ms Z holds / 90 ms taps for reliable gameplay input.

**[INFERRED]** From the same finding: menu/UI button input is
edge/event-driven (discrete events registered) while gameplay judgement input
is frame-state-polled. This split is an inference from one lab run, not a
documented architecture fact.

**[DERIVED]** (SBS §3.1) Minimum reliably detectable tap scales with frame
time: at 60 FPS (16.7 ms/frame) a 15 ms tap can fall between samples; at
`Optimal` on a 60 Hz display (480 FPS, 2.08 ms/frame) it spans ~7 frames. See
§4 for the full frame-time table.

**[DOCUMENTED]** Corroboration: the "Must be held briefly" note on quick
retry (`wiki/Client/Keyboard_shortcuts/en.md`, Play mode) — a hold
requirement is consistent with per-frame sampling (SBS §3.1).

### 2.2 Raw input and pointer processing

**[DOCUMENTED]** `wiki/Client/Options/en.md`, Input → Mouse:

- `Raw input` (default **Disabled**): reads mouse/tablet positional values
  directly from hardware, ignoring OS post-processing (acceleration).
- `Sensitivity` (default 1×): changing it *"may automatically enable Raw
  Input"*.
- When Raw input is enabled the client **displays reports received per second
  and latency in milliseconds** — built-in input telemetry.
- `Map absolute raw input to the osu! window` (default: same as Raw input)
  confines absolute-positioning devices (pen tablets) to the game window.
- `Confine mouse cursor` dropdown: `Never` / `Only when fullscreen`
  (default) / `Always`.
- `Disable mouse wheel in play mode` / `Disable mouse buttons in play mode`
  (both default Disabled); the wiki notes the mouse wheel *"can change the
  master volume value"* during play.
- `Cursor ripples` (default Disabled), triggerable with M1+M2 during gameplay.

**[DOCUMENTED]** `F10` toggles all mouse buttons (wheel excepted) game-wide
(`wiki/Client/Keyboard_shortcuts/en.md`, Game-wide).

### 2.3 Hover/selection feedback in song select

See §6. Keyboard navigation coverage per screen: see §7.

---

## 3. Transition interruption and cancellation

What happens when input arrives **mid-transition** is largely undocumented.
The evidence that exists:

- **[DOCUMENTED]** One documented **deferral** pattern: `Ctrl+Alt+Shift+S`
  (reload skin) — *"If pressed during gameplay or at the results screen, this
  will be executed after returning to the song selection screen"*
  (`wiki/Client/Keyboard_shortcuts/en.md`, Game-wide). Input arriving in a
  non-interruptible context is **deferred, not dropped** — at least for this
  one shortcut.
- **[DOCUMENTED]** `Esc` during a replay or under Auto/Cinema returns to song
  selection instead of pausing (Keyboard_shortcuts, Play mode) — a
  context-dependent reinterpretation of the same key.
- **[UNKNOWN]** Whether navigation input (`Enter`, `Esc`, clicks) arriving
  during a screen transition (e.g. main menu → song select) is ignored,
  queued, cancels the transition, or reverses it. No public documentation
  was found. → procedure **M7**.
- **[UNKNOWN]** Whether rapid repeated inputs (e.g. double `Enter`, retry
  spam) queue, coalesce, or drop. → procedure **M7**.
- **[UNKNOWN]** Whether transitions block input processing entirely (modal
  transition) or run concurrently with input handling. → procedure **M7**.

---

## 4. Animation responsiveness under different frame rates

### 4.1 Frame limiter modes

**[DOCUMENTED]** The frame limiter modes (`VSync`, `Power Saving` 2× refresh,
`Optimal` 8× refresh capped 960 FPS — default, `Unlimited (gameplay)` with
menu cap max(2× refresh, 240 FPS), `Custom` via config only) are specified in
`wiki/Client/Options/en.md` (Graphics → Renderer) and analyzed in **SBS §4.2**,
which is the authoritative table for this project; it is not restated here.
`F7` cycles limiters in-game; `Ctrl+F11` toggles the frame-times graph
(holding `Ctrl` pauses it) [DOCUMENTED] `wiki/Client/Keyboard_shortcuts/en.md`.

### 4.2 Derived frame-time numbers

**[DERIVED]** From the documented limiter definitions (SBS §4.2):

| Effective FPS | Frame time | Context |
|---|---|---|
| 30 | 33.3 ms | Inactive-window automatic cap [DOCUMENTED] `wiki/Client/Options/en.md` note |
| 60 | 16.7 ms | `VSync` on a 60 Hz display |
| 120 | 8.3 ms | `Power Saving` on a 60 Hz display |
| 240 | 4.2 ms | `Unlimited` menu cap floor (max(2× refresh, 240)) |
| 480 | 2.08 ms | `Optimal` on a 60 Hz display (8× refresh) |
| 960 | 1.04 ms | `Optimal` cap (≥120 Hz displays) |

These frame times bound the frame-polled gameplay input sampling interval
(§2.1) and any frame-count-based animation evaluation (§4.3).

**[DOCUMENTED]** Inactive-window policy: *"When the game client is not the
active window, the fps limit is dropped to 30fps automatically"*
(`wiki/Client/Options/en.md`, Graphics note). `Minimise on alt-tab during
fullscreen` defaults to Enabled (same page, Layout).

### 4.3 Are stable's UI animations time-based or frame-count-based?

**[UNKNOWN]** No public documentation states whether stable's interface
animations are evaluated against wall-clock time or advanced per rendered
frame. If frame-count-based, a fixed "300 ms" animation would take 300 ms at
960 FPS but 5 s at 30 FPS (or vice versa); if time-based, duration is
invariant. This directly determines animation responsiveness at the 30 FPS
inactive cap and on low-end machines. → procedure **M8**.

### 4.4 Skin element animation frame rates (cross-reference to skin research)

For gameplay-element animation timing (a skin-format contract, not chrome
motion), the evidence base is:

- **[DOCUMENTED]** wiki `Skinning/skin.ini/en.md` `[General]`:
  `AnimationFramerate` — positive
  integer or `-1`; default `-1` *"plays all frames of the animation in one
  second"*; exceptions listed (circle overlays, slider ball, pippidon,
  osu!mania notes and lighting). Judgement animations (`hit0`–`hit300k`)
  share *"animation rate fixed at 60 FPS"* (wiki-catalog §3, osu! judgement
  notes).
- **[REFERENCE]** lazer `osu.Game/Skinning/LegacySkinExtensions.cs`,
  `LegacySkinExtensions.getFrameLength` (ppy/osu @ `88a1332`): default frame length
  `1000/60` ms; with config `AnimationFramerate > 0` → `1000/rate`;
  missing/zero/negative → `1000/frameCount` (whole animation = 1 s). Mania
  judgements use an explicit `frameLength: 1000/20` (20 fps)
  (`ManiaLegacySkinTransformer.cs`, `getResult`).
- **[INSPECTED]** Profile difference: nagoya!'s resolver defaults to 60 fps
  for non-positive `AnimationFramerate`
  (`crates/nagoya-client-skin/src/resolver.rs`) — this differs from **both**
  the wiki `-1` semantics and the lazer `1000/frameCount` fallback (which
  agree with each other: whole animation in one second). Stated explicitly
  as a profile difference per the audit context honesty rules; resolution
  tracked in [skin-compatibility.md](skin-compatibility.md).

---

## 5. Scrolling behavior

- **[DOCUMENTED]** Song select carousel/list navigation:
  `wiki/Client/Interface/en.md` (Beatmap carousel) — mouse wheel, up/down
  arrow keys, **dragging while holding the left mouse button**, and
  **right-click absolute scrolling** (moves the scroll bar to the mouse's Y
  position). `Page Up/Down` scroll the page
  (`wiki/Client/Keyboard_shortcuts/en.md`, Song select). `F2` random
  *"randomly scrolls through all of your beatmaps and picks one"*
  (Interface/en.md, Gameplay toolbox).
- **[DOCUMENTED]** Results → extended results: *"scroll down or pressing the
  obvious button"* (`wiki/Client/Interface/en.md`, Results screen).
- **[DOCUMENTED]** Options sidebar: type-to-search filters settings; the
  search bar's text **shakes** if the query has no results
  (`wiki/Client/Options/en.md`, preamble).
- **[UNKNOWN]** Scroll kinematics: wheel step size, drag sensitivity,
  acceleration, kinetic/inertial easing after input stops, animated (smooth)
  vs instant scroll positioning, and scroll behavior in chat/leaderboard
  panels. None of this is publicly documented. → procedure **M9**.

---

## 6. Hover and selection feedback

### 6.1 Visual selection state (song select)

**[DOCUMENTED]** `wiki/Client/Interface/en.md` (Beatmap carousel) — beatmap
box colours encode state: **pink** = unplayed, **orange** = at least one
difficulty completed, **light blue** = other difficulties of the same set
(shown when expanded), **white** = currently selected difficulty.

**[DOCUMENTED]** Beatmap information panel hover shows **hit windows**
(SBS §5.2, citing wiki `Beatmap/Overall_difficulty`).

**[DOCUMENTED]** Mod icons: hovering shows a short description of the mod's
effect; clicking toggles; multi-variation mods (e.g. Double Time) **cycle on
re-click**; the combined score multiplier is displayed
(`wiki/Client/Interface/en.md`, Gameplay toolbox).

### 6.2 Audio feedback for hover/selection

**[DOCUMENTED]** `wiki/Skinning/Sounds/en.md` (pinned wiki clone
§8.1) defines a large hover/selection sound contract, including:
`menuclick.wav` (hovering difficulties), `click-short.wav` (hovering
selectable boxes except beatmaps/main-screen buttons), `heartbeat.wav`
(hovering the main-menu cookie), per-button hover sounds
(`menu-play-hover.wav`, `menu-options-hover.wav`, `pause-retry-hover.wav`,
…), `select-expand.wav` (entering song selection, selecting a beatmap,
opening dropdowns), `select-difficulty.wav`, `menuhit.wav` (confirming a
selection that switches screens), `menuback.wav` (returning to the previous
screen), `check-on.wav`/`check-off.wav` (checkbox/mod toggle).

### 6.3 Visual (non-audio) hover feedback

**[UNKNOWN]** Beyond the selection-state colours above, no public
documentation describes visual hover feedback (glow, scale, highlight) on
stable's menus, buttons, or mod icons, nor its latency. → procedure **M10**
(which also measures audio onset latency for the documented hover sounds).

---

## 7. Keyboard navigation

Summarized per screen from `wiki/Client/Keyboard_shortcuts/en.md`
**[DOCUMENTED]**; the wiki page is the authoritative list and is not
reproduced in full here. The wiki notes these are *default* bindings,
some rebinding via Options, and that *"Not all of these work in the Multi
mode's song select screen."*

| Screen | Coverage highlights | Notable gaps / notes |
|---|---|---|
| Game-wide | `Alt+F4` (context-sensitive: closes, or back from gameplay/editor), `Alt+Up/Down` master volume, `Alt+Left/Right` effect/music, `Ctrl+Alt+Shift+S` skin reload (deferred in gameplay/results), `Ctrl+F11` frame-times graph, `F7` limiter cycle, `F8`/`F9` chat toggles, `F10` mouse-button toggle, `F12`/`Shift+F12` screenshots, `Insert` boss key (minimise + mute), `Ctrl+O` options sidebar | `Shift+F1` (osu!status) only when a connection error appears |
| Main menu | `P`/`E`/`O`, `P×3` Solo, `P×2,M` Multi, `E×2` Edit, `Q`/`Esc` exit prompt, `F` FPS counter, `Alt+Enter` fullscreen; full jukebox key set (`Z X C V R J` + `F1–F6`) | — |
| Song select | `F1` mods, `F2`/`Shift+F2` random/back, `F3` beatmap options, `F5` reprocess, `Shift+Delete` delete dialog, `Ctrl+1..4` mode, `Ctrl+Enter` Auto, `Ctrl+Shift+Enter` Cinema, `Ctrl+A` Auto toggle, `Ctrl+F3`/`Ctrl+F4` mania scroll speed, `Ctrl+Backspace`, arrows, `PageUp/Down`, `Enter`, `Shift+Left/Right` groups, `Shift+Enter` expand/collapse | Multi-mode song select has reduced coverage (wiki notice) |
| Mod menu | `Q W E A S D F G Z X C V B`, `3–9` (mania xK), `1` reset, `2`/`Esc` close; double-tap variants (`S×2` Perfect, `D×2` Nightcore, `F×2` mania Hidden, `V×2` Cinema) | Target practice, 1K/2K, Co-op, Mirror have **no** shortcuts (wiki notice) |
| Play mode | `Esc` pause (or back to song select in replay/Auto/Cinema), `Space` skip intro, `Tab` scoreboard, `Shift+Tab` hide interface, `H` hide scoreboard/replay UI, `F3`/`F4` mania speed near start, `+`/`-` local offset (`Alt` = precision), `Ctrl+R`/backtick **held briefly** quick retry | Retry requires a hold — consistent with frame-polled sampling (§2.1) |
| Replay mode | `5` pause, `6`/`0` resume/1×, `7` 2×, `8` 3×, `9` 4× | **Cuttingedge release stream only** (wiki notice) — see §10 |
| Beatmap editor | Extensive (compose/design/timing/hitsounding/timeline) | Out of scope here; see the wiki page |

**[INFERRED]** Skin *switching* (as opposed to reloading) has no documented
game-wide hotkey; the documented path is the mouse-oriented `Current skin`
dropdown in Options (§11). Keyboard-first coverage therefore has a gap at
skin selection in stable.

---

## 8. Loading and error states

| State | Evidence | Behavior |
|---|---|---|
| Startup loading → main menu | [OBSERVED] report v0.4.2 (cited in SBS §5.5): cold-launch qualification 3/3 PASS with bounded retries; phases `loading → main_menu` | Typed phase progression observable from outside |
| Modal-blocked startup | [OBSERVED] report v0.4.2 row 3 | Readiness blocked until normal-GUI acknowledgement; never bypassed (§1.3) |
| Sign-in gate | [DOCUMENTED] `wiki/Client/Options/en.md` | Auto-opens options on startup when signed out; Guest mode degrades online features explicitly |
| Beatmap import | [OBSERVED] report v0.4.2 rows 20–21 | Command-line `.osz` import; imported map metadata rendered in song select (title/mapper/length/BPM/objects/CS AR OD HP/star rating); seeded leaderboard rows rendered |
| Score submission failure | [OBSERVED] report v0.4.2 row 23 | `POST /web/osu-submit-modular-selector.php` → 404 produced the explicit client message **"Score submission is disabled"** — an honest failure surface, not a silent failure (pattern adopted by REQ-ST-03, SBS §8) |
| Updater states | [OBSERVED] SBS §5.5: stale `.require_update` marker forces repair/updater mode; truncated configs cause re-update loops (≥3 update threads within 600 s). [DOCUMENTED] `wiki/Client/Options/en.md`: "Your osu! is up-to-date!" button forces a re-check; opening the options sidebar triggers an update check (Options trivia); `Release stream` dropdown (Stable / Cutting Edge) | Updater mode is a first-class blocking state; config corruption has visible (harmful) consequences — the anti-example for REQ-ST-01 |
| Connection error indicator | [DOCUMENTED] `wiki/Client/Interface/en.md` main menu item [8]: broken chain link shown on Bancho connection issues; [DOCUMENTED] Keyboard_shortcuts: `Shift+F1` opens osu!status *only when a connection error appears* | Connection failure has a persistent visible indicator |
| Search with no results | [DOCUMENTED] `wiki/Client/Options/en.md` | Search bar text shakes — explicit negative feedback |
| Skin import failure (corrupt/invalid `.osk`) | **[UNKNOWN]** — no public documentation and no existing lab evidence found | → procedure **M12**. For contrast, nagoya!'s importer rejects traversal/absolute/symlink/duplicate/case-collision/compression-bomb/oversize entries with explicit errors [INSPECTED] `crates/nagoya-client-skin/src/package.rs` |
| Beatmap import failure (corrupt `.osz`) | **[UNKNOWN]** | → procedure **M14** |
| Hard-modal enumeration (updater/repair/connection modals) | **[UNKNOWN]** | → procedure **M14** |

---

## 9. Audio feedback

The full skin sound contract is specified in
[skinning.md](skinning.md) and wiki `Skinning/Sounds/en.md`
(`wiki/Skinning/Sounds/en.md`); this section covers only the **UX behavior**
of audio feedback.

- **[DOCUMENTED]** Interface voices: `wiki/Client/Options/en.md` (Main Menu) —
  `Interface voices` (default Enabled) plays the "welcome"/"see ya" sounds on
  client open/close; per wiki-catalog §8.1, `welcome.wav`/`seeya.wav`
  modification requires osu!supporter and they can be disabled via the
  music-theme option.
- **[DOCUMENTED]** Menu sound categories (wiki-catalog §8.1): main menu,
  keys (`key-press-{n}.wav`, `key-confirm.wav`, `key-delete.wav`), clicks
  (`menuhit.wav` on screen-switching confirm, `menuback.wav` on back,
  `select-expand.wav` entering song select, `pause-continue-click.wav` /
  `pause-retry-click.wav` / `pause-back-click.wav` in the pause menu,
  `sliderbar.wav` on slider drag, `shutter.wav` on screenshot), hover
  (§6.2), drag (`whoosh.wav` — *disabled as of now* per wiki), multi
  (`match-ready.wav` etc.).
- **[DOCUMENTED]** Gameplay feedback sounds (wiki-catalog §8.2/§8.4):
  `comboburst.wav` / `comboburst-{n}.wav` (milestone; `{n}` variants required
  when `CustomComboBurstSounds` is set), `combobreak.wav` (combo ≥ 20
  broken), `failsound.wav`, `sectionpass.wav` / `sectionfail.wav` (break
  midpoint, HP-dependent), `applause.wav` on the ranking screen — **stable
  always plays `applause.wav` regardless of grade**; per-grade
  `applause-{g}.wav` is lazer-only. `pause-loop.wav` is **looped** and
  *"fades out when the client loses focus"*.
- **[DOCUMENTED]** Hitsounds (wiki-catalog §8.5): normal/soft/drum sample
  sets, all gameplay sounds beatmap-skinnable (§8.2); guidance that
  hitsounds should not have more than a **5 ms** delay; looped samples
  (`*-sliderslide.wav`, `*-sliderwhistle.wav`, `spinnerspin.wav`); nightcore
  sounds come from the player skin only; format preference hierarchy
  `.wav` > `.mp3` > `.ogg` (FAQ §9.4). **[REFERENCE]** lazer probes samples
  in the order wav → mp3 → ogg (`osu.Game/Skinning/Skin.cs`,
  `RecycleSamples` / `GetSampleFromSkinFiles`, ppy/osu @ `88a1332` `osu.Game/Skinning/Skin.cs`) —
  consistent with the wiki hierarchy.
- **[DOCUMENTED]** Volume control: `Alt+Up/Down` adjusts master volume,
  `Alt+Left/Right` effect and music volumes, game-wide
  (`wiki/Client/Keyboard_shortcuts/en.md`); in the main menu the same arrow
  keys work **without** `Alt`. Defaults: master 100%, music 80%, effect 80%
  (`wiki/Client/Options/en.md`, Audio → Volume). The mouse wheel changes
  master volume during play mode unless disabled (Options, Input → Mouse).
- **[UNKNOWN]** Whether a **visual volume overlay** is displayed when volume
  is changed via `Alt+arrows` or the wheel, and its dismissal behavior.
  → procedure **M10**.
- **[INSPECTED]** nagoya! state (audit context): hitsound scheduling exists
  in `nagoya-client-audio`, but no skin-sample volume config, no
  layered-hitsound gameplay wiring, and no custom sample bank gameplay wiring
  yet — the audio-feedback UX layer is unimplemented.

---

## 10. Replay controls and seeking behavior

- **[DOCUMENTED]** `wiki/Client/Keyboard_shortcuts/en.md`, Replay mode
  (notice: *"You must use the cuttingedge release stream to use these"*):
  `5` pause the replay; `6` or `0` resume or set speed to 1×; `7` 2×;
  `8` 3×; `9` 4×.
- **[DOCUMENTED]** Play mode keys that apply while watching a replay: `Esc`
  returns to song selection (instead of pausing); `Tab` toggles the
  scoreboard; `Shift+Tab` hides the in-game interface; `H` hides the
  scoreboard and replay interface.
- **[DOCUMENTED]** SBS §5.4 records the same cuttingedge-only gate and SBS
  §10 open question 6 asks whether nagoya! should gate equivalent features
  behind a release stream — SBS's recorded proposal is **universally
  available**.
- **[UNKNOWN]** Seeking within a replay: no documented seek keys exist for
  replay mode (the editor's wheel/arrow seeking is editor-specific). Pause
  semantics during replay (does `5` pause audio? is the pause overlay
  shown?), audio pitch behavior at 2–4× speed (pitch-shifted vs preserved),
  behavior on focus loss during replay, and whether speed changes are
  persisted per replay. → procedure **M11** (requires the cuttingedge
  stream, per the documented gate).

---

## 11. Skin switching and resource reloading

- **[DOCUMENTED]** `Ctrl+Alt+Shift+S` reloads the current skin; *"If pressed
  during gameplay or at the results screen, this will be executed after
  returning to the song selection screen"*
  (`wiki/Client/Keyboard_shortcuts/en.md`, Game-wide) — the **deferred-until-
  song-select** behavior.
- **[DOCUMENTED]** Skin selection flow: `wiki/Client/Options/en.md`, Skin
  section — `Current skin` dropdown (items based on the `Skins` folder,
  names from folder names); `Skin sample image` button cycles through
  element sets; `Preview gameplay` plays a random beatmap with Auto;
  `Open current skin folder`; `Export as .osk`; `Ignore all beatmap skins`;
  `Use skin's sound samples` (default Enabled); `Use Taiko skin for Taiko
  mode`; `Always use skin cursor`; `Cursor size` / `Automatic cursor size`;
  `Use combo colour as tint for slider ball`.
- **[DOCUMENTED]** History (Options page): the old options screen had a skin
  selection screen with live play preview; after the move to a sidebar it
  remained accessible by opening a skin file; access was later removed once
  skin previews and live preview functions existed.
- **[UNKNOWN]** Reload **scope**: which resources are re-read on
  `Ctrl+Alt+Shift+S` (textures, samples, `skin.ini` config values), whether
  in-flight animations restart, what happens when the skin folder is
  modified on disk while the client runs, and what happens when the
  reloaded skin contains errors (fallback to default? error message?).
  → procedure **M12**.
- **[INSPECTED]** nagoya! state (audit context): `manager.rs` implements
  generation-based switching with immutable packages (old `Arc` handles stay
  valid) and `resolver.rs` a caller-defined provider chain
  (beatmap → user → default); **no skin selection UI and no reload shortcut
  handling exist yet**.

---

## 12. Reproducible measurement procedures (M7–M14)

These extend the M1–M6 plan in SBS §9 and use the same laboratory tooling
(`tools/client-lab/macos/lab.py`, `gui_probe.swift timeline` with bounded
key-hold milliseconds, `proxy.py` traces) and the same discipline: bounded
retries, one variable at a time, timestamped evidence, PASS/FAIL/BLOCKED/
NOT TESTED classification, and **no bypassing of client restrictions**.
Stable-side procedures run on the **macOS lab host** — stable actual-client
observation is BLOCKED on the Linux dev host (ADR-0012).

| ID | Question (closes which UNKNOWN) | Procedure | Output metric |
|---|---|---|---|
| **M7** | Transition timing; mid-transition input handling; retry-input queueing (§1.2, §3) | `gui_probe timeline` issues navigation keypresses (`Enter`/`Esc`/`P`) at controlled offsets (0/25/50/75/100/150/200 ms) after a transition-triggering input, across the edges main menu→song select, song select→gameplay, gameplay→pause, results→extended results; timestamped screenshot pairs; retry spam runs (2/5/10 rapid `Ctrl+R` holds) | transition duration per edge (ms); interruption classification matrix (ignored / queued / cancels / reverses / crashes); retry queueing behavior |
| **M8** | Time-based vs frame-count-based animation evaluation (§4.3) | Record a fixed visual transition (main menu→song select; options sidebar open) at limiters 60/240/960 FPS (`F7` cycle, limiter confirmed via config log) with a high-speed camera (≥240 FPS); measure wall-clock duration of the same transition at each limiter | duration vs limiter curve; classification: time-based (invariant) or frame-count-based (scales with frame time) |
| **M9** | Scroll kinematics (§5) | Song select: controlled wheel ticks, held left-drag, right-click absolute scroll to known Y positions; results-screen scroll-down; options sidebar scroll; high-speed camera + screenshot pairs | wheel step size, drag sensitivity, acceleration, kinetic easing/settle time, smooth vs instant positioning |
| **M10** | Visual hover feedback presence/latency; volume overlay visibility (§6.3, §9) | High-speed camera (≥240 FPS) + loopback audio capture while hovering difficulties (`menuclick.wav`), buttons, mod icons; `Alt+Up/Down` and wheel volume changes | presence/absence of visual hover feedback; audio onset latency (ms); visual change latency (ms); volume overlay visibility and dismissal behavior |
| **M11** | Replay pause/seek/speed semantics (§10) | On the **cuttingedge** stream (documented gate): watch a saved replay; exercise `5`/`6`/`0`/`7`/`8`/`9`; attempt seeking via wheel, arrows, and clicks on the progress display; focus-loss during replay; note audio pitch at 2–4× | pause/seek/speed semantics matrix; pitch behavior; focus-loss behavior; persistence of speed setting |
| **M12** | Skin reload scope; skin import failure behavior (§8, §11) | At song select: modify the skin folder on disk (replace one texture, one sample, edit one `skin.ini` value), trigger `Ctrl+Alt+Shift+S`, observe which changes appear without restart; repeat the trigger during gameplay to confirm deferral; then attempt import of a deliberately corrupt `.osk` | reload scope matrix (textures/samples/config); deferral confirmation; import failure behavior (message / silent / crash) |
| **M13** | Back-navigation state preservation (§1.4) | In song select set a search query, non-default sort/group, a scrolled position, and a selected difficulty; navigate to main menu and back (`Esc`); to gameplay and back; to options and back; record preserved vs reset state after each edge | preserved-state matrix per navigation edge |
| **M14** | Error-state surfaces; hard-modal enumeration (§1.3, §8) | Corrupt `.osz` import (command-line); offline launch (no server reachable); Guest-mode feature probing; catalog every blocking modal encountered (updater, repair, connection) and its dismissal path | classification of each failure surface (explicit message / silent / crash); modal inventory with dismissal paths |

---

## 13. Usability-principles summary

Each implication is **[PROPOSED]** original nagoya! design; evidence column
cites the sections above (and SBS/UXP where noted).

| # | Principle | Evidence | Implication for nagoya! [PROPOSED] |
|---|---|---|---|
| 1 | Blocking states must be explicit, typed, and acknowledged through normal UI only — never bypassed | §1.3 [OBSERVED] modal-blocked startup | `modal_blocked` as a first-class state in a typed screen state machine (REQ-ST-04, SBS §8) |
| 2 | Failure surfaces are explicit and user-visible, never silent | §8 [OBSERVED] "Score submission is disabled"; [DOCUMENTED] shaking search bar, connection indicator | REQ-ST-03: every blocked/failed operation gets an explicit user-visible state |
| 3 | Retry must be faster than leaving and returning; input must not depend on frame rate | §1.2, §2.1 [DOCUMENTED] held-briefly retry; [OBSERVED] 15 ms taps missed; [DERIVED] frame times | REQ-UX-01 + REQ-IN-01: retry actionable ≤150 ms; event-timestamped judgement independent of frame rate; single-press retry option alongside any hold-to-confirm |
| 4 | Every input is acknowledged within one frame | §4.2 [DERIVED] 1.04–33.3 ms frame-time spread | Press/hover acknowledgement ≤1 frame at any limiter; motion never delays input handling (motion-system.md §5) |
| 5 | Defer, don't drop, input that arrives in a non-interruptible context | §3, §11 [DOCUMENTED] `Ctrl+Alt+Shift+S` deferral | A deferred-action queue with a user-visible pending indicator; defined behavior for mid-transition input (stable behavior UNKNOWN, M7) |
| 6 | 100% of actions keyboard-reachable, with discoverability aids | §7 [DOCUMENTED] hotkey coverage; [INFERRED] skin-switching gap | REQ-UX-05: full keyboard reachability incl. skin switching, rebindable, cheat-sheet overlay (UXP §13) |
| 7 | Feedback is multimodal (visual + optional audio) for hover and selection | §6 [DOCUMENTED] selection colours + hover sound catalog; §6.3 [UNKNOWN] visual hover | Every interactive element has visual feedback plus toggleable audio feedback; latency measured (M10) |
| 8 | Animations must not gate navigation | §3 [UNKNOWN] stable interruption behavior (M7); UXP §1 zero-friction principle | Transitions ≤150 ms, interruptible/reversible, skippable by any navigation input (REQ-UX-07; motion-system.md §4) |
| 9 | Motion is frame-rate independent (time-based, not frame-count-based) | §4.3 [UNKNOWN] stable evaluation model (M8); §4.2 [DERIVED] frame times | Time-based curve evaluation with identical wall-clock durations at 30/60/144/960 FPS (motion-system.md §5) |
| 10 | Focus-loss policy is pause, not slowdown | §4.2 [DOCUMENTED] inactive 30 FPS cap | REQ-IN-05/REQ-TI-03: auto-pause on focus loss during gameplay, key-state reset on regain, motion clock paused (motion-system.md §5) |
| 11 | Back-navigation preserves user context | §1.4 [UNKNOWN] (M13) | Song select preserves query/sort/group/scroll/selection across navigation edges; explicit reset action available |
| 12 | Offline/guest degradation is explicit, not implicit | §1.1, §8 [DOCUMENTED] Guest limitations | REQ-INT-02: full offline play with local scores/replays; online features degrade with visible indicators |
| 13 | Config robustness: atomic writes, integrity detection | §8 [OBSERVED] truncated-config re-update loops (anti-example) | REQ-ST-01: atomic config writes (temp+rename), integrity detection, backup rotation |
| 14 | Audio feedback respects focus and user control | §9 [DOCUMENTED] `pause-loop.wav` fades on focus loss; volume hotkeys; interface-voices toggle | Looping/ambient sounds pause or fade on focus loss; all sound categories individually toggleable; volume overlay visible and dismissible |

---

## 14. Relationship to other documents

- [stable-behavioral-study.md](stable-behavioral-study.md) — authoritative for
  judgement windows, frame limiter modes, offset model, benchmark tables,
  REQ-* requirements, and procedures M1–M6. This document adds M7–M14 and
  the UX-interaction detail; it does not restate SBS tables.
- [ux-principles.md](ux-principles.md) — original nagoya! UX proposals
  (layouts, search language, HUD, accessibility). Section 13 here converts
  *observed legacy behavior* into principles; UXP remains the proposal source
  for screen designs.
- [motion-system.md](motion-system.md) — the original, configurable motion
  system proposal whose design goals are derived from the findings above.
- [skinning.md](skinning.md) / [skin-compatibility.md](skin-compatibility.md)
  — authoritative for the skin package/sound format contracts referenced in
  §4.4, §9, §11.
- `docs/verification/actual-client-report.md` — the existing actual-client
  lab evidence cited by all [OBSERVED] claims here.
