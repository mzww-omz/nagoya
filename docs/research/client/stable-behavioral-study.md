# osu!stable behavioral study and nagoya! engineering requirements

A technical and behavioral study of the **osu!stable** client, conducted
within the research scope defined by AGENTS.md section 3 ("Permitted
reverse engineering and client research"): black-box behavioral
observation, public documentation, performance benchmarking, and
format/protocol investigation. The goal is **measurable benchmarks and
original engineering requirements** so nagoya! can meet or exceed the
usability, precision, and responsiveness of existing clients **without
copying proprietary code, visual design, or assets**.

No proprietary binaries were decompiled for this study, no assets were
extracted, and no integrity checks were bypassed. Input/timing figures
come from (a) public documentation, (b) the pinned open-source lazer
reference, and (c) this project's own actual-client laboratory runs.

## 0. Evidence labels used in this document

| Label | Meaning |
|---|---|
| **[OBSERVED-PUB]** | Stated in public documentation (osu! wiki, community-edited; cited by page URL). Stable is closed-source, so wiki statements about stable are *community-documented*, not primary-source-verified. |
| **[OBSERVED-REF]** | Stated in the pinned open-source reference (ppy/osu @ `88a1332`, MIT; cited file/symbol). Applies to **lazer**, used as a cross-check where lazer mirrors stable behavior. |
| **[OBSERVED-LAB]** | Observed in this project's actual-client laboratory (macOS Stable lab, 2026-12-20, client build `b20261118.1`; cited report section/run id). |
| **[DERIVED]** | Arithmetic derived from the above (formula evaluation, rate computation). |
| **[ESTABLISHED]** | Standard engineering practice. |
| **[PROPOSED]** | Original nagoya! requirement or design. Not yet implemented or measured. |
| **[HYPOTHESIS]** | Plausible explanation not yet verified; has an associated measurement procedure in section 9. |
| **[NOT MEASURED]** | No data available; measurement procedure defined in section 9. |

**Honesty statement:** no new live client measurements were taken while
writing this document. Every number below is either cited or computed
from cited values. Gaps are explicitly marked and have reproducible
measurement procedures rather than invented values.

---

## 1. System under study

| Item | Value | Source |
|---|---|---|
| Client | osu!stable `Stable40`, build `b20261118.1` | [OBSERVED-LAB] actual-client-report v0.4.2 |
| Bancho protocol version reported at login | 19 | [OBSERVED-LAB] report v0.4.2 row 6 |
| Connection mechanism | `osu!.exe -devserver <host>`; Bancho `https://c.<host>/`, web `https://osu.<host>/...` | [OBSERVED-LAB] report v0.3.1; community-verified via osuTitanic/osu-echo docs |
| Transport security | TLS 1.2 observed (lab proxy caps at 1.2 for Wine GnuTLS) | [OBSERVED-LAB] macos-stable-environment.md |
| Configuration | `osu!.cfg` / `osu!.<user>.cfg`; frame limiter via `FrameSync` / `CustomFrameLimit` keys | [OBSERVED-PUB] wiki Performance_troubleshooting; [OBSERVED-LAB] opener README (config backup/integrity) |
| Beatmap import | `osu!.exe <path>.osz` command-line import | [OBSERVED-LAB] report v0.4.2 row 20 |

### 1.1 Default options that shape behavior

From the osu! wiki `Client/Options` [OBSERVED-PUB]:

| Setting | Default | Behavioral significance |
|---|---|---|
| Frame limiter | `Optimal` | 8× monitor refresh, capped 960 FPS (section 4.2) |
| Fullscreen mode | Enabled | Wiki: "usually decreases input latency" |
| Minimise on alt-tab during fullscreen | Enabled | Focus-loss behavior (section 3.4) |
| Raw input | **Disabled** | OS pointer processing applies unless enabled (section 3.2) |
| Sensitivity | 1× | Changing it may auto-enable Raw input |
| Confine mouse cursor | `Only when fullscreen` | Cursor leave behavior |
| Map absolute raw input to the osu! window | same as Raw input | Tablet absolute-position mapping |
| Audio compatibility mode | Disabled | Legacy audio engine = higher latency |
| Universal offset | 0 ms | Global audio offset (section 4.3) |
| Inactive window | FPS limit dropped to 30 automatically | Wiki note in Options |

---

## 2. Method

1. **Public documentation review** — osu! wiki pages fetched as primary
   public text (ppy/osu-wiki markdown): `Beatmap/Overall_difficulty`,
   `Gameplay/Hit_window`, `Client/Options`, `Client/Interface`,
   `Client/Keyboard_shortcuts`, `Client/Options/Offset_Wizard`,
   `Performance_troubleshooting`.
2. **Reference cross-check** — pinned ppy/osu @ `88a1332` sources read
   locally for every lazer-side numeric claim.
3. **Project laboratory evidence** — `docs/verification/actual-client-report.md`
   (v0.3.1–v0.4.2), `docs/verification/macos-stable-environment.md`,
   `tools/osu-stable-opener/README.md`, `tools/client-lab/macos/README.md`.
4. **Derivation** — formula evaluation and rate computations, labeled
   [DERIVED].
5. **Gap handling** — anything not measurable from the above is marked
   [NOT MEASURED] or [HYPOTHESIS] with a procedure in section 9.

---

## 3. Input handling

### 3.1 Gameplay input is frame-polled

**[OBSERVED-LAB]** Actual-client report v0.4.2, "Verified flow and fixes"
finding 7: *"Stable gameplay polls key state per frame (UI buttons saw
discrete key events, but 15 ms taps were missed); the GUI probe timeline
now supports bounded key hold durations and keyboard runs use 75 ms Z
holds/90 ms taps."* The macOS lab README likewise describes
`gui_probe.swift timeline` key-hold milliseconds as needed *"for
frame-polled gameplay input"*.

**[OBSERVED-PUB]** Corroboration from public docs: the wiki
`Client/Keyboard_shortcuts` "Play mode" table lists `Ctrl+R` / backtick
quick retry with the note **"Must be held briefly"** — a hold
requirement is consistent with per-frame key-state sampling rather than
event-edge detection.

**[DERIVED]** Consequence: the minimum reliably detectable tap duration
scales with frame time. At 60 FPS (16.7 ms/frame) a 15 ms tap can fall
between two samples and be missed — exactly what the lab observed. At
the default `Optimal` limiter on a 60 Hz display (8×60 = 480 FPS,
2.08 ms/frame) the same 15 ms tap spans ~7 frames.

**[HYPOTHESIS]** The lab's 15 ms misses occurred at a low frame rate;
the lab run did not record the active limiter setting. Procedure M2
(section 9) measures the tap-detection threshold as a function of
limiter setting.

**Engineering significance:** frame-polled input couples judgement
accuracy to render rate. nagoya! should decouple them (REQ-IN-01).

### 3.2 Raw input and pointer processing

**[OBSERVED-PUB]** wiki `Client/Options`, Mouse section:

- `Raw input` (default **Disabled**): *"Read mouse/tablet positional
  values directly from the hardware, without any post-processing (this
  is to ignore mouse acceleration)."*
- `Sensitivity` (default 1×): changing it *"may automatically enable
  Raw Input"*.
- When Raw input is enabled, the client **displays the number of
  reports received per second and the latency in milliseconds** —
  built-in input telemetry.
- `Map absolute raw input to the osu! window` (default: same as Raw
  input): confines absolute-positioning devices (pen tablets) to the
  game window.
- `Confine mouse cursor` (default `Only when fullscreen`).
- `Disable mouse wheel in play mode` / `Disable mouse buttons in play
  mode` (both default Disabled); `F10` toggles all mouse buttons
  (wheel excepted) game-wide.
- `Cursor ripples` (default Disabled), triggerable with M1+M2 during
  gameplay.

### 3.3 Observed gameplay input runs

**[OBSERVED-LAB]** Report v0.4.2 row 22, synthetic map 9101 (8 center
circles, `start_ms=8000`, `interval=2000`, `countdown=0`, OD6):

- Mouse run (real CGEvent clicks): reached results, score 2440,
  `100 1x`.
- Keyboard run (held-Z taps, 75 ms hold, 8 objects): reached results,
  score 3851, `300 8x 100 0x 50 0x`, 8 combo, 100.00%.

These are single lab runs with OCR-based results parsing (the report
notes stylized digits can be misread); they demonstrate that both input
paths drive gameplay to completion, not a controlled comparison.
**[NOT MEASURED]** controlled mouse-vs-keyboard judgement-latency
comparison (procedure M1/M2).

### 3.4 Focus and inactive-window behavior

**[OBSERVED-PUB]** wiki `Client/Options`: when the client is not the
active window, the FPS limit is **dropped to 30 automatically**;
`Minimise on alt-tab during fullscreen` defaults to Enabled.
**[OBSERVED-PUB]** `Alt+F4` in gameplay/editor returns to song
selection/main menu instead of closing (wiki Keyboard_shortcuts,
Game-wide).

**[OBSERVED-LAB]** The startup `Unsupported operating system` modal
blocked launch readiness until acknowledged through a normal GUI click;
the restriction was recorded and never bypassed (report v0.4.2 row 3).
This is an observable **blocking state** pattern worth mirroring
honestly in nagoya! (section 5.5, REQ-ST-04).

### 3.5 Judgement quantization

**[OBSERVED-PUB]** The public wiki is internally inconsistent at commit
`f7a76278011d3de649cf1ccf6b2b0b02a0512669`. `Beatmap/Overall_difficulty`
describes `hit error < round(hit window)` and windows up to 0.5 ms
shorter per side; `Gameplay/Judgement/osu!` describes rounded hit error
plus truncated maximum windows and says up to 1.5 ms shorter per side.
Stable's exact boundary rule is therefore **[UNRESOLVED]**.
**[OBSERVED-REF]** lazer independently specifies `Floor(x) − 0.5` in
`OsuHitWindows.SetDifficulty`; that is a lazer fact, not proof of the
stable rule.

**Engineering significance:** nagoya! must not inherit an unverified
rounding bias. Its native mode can use unquantized float windows; a
stable-compatibility profile is enabled only after boundary measurements
resolve the conflict (REQ-TI-01 and `gameplay-verification.md`).

### 3.6 Laboratory input-injection constraints (environmental)

**[OBSERVED-LAB]** Linux/Wine: XTEST keyboard works, XTEST mouse does
not reach stable under Wine (XI2 limitation); macOS lab: physical US-key
CGEvent events work with Wine where unicode-string events are ignored.
These are lab-environment properties, not client behavior, recorded here
so benchmark procedures (section 9) are reproducible.

---

## 4. Timing and audio synchronization

### 4.1 Judgement windows (the core measurable timing contract)

**[OBSERVED-PUB]** wiki `Beatmap/Overall_difficulty` (values are ±
half-windows centred on the object time):

| Ruleset | Judgement | Nominal window (ms) |
|---|---|---|
| osu! | 300 | `80 − 6 × OD` |
| osu! | 100 | `140 − 8 × OD` |
| osu! | 50 | `200 − 10 × OD` |
| osu!taiko | Great | `50 − 3 × OD` |
| osu!taiko | Ok | `120 − 8 × OD` (OD≤5), `110 − 6 × OD` (OD≥5) |
| osu!taiko | Miss | `135 − 8 × OD` (OD≤5), `120 − 5 × OD` (OD≥5) |
| osu!mania | MAX | `16` (fixed) |
| osu!mania | 300 / 200 / 100 / 50 | `64 − 3×OD` / `97 − 3×OD` / `127 − 3×OD` / `151 − 3×OD` |

Mod effects (same wiki section): Easy halves OD; Hard Rock ×1.4 OD
(max 10); Double Time → windows 33% shorter; Half Time → 33% larger.
Slider leniency: in osu!, sliders award a 300 if hit within the 50
window (removed under ScoreV2).

**[OBSERVED-REF]** lazer osu! ruleset cross-check (ppy/osu @ `88a1332`
`OsuHitWindows.cs`): ranges `(80,50,20)`, `(140,100,60)`, `(200,150,100)`
with `Floor(...) − 0.5`; fixed `MISS_WINDOW = 400`; `WindowFor` returns
± ms. Computed **lazer-reference** values (not asserted as stable values
while the public stable rounding descriptions conflict):

| OD | 300 ± | 100 ± | 50 ± |
|---|---|---|---|
| 0 | 79.5 ms | 139.5 ms | 199.5 ms |
| 5 | 49.5 ms | 99.5 ms | 149.5 ms |
| 8 | 31.5 ms | 75.5 ms | 119.5 ms |
| 10 | 19.5 ms | 59.5 ms | 99.5 ms |

**[DERIVED]** At OD10 + Double Time, the lazer-reference 300 window is
≈ 19.5 / 1.5 = **13 ms**; the nominal formula gives ≈ 20 / 1.5 =
**13.33 ms** before stable's unresolved rounding. Either scale requires
sub-millisecond input timestamps (REQ-IN-01, REQ-TI-02).

### 4.2 Frame limiter and frame-time behavior

**[OBSERVED-PUB]** wiki `Client/Options` + `Performance_troubleshooting`:

| Limiter | Behavior |
|---|---|
| `VSync` | Limits to monitor refresh rate; forces waiting for the full frame before display (tearing vs lag trade-off) |
| `Power Saving` | 2× monitor refresh rate; consistent frame pacing; recommended for older PCs/battery |
| `Optimal` (default) | 8× refresh rate, **capped at 960 FPS**; wiki: recommended, low input latency |
| `Unlimited (gameplay)` | No limit during gameplay; outside gameplay limited to 2× refresh **or 240 FPS, whichever is higher**; wiki: not recommended (stutters), and `Optimal` offers *"imperceivable changes in system (input to output) latency"* vs Unlimited |
| `Custom` | Via config only: `FrameSync = Custom`, `CustomFrameLimit = <value>`; on Stable values >1000 allowed (Cutting Edge reverts >999 to 999); cannot be selected with the in-game `F7` cycle |

- `F7` cycles frame limiters in-game; `Ctrl+F11` toggles the **frame
  times graph** (holding Ctrl pauses it) [OBSERVED-PUB] Keyboard_shortcuts.
- Wiki rationale for not rendering unlimited frames: garbage-collection
  overhead causing spike frames, thermal throttling, and unexpected
  behavior above ~1000 FPS [OBSERVED-PUB] (stable runs on .NET
  Framework; the GC reference is the wiki's own explanation).
- Inactive window → automatic 30 FPS cap [OBSERVED-PUB].

**[DERIVED]** Frame times: 60 FPS → 16.7 ms; 240 FPS → 4.2 ms;
`Optimal` at 60 Hz → 480 FPS → 2.08 ms; at 144 Hz → 960 FPS (cap) →
1.04 ms. These frame times bound the frame-polled input sampling
interval (section 3.1).

### 4.3 Offset model and calibration

**[OBSERVED-PUB]** wiki `Client/Options` + `Client/Options/Offset_Wizard`:

- **Universal offset** (global, default 0 ms, slider) applies to all
  beatmaps **in addition to the local offset**.
- **Local offset** adjusted during play mode with `+` / `−`; hold `Alt`
  to change precision [OBSERVED-PUB] Keyboard_shortcuts "Play mode".
- **Offset wizard**: metronome ticking with vertical green bars
  scrolling across the screen; ticks flash white and play a tick sound
  when crossing the center line; the last-selected song plays;
  universal offset shown top-left, adjusted with Up/Down arrows or
  mouse wheel; `Half tick` / `Tick on other beat` / `Double tick`
  metronome-rate options; exiting with Back or `Esc` **sets** the
  universal offset. Access via Options quick-search `offset` →
  `Offset wizard` button; `Ctrl+O` cannot open the wizard outside the
  main menu.
- **Audio compatibility mode** (default Disabled): *"Uses the legacy
  audio engine which has higher latency but is more compatible."*
- Output device dropdown (default `Default`); master/music/effect
  volume via `Alt`+scroll or `Alt`+arrows.

### 4.4 Audio playback status in the lab

**[OBSERVED-LAB]** Audible audio playback is **NOT TESTED** (report
v0.4.2 row 18): output device detected, automated audible verification
unavailable; manual listening required. The macOS lab's default output
was a Bluetooth speaker (JBL Go 5).

**[HYPOTHESIS]** Bluetooth output adds substantial and variable latency;
any timing benchmark taken on that setup would measure the environment,
not the client. Procedure M3 requires a wired/loopback path.

### 4.5 Clock drift and audio-clock behavior

**[NOT MEASURED]** No public documentation of stable's audio-clock
drift handling was found, and the lab has not measured it. Procedure M3
(section 9) defines a 30-minute drift characterization run. nagoya!'s
drift-correction design (audio-timing.md) therefore remains a
**[PROPOSED]** original design, not a stable-derived fact.

---

## 5. Navigation efficiency, responsiveness, and state transitions

### 5.1 Screen flow and observable states

**[OBSERVED-PUB]** wiki `Client/Interface` + `Client/Keyboard_shortcuts`:

```text
Intro/main menu (cookie pulses to music BPM; 60 BPM when idle)
  │  P / E / O open play menu; P×3 = Solo; P×2,M = Multi; E×2 = Edit
  │  Alt+Enter toggles fullscreen; Esc = back/cancel
  ▼
Song select (type-to-search; carrousel; rankings panel; gameplay toolbox)
  │  Enter = play difficulty; Ctrl+Enter = Auto; Ctrl+Shift+Enter = Cinema
  ▼
Gameplay (Space = skip intro; Esc = pause)
  │  Ctrl+R / ` (held briefly) = quick retry, skips intro on retry
  ▼
Results (passed) — distinct from failed-play screen [OBSERVED-LAB]
  │  scroll down / button = extended (online) results
  ▼
Extended results (local + online leaderboards, save replay, rate map)
  │  return to song select
```

**[OBSERVED-PUB]** Sign-in gate: if not signed in, the options menu
opens automatically on startup prompting sign-in; continuing as
**Guest** disables online score fetch/submission and multiplayer.

**[OBSERVED-LAB]** Login outcomes: success → login reply `USER_ID=3`
plus protocol version 19, privileges, channel info, main-menu icon,
friends list, silence-end, presence/stats; wrong password → `USER_ID=-1`
with notification `Nagoya: Incorrect credentials` (report v0.4.2 rows
6–7). Explicit logout via Options → Sign Out sends packet 2, revokes
the session, and renders the signed-out login UI; peer observes
`USER_LOGOUT`; re-login restores presence (row 15).

### 5.2 Song select interaction model

**[OBSERVED-PUB]** wiki `Client/Interface` §Song select and
`Client/Keyboard_shortcuts` §Song select:

- **Search**: just start typing (when options/chat closed). Default is
  full-text search requiring **all** specified words; structured
  filters exist, e.g. `ar=8`, `stars>=5` (main page: `Beatmap_search`).
- **Sort tabs**: By Artist, By BPM (highest used for changing-BPM maps),
  By Creator, By Date Added (oldest→newest), By Difficulty (star
  rating, easiest→hardest; **splits difficulties of a set apart**),
  By Length, By Rank Achieved (worst→best), By Title.
- **Groups**: No grouping, By Difficulty, and further expandable
  groupings; `Shift+Enter` expands/collapses; `Shift+Left/Right`
  enters next/previous group.
- **Beatmap information panel**: length, BPM (slowest/fastest + most
  common in parentheses), object counts (objects/circles/sliders/
  spinners), OD, HP, star rating; hovering beatmap information shows
  **hit windows** (wiki Overall_difficulty).
- **Rankings panel states**: `Not Submitted`; `Update to latest
  version` (updating **wipes local scores**; replays exportable by
  right-click); `Latest pending version`; `No records set!`; replays
  shown when they match the view setting; local scores via `Local
  Rankings` dropdown.
- **Hotkeys**: `F1` mods, `F2` random (randomly scrolls through all
  beatmaps and picks one), `Shift+F2` back to pre-random selection,
  `F3` beatmap options, `F5` reprocess beatmaps, `Shift+Delete` delete
  dialog (set/difficulty/all visible), `Ctrl+1..4` game mode,
  `Ctrl+A` toggle Auto, `Ctrl+F3`/`Ctrl++` and `Ctrl+F4`/`Ctrl+-`
  mania scroll speed, `Ctrl+Backspace` delete last search word,
  `Up/Down` difficulty, `Left/Right` beatmap, `PageUp/Down` scroll,
  `Enter` enter/play, `Shift+Left/Right` group navigation.
- **Mod menu**: click icons (multi-variation mods cycle on re-click),
  combined score multiplier displayed, `1` = reset all mods, `2`/`Esc`
  = close; in-menu mod hotkeys include `Q` Easy, `W` No Fail, `E` Half
  Time, `A` Hard Rock, `S` Sudden Death (`S` twice = Perfect), `D`
  Double Time (`D` twice = Nightcore), `F` Hidden/Fade In.

**[OBSERVED-LAB]** The actual client rendered imported synthetic map
metadata (title/mapper/length 00:22/BPM 120/Objects 8/Circles 8/
CS4 AR6 OD6 HP6/star rating) and seeded Stable leaderboard rows
`labpeer 123,456 (8x)`, `labstable 100,000 (8x)` in song select
(report v0.4.2 rows 20–21).

### 5.3 Gameplay, pause, and retry

**[OBSERVED-PUB]** wiki Keyboard_shortcuts "Play mode": `Esc` pause
(returns to song selection when watching a replay or using Auto/Cinema);
`Space` skip to gameplay; `Tab` toggle scoreboard; `Shift+Tab` hide
in-game interface; `H` hide scoreboard/replay interface; `F3`/`F4`
mania speed near the start; `+`/`−` local offset (`Alt` = precision);
`Ctrl+R` or backtick **held briefly** = quick retry, **skips the intro
upon retry**.

**[OBSERVED-LAB]** Results-screen detection distinguishes failed-play
screens from passed results; results OCR can split stylized digits, so
classification waits for the screen to settle (report v0.4.2 finding 7).

### 5.4 Results and replays

**[OBSERVED-PUB]** wiki `Client/Interface` §Results screen: local
scores are stored on the computer; extended results (scroll down)
provide user panel (pp, global rank, total score, accuracy, level bar),
`Save replay to Replays folder`, `Add as online favourite`, local
leaderboard, `Beatmap Ranking` and `Overall Ranking` sections (only for
qualified/ranked/loved maps and only online), play count/pass rate, and
beatmap rating. Replay-mode speed keys `5` pause, `6`/`0` resume/1×,
`7` 2×, `8` 3×, `9` 4× — **cuttingedge release stream only**
[OBSERVED-PUB] Keyboard_shortcuts §Replay mode.

### 5.5 Responsiveness and robustness observed in the lab

**[OBSERVED-LAB]** (report v0.4.2, macos-stable-environment.md,
opener README):

- Cold launch qualification **3/3 PASS** with bounded retries; startup
  phases `loading → main_menu`. Under Linux/Wine ~50% of launches died
  in early load (`System.AccessViolationException` in the obfuscated
  module initializer / native `osu!auth.dll` path → CLR `80131506`);
  the opener treats the first ~45 s as a "danger window" and retries
  past it. Classified **environmental**, not client behavior.
- A stale `.require_update` marker forces repair/updater mode whose
  child relaunch **drops `-devserver`** and contacts official endpoints
  (observed via Wine `+process`); the client also maintains
  un-intercepted official update/asset connections alongside lab
  Bancho traffic.
- Truncated configs (killed instances corrupt `h_*.dll` checksum
  lines) cause updater re-update loops (≥3 update threads within
  600 s); the opener snapshots configs before every launch and
  auto-restores intact backups.
- Bancho polling: **47 client PING / 47 server PONG** packets in a 15 s
  logged-in run [DERIVED] ≈ 3.1 Hz (~320 ms cadence) in that run.
- Server restart mid-session: client stayed alive and received **24
  Bancho 200 responses** after restart; persisted-session presence/chat
  routing restored on next poll.
- Score submission endpoint `POST /web/osu-submit-modular-selector.php`
  → 404 produced the client message **"Score submission is disabled"**
  — an explicit, honest failure surface rather than a silent failure.

---

## 6. Interoperability behavior (summary; details in `rulesets.md`)

**[OBSERVED-LAB]** report v0.4.2 rows 6–23 and
`docs/protocol/bancho.md` / `score-submission.md`:

- Bancho HTTP login/poll/ping-pong, presence/stats, channels
  (auto-join `#osu`, `/join`, `/part`), friends list/add/remove,
  client-authored public and private chat, peer→client delivery,
  logout/re-login with peer-observed presence, restart recovery.
- Stable web endpoints observed with shapes: `bancho_connect.php`
  (200 empty), `osu-getfriends.php` (200 body `4`),
  `osu-getbeatmapinfo.php` (200 pipe-delimited line),
  `osu-osz2-getscores.php` (200 seeded rows), `osu-getseasonal.php`
  and `menucontent.json` (200); avatar host and non-core endpoints
  (`osu-markasread.php`, `lastfm.php`, `osu-rate.php`) answer honest
  404s.
- Score submission is **BLOCKED** server-side (Rijndael-256, ADR-0005);
  the client's observable response to the missing endpoint is the
  explicit "Score submission is disabled" message.
- Lazer cross-checks [OBSERVED-LAB] v0.4.0/v0.4.1: Autopilot completes
  but never submits (ReplayPlayer is not a SubmittingPlayer); chat ack
  ~60 s; menu idles to logo after ~6 s, Return wakes it.

---

## 7. Benchmark tables

Targets in the right-hand column are **[PROPOSED]** original nagoya!
requirements; each is measurable by the methods in section 9 or by
unit/integration tests. "Stable value" columns cite their evidence
label.

### 7.1 Timing and judgement benchmarks

| Metric | osu!stable value | nagoya! target [PROPOSED] |
|---|---|---|
| 300 window formula (osu!) | `80 − 6×OD` nominal ± [OBSERVED-PUB]; stable effective rounding [UNRESOLVED] | Stable-compatible mode only after boundary evidence; Native mode: unquantized float windows (REQ-TI-01) |
| Tightest common window (OD10+DT, 300) | ≈13 ms lazer-reference / ≈13.33 ms nominal [DERIVED] | Judgement timestamp precision ≤1 ms, target ≤0.1 ms (REQ-TI-02) |
| Judgement boundary quantization | Wiki pages conflict: 0.5 vs 1.5 ms shorter per side [OBSERVED-PUB] | No inherited bias in native mode; compat rule fixed by boundary tests |
| Miss/lifetime window (lazer cross-check) | `MISS_WINDOW = 400 ms` is used for osu! lifetime/clamping and Classic note lock; ordinary circle auto-miss follows the MEH window [OBSERVED-REF] | Profile-specific auto-miss, lifetime, and clamp rules; never treat 400 ms as the ordinary auto-miss window |
| Rate-mod scaling | DT ÷1.5, HT ×1.33 windows [OBSERVED-PUB] | Identical scaling in compat mode; exact rational arithmetic |
| Frame limiter default | `Optimal` = 8× refresh cap 960 FPS [OBSERVED-PUB] | Adaptive default targeting ≤2 ms frame time with VRR awareness (REQ-TI-03) |
| Unlimited behavior | Gameplay-only uncapped; menus capped at max(2× refresh, 240) [OBSERVED-PUB] | Uncapped option with explicit latency/tearing warning; menu cap retained (REQ-TI-03) |
| Frame-time visibility | `Ctrl+F11` frame times graph [OBSERVED-PUB] | Always-available frame-time overlay with p50/p99/max and CSV export (REQ-TI-04) |
| Offset model | Universal (global) + local (per-map) offsets; `+`/`−` in play, `Alt` precision [OBSERVED-PUB] | Same two-tier model, importable from stable configs where lawful; calibration wizard (REQ-AU-01/02) |
| Audio engine fallback | "Compatibility mode" = legacy higher-latency engine [OBSERVED-PUB] | Backend selection with recorded latency per backend; automatic fallback on underruns (REQ-AU-03) |
| Clock drift handling | [NOT MEASURED] | Audio-clock master + drift correction ≤50 ms hard / ≤10 ms gentle thresholds (audio-timing.md) (REQ-TI-05) |

### 7.2 Input benchmarks

| Metric | osu!stable value | nagoya! target [PROPOSED] |
|---|---|---|
| Gameplay key sampling | Per-frame state polling; 15 ms taps missed in lab [OBSERVED-LAB] | Event-timestamped judgement independent of frame rate; taps ≥1 ms always detected (REQ-IN-01) |
| Quick retry gesture | `Ctrl+R`/backtick "must be held briefly", skips intro [OBSERVED-PUB] | Retry actionable within 150 ms; hold-to-confirm ≤150 ms or single-press option; intro skip retained (REQ-UX-01) |
| Raw input | Optional checkbox, default **off**; ignores acceleration [OBSERVED-PUB] | Raw input available per-platform with source timestamps where available and flagged receipt timestamps otherwise; default on where supported (REQ-IN-02) |
| Input telemetry | Reports/sec + latency ms shown when raw input enabled [OBSERVED-PUB] | Always-available input overlay: event rate, queue depth, dropped-count, timestamp source (REQ-IN-03) |
| Tablet mapping | "Map absolute raw input to window", default follows raw input [OBSERVED-PUB] | Normalized active-area mapping + rotation + win-only confinement (REQ-IN-04) |
| Focus loss | Auto 30 FPS cap when inactive; minimise-on-alt-tab default on [OBSERVED-PUB] | Immediate auto-pause on focus loss during gameplay + key-state reset on regain (REQ-IN-05) |
| High-polling devices | [NOT MEASURED] | 8 kHz reports bounded-queue with drop counter, batch drain (input.md) (REQ-IN-06) |
| Cursor confinement | Dropdown, default `Only when fullscreen` [OBSERVED-PUB] | Equivalent confinement options; raw input continues outside window in fullscreen |

### 7.3 Navigation and responsiveness benchmarks

| Metric | osu!stable value | nagoya! target [PROPOSED] |
|---|---|---|
| Search model | Type-to-search, all-words full text + filters (`ar=8`, `stars>=5`) [OBSERVED-PUB] | Superset operators + saved searches + result counts (ux-principles.md) (REQ-UX-02) |
| Random selection | `F2` random scroll-pick; `Shift+F2` returns to previous [OBSERVED-PUB] | Same two-key random/back pattern (REQ-UX-03) |
| Sort/group | 8 sort criteria; By Difficulty splits sets; expandable groups [OBSERVED-PUB] | Same criteria plus stable-sort guarantee and persistent state (REQ-UX-04) |
| Keyboard coverage | Extensive hotkeys game-wide/menu/song select/play/replay [OBSERVED-PUB] | 100% of actions keyboard-reachable; cheat sheet overlay (REQ-UX-05) |
| Skip intro | `Space` skips to gameplay [OBSERVED-PUB] | Same; configurable auto-skip (REQ-UX-01) |
| Results → next action | Retry / extended results via scroll; local scores persisted [OBSERVED-PUB] | One-key retry, next/previous difficulty, replay watch from results (REQ-UX-06) |
| Screen transitions | [NOT MEASURED] | ≤150 ms transitions, no blocking loads during navigation (REQ-UX-07); procedure M4 |
| Startup states | loading → main_menu; modal-blocked state until acknowledged [OBSERVED-LAB] | Explicit typed startup/state machine; blocking states surfaced honestly, never bypassed (REQ-ST-04) |
| Bancho poll cadence | 47 PING/15 s ≈ 3.1 Hz observed [OBSERVED-LAB][DERIVED] | Server-tolerant polling; cadence characterization procedure M5 |
| Restart recovery | Client survives server restart; 24×200 responses after restart [OBSERVED-LAB] | Automatic re-establishment without duplicate state (REQ-ST-02) |
| Failure surfaces | "Score submission is disabled" on endpoint 404 [OBSERVED-LAB] | Explicit user-visible failure states for every blocked operation (REQ-ST-03) |
| Config robustness | Truncated configs → updater re-update loops [OBSERVED-LAB] | Atomic config writes (temp+rename), integrity detection, backup rotation (REQ-ST-01) |

### 7.4 Interoperability benchmarks

| Metric | osu!stable value | nagoya! target [PROPOSED] |
|---|---|---|
| Bancho protocol version | 19 reported at login [OBSERVED-LAB] | Report/negotiate version explicitly; tolerate peer versions |
| Login outcomes | `USER_ID>0` success / `USER_ID=-1` + notification failure [OBSERVED-LAB] | Same contract via `nagoya-client-server` SDK |
| Beatmap import | Command-line `.osz` import; metadata rendered [OBSERVED-LAB] | Drag-and-drop + CLI import; identical metadata panel fields (REQ-INT-01) |
| Leaderboard rendering | Rows from `osu-osz2-getscores.php` rendered in song select [OBSERVED-LAB] | Stable web endpoint compatibility where in scope (rulesets.md §6) |
| Score submission | Endpoint present; failure shows explicit disabled message [OBSERVED-LAB] | Lazer solo-score flow as primary; stable flow only when Rijndael-256 blocker lifts (ADR-0005) |
| Offline behavior | Guest mode: no online scores/submission [OBSERVED-PUB] | Full offline play with local scores/replays; online features degrade explicitly (REQ-INT-02) |

---

## 8. Original engineering requirements for nagoya!

Each requirement is original design work informed by the observations
above. Verification methods reference section 9 procedures (M1–M6),
unit/integration tests (T), or lab actual-client suites (L).

**Input**

- **REQ-IN-01** — Judgement uses correlated source/event timestamps where
  available (otherwise flagged receipt timestamps), never frame-sampled key
  state. Metric: 1 ms taps registered at any frame rate ≥60 FPS. Verify: T
  (synthetic event injection), M2.
- **REQ-IN-02** — Raw input with per-report source timestamps where the
  OS/device provides them (Windows Raw Input API, Linux evdev, macOS
  CGEventTap best-effort), otherwise flagged receipt timestamps. Metric:
  timestamp source and uncertainty documented per event. Verify: T, L.
- **REQ-IN-03** — Input telemetry overlay (event rate, queue depth,
  drops, clock source) available at all times, not only when raw input
  is on. Verify: T (screenshot/OCR in lab).
- **REQ-IN-04** — Tablet absolute-area mapping with rotation and
  window confinement options. Verify: T.
- **REQ-IN-05** — Focus loss during gameplay auto-pauses within one
  audio buffer; all keys treated as released on regain. Verify: L
  (focus events via lab GUI probe), T.
- **REQ-IN-06** — 8 kHz polling support: bounded SPSC queue (4096
  events), batch drain, and visible overflow counters. Menus may drop oldest
  cursor samples; any gameplay-queue overflow invalidates a ranked session
  rather than dropping input. Verify: T (synthetic flood), M2 variant.

**Timing and audio**

- **REQ-TI-01** — Two play modes: *stable-compat* (boundary rule
  established by actual-client measurements) and *native* (unquantized
  float windows with an explicit `abs(e) <= W` boundary), plus an optional
  *lazer-reference* test profile. Metric: compat-mode windows match the measured
  boundary cases exactly; native mode has no inherited rounding bias.
  Verify: T (golden window tables per OD 0–10, all rulesets) and the
  boundary procedure in `gameplay-verification.md`.
- **REQ-TI-02** — Input timestamp precision ≤1 ms guaranteed, ≤0.1 ms
  target, with source/receipt provenance and an explicit correlation to the
  separate audio clock domain. Verify: T (clock correlation tests), M1.
- **REQ-TI-03** — Frame limiter modes: adaptive "optimal-like" default
  (target frame time ≤2 ms, VRR-aware cap), fixed caps, uncapped with
  warning; menu cap when uncapped; automatic 30 FPS-style power saving
  when unfocused is replaced by pause, not slowdown. Verify: T, M6.
- **REQ-TI-04** — Frame-time graph with p50/p90/p99/max and CSV export.
  Verify: T, M6.
- **REQ-TI-05** — Audio-clock-master timing with drift correction
  (gentle ≤10 ms, hard resync ≤50 ms thresholds) and clock-correlation
  logging. Verify: T (simulated drift), M3.
- **REQ-AU-01** — Two-tier offset model (universal + local) with
  in-play local adjustment and precision modifier. Verify: T, L.
- **REQ-AU-02** — Original calibration wizard (metronome + visual
  ticks, median-of-3 tapping) producing the universal offset. Verify: L
  (manual), M3.
- **REQ-AU-03** — Audio backend selection with per-backend latency
  reporting and automatic buffer-size adaptation on underrun; no silent
  glitching. Verify: T (underrun injection), M3.

**Navigation and UX**

- **REQ-UX-01** — Retry/skip-intro gestures actionable within 150 ms;
  quick retry skips the intro; hold-to-confirm bounded ≤150 ms.
  Verify: M4, T.
- **REQ-UX-02** — Search: full-text all-words default plus structured
  operators superset (`ar=`, `stars>=`, `sr>`, `length<`, `status=`,
  …), saved searches, visible result counts. Verify: T.
- **REQ-UX-03** — Random selection with one-key return to the previous
  selection. Verify: T, M4.
- **REQ-UX-04** — Sort/group model covering the stable criteria
  (artist, BPM, creator, date added, difficulty, length, rank, title)
  with stable sorting and persistent state. Verify: T.
- **REQ-UX-05** — 100% keyboard reachability with a cheat-sheet
  overlay; shortcuts rebindable. Verify: T (shortcut coverage test).
- **REQ-UX-06** — Results screen one-key actions: retry, watch replay,
  next/previous difficulty, back; local scores and replay saving.
  Verify: T, L.
- **REQ-UX-07** — Screen transitions ≤150 ms; no blocking loads during
  navigation; background loading with priorities (architecture.md).
  Verify: M4.

**State and robustness**

- **REQ-ST-01** — Atomic config writes with integrity detection and
  backup rotation (stable's truncated-config re-update loops are the
  anti-example). Verify: T (kill-during-write simulation).
- **REQ-ST-02** — Server restart mid-session: automatic
  re-establishment, no duplicate state, persisted sessions recovered.
  Verify: L (extends existing restart experiments).
- **REQ-ST-03** — Every blocked/failed operation surfaces an explicit
  user-visible state (the "Score submission is disabled" pattern),
  never a silent failure. Verify: T, L.
- **REQ-ST-04** — Typed state machine for startup/screens/overlays;
  blocking modals are first-class states (`modal_blocked`), acknowledged
  through normal UI only. Verify: T, L.

**Interoperability**

- **REQ-INT-01** — `.osz`/`.osu` import (drag-and-drop and CLI) with a
  metadata panel covering length, BPM (min/max/most common), object
  counts, OD/HP/CS/AR, star rating, and hit-window display on hover.
  Verify: L (extends gameplay-suite), T (golden parse fixtures).
- **REQ-INT-02** — Full offline mode (local scores, replays, beatmap
  management) with explicit degradation of online features; Guest-like
  state is explicit, not implicit. Verify: L, T.
- **REQ-INT-03** — `nagoya-client-server` SDK implements the observed
  Bancho and Lazer API v2 contracts (rulesets.md §6) with protocol
  version reporting and honest 404 handling. Verify: L (existing
  actual-client suites), T.

---

## 9. Reproducible measurement plan (closes the [NOT MEASURED] gaps)

All procedures extend the existing laboratory tooling
(`tools/client-lab/macos/lab.py`, `gui_probe.swift timeline` with
bounded key-hold milliseconds, `proxy.py` traces) and follow lab
discipline: bounded retries, one variable at a time, timestamped
evidence, PASS/FAIL/BLOCKED/NOT TESTED classification, no bypassing of
client restrictions.

| ID | Question | Procedure | Output metric |
|---|---|---|---|
| **M1** | Input-to-photon latency, stable vs nagoya! | High-speed camera (≥240 FPS) recording input device + screen; automated click/key script driving a visual flash on a synthetic map; frame-count analysis | min/mean/p50/p99 ms |
| **M2** | Tap-detection threshold vs frame limiter | `gui_probe timeline` key holds of 5/10/15/20/30/50 ms at limiters 60/240/Optimal/Unlimited on synthetic map 9101-style; judgement outcomes read from results OCR | minimum detected tap (ms) per limiter; confirms/refutes §3.1 hypothesis |
| **M3** | Audio latency + clock drift | Wired/loopback audio path (Bluetooth excluded); 30 min tone track; sample audio position vs monotonic clock every 100 ms via proxy/client logs; offset-wizard-style tapping runs for perceived latency | drift PPM, offset ms, underrun count; currently BLOCKED on audible-audio lab capability |
| **M4** | Navigation responsiveness | Timestamped screenshot pairs around keypresses for menu→song select→gameplay→pause→retry→results loops, stable vs nagoya! | transition times (ms) per edge |
| **M5** | Bancho poll cadence characterization | 60 s+ logged-in runs; proxy trace PING timestamps; histogram of inter-poll intervals | cadence distribution (the 47/15 s observation is a single run) |
| **M6** | Frame-time distribution per limiter | `Ctrl+F11` frame-times graph capture plus config-logged frame times where available, per limiter setting | p50/p99/max frame time, spike frequency |

---

## 10. Corrections and open questions

### Corrections applied during this study

- `input.md` §8 previously listed inaccurate judgement windows
  (e.g. lazer "OD5 ±54 ms"). Replaced with primary-sourced values
  (wiki stable formulas + ppy/osu `OsuHitWindows.cs`); see commit
  `ad30a03`. The correction method — public wiki plus pinned reference
  cross-check — is the pattern for all future numeric claims.
- A later cross-check found that `Beatmap/Overall_difficulty` and
  `Gameplay/Judgement/osu!` disagree about stable rounding (0.5 versus
  1.5 ms shorter per side) at the same wiki commit. This document and
  `input.md` now mark stable's effective boundaries **[UNRESOLVED]**;
  only the nominal formulas and lazer-reference values are asserted.

### Open questions

1. **Stable judgement-boundary rounding** — the two public descriptions
   conflict. Measure hits immediately around integer and fractional
   boundaries using the procedure in `gameplay-verification.md` before
   implementing a stable-compat rounding profile.
2. **Stable audio-clock drift behavior** — undocumented publicly;
   M3 required before any compat claim about drift handling.
3. **Frame-polled input at high frame rates** — does stable's effective
   input sampling actually reach sub-2 ms at `Optimal` on high-refresh
   displays, or is gameplay update rate decoupled from render rate?
   M2 answers this.
4. **Poll cadence variance** — is the observed ~320 ms Bancho cadence
   fixed, load-dependent, or endpoint-dependent? M5.
5. **Local offset precision steps** — the wiki notes `Alt` changes
   precision for `+`/`−` but not the step sizes; needs observation
   (trivial lab addition to M4).
6. **Replay-mode speed keys are cuttingedge-only** — should nagoya!
   gate any equivalent feature behind a release stream, or make it
   universally available? [PROPOSED: universally available.]
7. **Compat vs native judgement modes** — serving both stable-compat
   and higher-precision native windows raises leaderboard-fairness
   questions; proposal: per-ruleset/per-server ruleset config with
   explicit score flagging, mirroring Nagoya's ranking-category
   approach (ADR-0007).
