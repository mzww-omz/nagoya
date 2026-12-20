# UX principles for nagoya!

Research into rhythm game interaction patterns and original UX proposals
for the nagoya! client. Focus: minimizing friction and maximizing
responsiveness. All layout and interaction proposals are **original** —
no proprietary screen layouts, animations, or visual assets are
reproduced.

Evidence labels: **[OBSERVED]** cited source, **[ESTABLISHED]** standard
practice, **[PROPOSED]** original Nagoya design.

---

## 1. Design philosophy

**[PROPOSED]** Three core principles guide all nagoya! UX decisions:

1. **Zero-friction navigation** — the player should never wait for the
   interface. Every transition is animated at most 150 ms; every input
   is acknowledged within one frame.
2. **Keyboard-first, mouse-optional** — every action is reachable via
   keyboard shortcuts. The mouse is an accelerator, not a requirement.
3. **Progressive disclosure** — simple by default, powerful on demand.
   A new player sees "Play" and "Options". An expert sees search
   operators, custom key bindings, and per-ruleset configuration.

---

## 2. Main menu navigation

### Observed patterns

**[OBSERVED]** osu!stable uses a vertical text menu (Play, Edit, Options,
Exit) with hotkeys. osu!lazer uses a horizontal icon bar with a
fullscreen background slideshow. StepMania uses a grid of icons.

### Analysis

| Pattern | Friction | Discoverability | Speed |
|---|---|---|---|
| Vertical text list | Low | High | Fast (hotkeys) |
| Horizontal icon bar | Low | Medium | Medium |
| Grid of icons | Medium | High | Slow |
| Command palette (Ctrl+K) | Lowest | Low | Fastest |

### Proposal: hybrid menu with command palette

**[PROPOSED]** The nagoya! main menu combines:

- **Primary actions** as large, keyboard-navigable buttons: `Play`,
  `Edit`, `Multiplayer`, `Options`, `Exit`.
- **Command palette** (`Ctrl+Shift+P` or `F1`): fuzzy-searchable access
  to every action in the client — "open settings", "import beatmap",
  "toggle FPS counter", "change skin". Inspired by VS Code's command
  palette and Laurent Goulet's "Search or jump to…" pattern.
- **Recent activity strip**: last played beatmaps, recent replays, and
  unread messages — one keypress away from resuming.

```text
┌──────────────────────────────────────────┐
│  nagoya!                    [user avatar] │
│                                          │
│   ▶ Play          (Enter)                │
│   ✎ Edit          (E)                    │
│   ⚔ Multiplayer   (M)                    │
│   ⚙ Options       (O)                    │
│   ✕ Exit          (Esc)                  │
│                                          │
│  Recent: [beatmap A] [beatmap B] [replay] │
│                                          │
│  Press F1 for command palette…           │
└──────────────────────────────────────────┘
```

---

## 3. Song selection

### Observed patterns

**[OBSERVED]** osu! song select (ppy/osu wiki, "Interface"; ppy/osu
issue #18890 "Song select design and UX pass"):

- Carousel or list view of beatmapsets.
- Search matches artist, title, creator, and tags.
- Sort by title, artist, difficulty, date added, last played, rank.
- Group by beatmapset, artist, or no grouping.
- Difficulty selection within a set via a secondary panel.
- Mod selection via a toolbar or hotkeys.

**[OBSERVED]** Etterna/StepMania use pack-based folder navigation with
per-song difficulty lists. Filters apply per-screen.

### Friction analysis

| Interaction | osu!stable | osu!lazer | Proposed nagoya! |
|---|---|---|---|
| Open song select | Click "Play" | Click "Play" | `Enter` from menu |
| Search | Type to filter | Type to filter | Type to filter + `:` operators |
| Change sort | Click sort button | Click sort button | `F3` cycles, `Shift+F3` opens menu |
| Select difficulty | Click difficulty | Click difficulty | `Tab` / `Shift+Tab` or number keys |
| Toggle mods | Hotkeys (e.g. `Ctrl+Alt+H`) | Mod panel | Hotkeys + mod panel |
| Start play | Click or `Enter` | Click or `Enter` | `Enter` (always) |
| Random beatmap | `F2` | Random button | `F2` |
| Back | `Esc` | `Esc` | `Esc` |

### Proposal: query-based song select

**[PROPOSED]** The song select screen treats the search bar as a
**query language**, not just a text filter:

```text
# Examples:
artist:"Camellia" length<5:00 sr>5.0 sr<7.0
tag:jumptech status=ranked mode=osu
last_played<1w rank=SH acc>98%
```

- **Free text** matches artist, title, creator, tags, and source.
- **Operators**: `artist:`, `title:`, `mapper:`, `tag:`, `sr>` (star
  rating), `sr<`, `length>`, `length<`, `bpm>`, `bpm<`, `status=`,
  `mode=`, `last_played<`, `rank=`, `acc>`, `acc<`.
- **Real-time filtering**: results update as you type, with a visible
  count ("142 of 3,847 beatmaps").
- **Saved searches**: pin frequent queries as tabs.

**Layout** (original, not reproducing any existing client):

```text
┌─────────────────────────────────────────────────────────────┐
│ [search.................] 142/3847  Sort: SR ▾  Group: Set ▾ │
├──────────┬──────────┬──────────┬──────────┬─────────────────┤
│ ▸Set A   │ ▸Set B   │ ▸Set C   │ ▸Set D   │  Preview panel  │
│  [Easy]  │  [Normal] │  [Hard]  │  [Insane]│  ┌───────────┐  │
│  [Hard]  │  [Hard]  │  [Extra] │  [Expert]│  │ background│  │
│          │          │          │          │  │  thumbnail│  │
│          │          │          │          │  ├───────────┤  │
│          │          │          │          │  │ Title     │  │
│          │          │          │          │  │ Artist    │  │
│          │          │          │          │  │ Mapper    │  │
│          │          │          │          │  │ SR: 5.23★ │  │
│          │          │          │          │  │ Len: 3:42 │  │
│          │          │          │          │  │ BPM: 180  │  │
│          │          │          │          │  │ [mods…]   │  │
│          │          │          │          │  └───────────┘  │
├──────────┴──────────┴──────────┴──────────┴─────────────────┤
│ [HD] [HR] [DT] …        ↑↓ navigate  Enter play  Esc back   │
└─────────────────────────────────────────────────────────────┘
```

**Key interactions:**

- `↑`/`↓` or mouse wheel: navigate beatmapsets.
- `Tab`/`Shift+Tab`: cycle difficulties within the selected set.
- `1`–`9`: jump directly to difficulty by index.
- `Enter`: start playing the selected difficulty.
- `F2`: random beatmap (respects current filter).
- `F3`: cycle sort mode. `Shift+F3`: open sort menu.
- `F4`: cycle group mode.
- `Ctrl+F`: focus search bar from anywhere.
- `Esc`: clear search first, then go back.

---

## 4. Search, sorting, and filtering

### Established patterns

**[ESTABLISHED]** Effective search UIs in content-heavy applications
(see VS Code, JetBrains IDEs, web storefronts):

- **Instant results** — filter as you type, no submit button.
- **Result count** — always show "X of Y" so users understand filter
  scope.
- **Stable sort** — re-sorting after a score is set should not cause the
  list to jump unexpectedly.
- **Persistent state** — search query, sort mode, and group mode
  persist across sessions.

### Proposal: sort and filter model

**[PROPOSED]**

```rust
pub enum SortMode {
    Title, Artist, Mapper, Difficulty, StarRating,
    DateAdded, LastPlayed, PlayCount, RankAchieved,
    Length, Bpm, RecentlyUpdated,
}

pub enum GroupMode {
    None, Beatmapset, Artist, Mapper, Genre,
    DifficultyRange, PlayHistory, Collection,
}

pub struct SongSelectState {
    pub query: String,
    pub sort: SortMode,
    pub sort_descending: bool,
    pub group: GroupMode,
    pub ruleset_filter: Option<Ruleset>,
    pub status_filter: Vec<BeatmapStatus>,
    pub collection_filter: Option<CollectionId>,
}
```

- Sort and group controls are **always visible** (not hidden behind a
  hamburger menu).
- The sort dropdown shows the current mode with a direction arrow
  (`SR ↓` = descending star rating).
- Filters are **additive**: selecting "Ranked" + "Loved" shows both.

---

## 5. Difficulty selection

**[OBSERVED]** osu! shows difficulties as a vertical list within the
selected beatmapset, color-coded by difficulty rating. Etterna shows a
per-song list of charts with letter grades.

**[PROPOSED]** Difficulty selection in nagoya!:

- **Within song select**: `Tab` cycles difficulties; number keys `1`–`9`
  jump directly. The preview panel updates instantly.
- **Difficulty display**: each difficulty shows its ruleset icon, star
  rating (e.g. `5.23★`), and the player's best grade/accuracy on it.
- **Converted difficulties**: clearly labeled as converts (e.g. "3.71★
  (convert from osu!)") with the source ruleset noted.
- **Recommended difficulty**: on first visit to a beatmapset, highlight
  the difficulty closest to the player's recent average SR.

---

## 6. Modifier configuration

### Observed patterns

**[OBSERVED]** osu!stable uses hotkey combinations (`Ctrl+Alt+H` for
Hidden, etc.) and a mod selection screen. osu!lazer uses a mod panel
with clickable mod icons and a search field. Mods are grouped by category
(difficulty reduction, difficulty increase, automation, fun, conversion).

### Proposal: layered mod selection

**[PROPOSED]** Two interaction modes for mods:

**Mode A — Hotkeys (speed)**:

| Key | Mod | Key | Mod |
|---|---|---|---|
| `Ctrl+Alt+H` | Hidden | `Ctrl+Alt+D` | DoubleTime |
| `Ctrl+Alt+R` | HardRock | `Ctrl+Alt+N` | Nightcore |
| `Ctrl+Alt+E` | Easy | `Ctrl+Alt+F` | Flashlight |
| `Ctrl+Alt+S` | SuddenDeath | `Ctrl+Alt+P` | Perfect |
| `Ctrl+Alt+X` | NoFail | `Ctrl+Alt+L` | Relax |

**Mode B — Mod panel (discovery)**:

- Press `Ctrl+M` or click the mod button to open a searchable mod panel.
- Mods are grouped by category with descriptive text on hover.
- Active mods are shown as removable chips in the song select toolbar.
- Mod presets: save and load named mod combinations ("HD+HR farm",
  "DT practice").

**Design rules:**

- Mod hotkeys are **configurable** in settings.
- Incompatible mods are **grayed out** with a reason on hover (e.g.
  "Nightcore already includes DoubleTime").
- Score-affecting mods show their multiplier (e.g. `HD 1.06×`).

---

## 7. Gameplay HUD

### Observed patterns

**[OBSERVED]** Rhythm game HUDs typically show: score, combo, accuracy,
health bar, judgement text (hit results), and progress bar. osu!stable
places these at fixed screen positions; osu!lazer allows skin-based
repositioning.

### Proposal: minimal, skinable HUD

**[PROPOSED]** The default nagoya! HUD is deliberately minimal:

```text
┌──────────────────────────────────────────────────┐
│                                                  │
│                   (playfield)                    │
│                                                  │
│  ┌────────┐                                      │
│  │ 1,234  │  567x                               │
│  │  98.42%│  ⟨health bar⟩                        │
│  └────────┘                                      │
│                                                  │
│  [==========|---------------------------] 2:14  │
└──────────────────────────────────────────────────┘
```

- **Score + accuracy**: top-left, compact. Accuracy is the primary
  metric; score is secondary.
- **Combo**: center-left, large but unobtrusive. Animates on change
  (scale pulse, 100 ms).
- **Health bar**: bottom or top edge, thin. Color shifts green→yellow→
  red as health drops.
- **Progress bar**: bottom edge, thin line with time elapsed/remaining.
- **Judgement text**: appears at the hit position, floats upward and
  fades (300 ms). Configurable size and animation.
- **Hit error display** (optional, toggleable): a small bar showing
  early/late hit distribution — valuable for improvement.

**Skinability**: every HUD element is positionable and styleable via the
theme package system (see [implementation-roadmap.md](implementation-roadmap.md)).
The default theme is original; community themes can restyle without
code changes.

---

## 8. Pause and retry behavior

### Observed patterns

**[OBSERVED]** osu! pauses on `Esc`, showing a menu with Continue,
Retry, Settings, and Quit. Retry is instant (`Ctrl+R` or clicking
Retry). osu!lazer adds a "replay from here" option.

### Proposal: fast pause, faster retry

**[PROPOSED]**

```text
         ┌──────────────────┐
         │      PAUSED      │
         │                  │
         │  ▶ Continue  Esc │
         │  ⟲ Retry    Retry│
         │  ⚙ Settings      │
         │  ✕ Quit     Q    │
         │                  │
         │  ── or ──        │
         │  ⏮ Watch replay  │
         └──────────────────┘
```

- **Pause** (`Esc`): audio pauses within one audio buffer (~10–20 ms).
  The pause menu appears with a 100 ms fade-in.
- **Retry** (`R` or `Ctrl+R` from pause, or hold `R` during play for
  instant retry): restarts the beatmap with the same mods. **No
  confirmation dialog** — retry is always safe (the play was already
  recorded as a fail or can be discarded).
- **Quick retry from results**: `R` on the results screen retries
  instantly.
- **Watch replay from pause**: switches to replay mode at the current
  position, using the auto-generated replay of the current attempt.
- **Pause during breakpoint**: if the beatmap has a break section, the
  game can auto-pause during breaks (configurable).

**Key principle**: retry must be **faster than alt-tabbing out and back
in**. Every millisecond of friction between "I failed" and "I'm trying
again" breaks flow state.

---

## 9. Results presentation

### Observed patterns

**[OBSERVED]** osu! results screens show: rank (letter grade), score,
accuracy, combo, judgement breakdown (300s/100s/50s/misses), mods used,
and buttons for Retry, Replay, and Back. osu!lazer adds a score
breakdown graph and PP display.

### Proposal: informative, actionable results

**[PROPOSED]**

```text
┌──────────────────────────────────────────────────┐
│                                                  │
│   ███████  S                                      │
│                                                  │
│   Score:  1,234,567      Accuracy: 98.42%        │
│   Combo:  1,234x         Max combo: 1,300x       │
│   Mods:   HD HR          PP: 245pp (+12)         │
│                                                  │
│   ┌───────┬───────┬───────┬───────┬───────┐      │
│   │  300  │  100  │  50   │  Miss │  Total│      │
│   │ 1,102 │   98  │   12  │   3   │ 1,215 │      │
│   └───────┴───────┴───────┴───────┴───────┘      │
│                                                  │
│   Hit error: ◄───●───►  avg -3.2ms  (94% in ±10ms)│
│                                                  │
│   [R] Retry   [V] Watch replay   [Esc] Back      │
│   [↑] Next difficulty                            │
│                                                  │
└──────────────────────────────────────────────────┘
```

- **Grade animation**: the letter grade scales in with a 200 ms ease-out.
  No unskippable animation — any keypress dismisses it.
- **Hit error distribution**: a small histogram showing early/late hits.
  This is the single most useful feedback for improving aim/timing.
- **PP display**: shown only when playing on a Nagoya server that
  computes PP. Includes delta from personal best.
- **One-key actions**: `R` retry, `V` watch replay, `Esc` back, `↑`
  next harder difficulty, `↓` next easier difficulty.
- **New best indicator**: when a personal best is achieved, a subtle
  banner appears — no modal dialog blocking the screen.

---

## 10. Settings

### Proposal: categorized, searchable settings

**[PROPOSED]** Settings are organized into categories with a search bar:

| Category | Contents |
|---|---|
| **Audio** | Output device, master/music/effects volume, offset calibration, buffer size, audio engine backend |
| **Video** | Resolution, fullscreen mode, FPS limiter, VSync, frame time graph, renderer backend |
| **Input** | Key bindings, mouse sensitivity, raw input toggle, tablet area mapping, input overlay |
| **Gameplay** | Background dim, hit lighting, combo fire, judgement text size, hit error bar, fail condition |
| **Skin** | Theme selection, element scaling, color overrides, cursor style |
| **Online** | Server URL, credentials, auto-login, download mirror, chat settings |
| **Accessibility** | Colorblind profiles, reduced motion, screen flash toggle, UI scale, high contrast |
| **Advanced** | Update rate, log level, cache directory, debug overlays |

- **Search**: typing in the settings search bar filters settings across
  all categories.
- **Tooltips**: every setting has a one-line explanation on hover.
- **Reset**: per-category and global reset with confirmation.
- **Import/export**: settings can be exported to a file for sharing or
  backup.

### Offset calibration wizard

**[PROPOSED]** A guided audio/visual offset calibration tool:

1. Play a metronome track with visual cues.
2. The user taps along; the tool measures average offset.
3. Repeat 3 times; take the median.
4. Save as the global audio offset.

This is more reliable than manual trial-and-error and takes under
60 seconds.

---

## 11. Replay viewing

**[PROPOSED]** Replay viewing reuses the gameplay screen in a
**read-only mode**:

- **Playback controls**: play/pause, seek bar, speed control
  (0.25×/0.5×/1×/2×), frame-step forward/backward.
- **Input overlay**: shows the replay's recorded inputs in real time
  (key presses, mouse position).
- **Seek anywhere**: dragging the seek bar jumps to any point; the game
  state is reconstructed from the replay data.
- **Analysis overlay** (toggleable): hit error graph, combo graph,
  judgement timeline.
- **Export**: share replay files (.osr compatible, or nagoya-native
  format).

---

## 12. Beatmap management

**[PROPOSED]** A dedicated beatmap manager screen:

```text
┌──────────────────────────────────────────────────┐
│ Beatmap Manager                   [Import…]      │
│                                                  │
│ Collections:  ▸ All (3,847)                      │
│               ▸ Ranked (1,204)                   │
│               ▸ Favorites (56)                   │
│               ▸ Recent (23)                      │
│               ▸ + New collection…                │
│                                                  │
│ ┌──────────────────────────────────────────────┐ │
│ │ ▸ Camellia - Exit This Earthly Atomosphere   │ │
│ │   ▸ Different Heaven (5.87★)      [✓] [🗑]  │ │
│ │   ▸ Abyss of Time (6.12★)         [✓] [🗑]  │ │
│ │ ▸ siromaru - Black Rope (4.01★)   [✓] [🗑]  │ │
│ └──────────────────────────────────────────────┘ │
│                                                  │
│ Storage: 12.4 GB / 50 GB    [Open folder…]       │
└──────────────────────────────────────────────────┘
```

- **Import**: drag-and-drop `.osz` files, or import from a directory.
- **Collections**: user-defined groupings (favorites, tournament maps,
  practice sets).
- **Batch operations**: select multiple beatmaps for deletion or
  collection assignment.
- **Storage indicator**: shows disk usage with configurable cache limits.
- **Re-parse**: force re-parse of beatmap metadata (useful after manual
  file edits).

---

## 13. Keyboard shortcuts

### Proposal: comprehensive, configurable, discoverable

**[PROPOSED]** Every action has a default keyboard shortcut. All are
rebindable. A cheat sheet is available via `F12` or `?`.

| Context | Key | Action |
|---|---|---|
| Global | `F1` | Command palette |
| Global | `F12` | Shortcut cheat sheet |
| Global | `Esc` | Back / close overlay |
| Global | `Ctrl+,` | Open settings |
| Main menu | `Enter` | Play |
| Main menu | `E` | Edit |
| Main menu | `O` | Options |
| Main menu | `M` | Multiplayer |
| Song select | `Enter` | Start playing |
| Song select | `↑`/`↓` | Navigate beatmapsets |
| Song select | `Tab` | Next difficulty |
| Song select | `1`–`9` | Jump to difficulty by index |
| Song select | `F2` | Random beatmap |
| Song select | `F3` | Cycle sort mode |
| Song select | `F4` | Cycle group mode |
| Song select | `Ctrl+F` | Focus search |
| Song select | `Ctrl+M` | Open mod panel |
| Song select | `Ctrl+R` | Random mod preset |
| Gameplay | `Esc` | Pause |
| Gameplay | `R` (hold) | Quick retry |
| Gameplay | `Ctrl+S` | Toggle hit error bar |
| Gameplay | `F7` | Toggle FPS/frame time display |
| Pause | `Esc` | Continue |
| Pause | `R` | Retry |
| Pause | `Q` | Quit to song select |
| Results | `R` | Retry |
| Results | `V` | Watch replay |
| Results | `↑`/`↓` | Next/prev difficulty |
| Results | `Esc` | Back to song select |

**Design rules:**

- Shortcuts never conflict with text input (when the search bar is
  focused, only `Esc` and `Enter` are intercepted).
- Modifier-based shortcuts (`Ctrl+…`, `Alt+…`) are preferred for
  global actions; single keys for context-local actions.
- All shortcuts are listed in settings with rebinding support.

---

## 14. Accessibility

### Established guidelines

**[ESTABLISHED]** Game accessibility guidelines
(gameaccessibilityguidelines.com) and WCAG 2.1 AA (enforceable in the
EU since June 2025 under EN 301 549) define baseline requirements:

- **Colorblind support**: never convey information through color alone.
- **Motor impairment**: remappable controls, adjustable game speed,
  toggle vs. hold options.
- **Visual impairment**: screen reader compatibility, text-to-speech,
  high contrast modes, scalable UI.
- **Auditory impairment**: visual alternatives to audio cues.
- **Cognitive**: reduced motion options, customizable difficulty.

### Proposal: nagoya! accessibility features

**[PROPOSED]**

| Feature | Implementation |
|---|---|
| **Colorblind profiles** | Deuteranopia, protanopia, tritanopia palettes for hit objects, HUD, and UI. All color-coded information has a shape/pattern redundant indicator. |
| **Reduced motion** | Disables background slideshow, shortens transitions to instant, removes screen shake, disables combo fire animations. |
| **Screen flash toggle** | Disables full-screen flashes on fail/section pass. |
| **UI scale** | 75%–200% scaling for all UI elements independently of resolution. |
| **High contrast mode** | Maximum contrast between hit objects and background; optional background removal during gameplay. |
| **Key binding flexibility** | Every action rebindable; support for toggle vs. hold; one-handed presets. |
| **Game speed adjustment** | 0.5×–2.0× playback speed (practice mode; scores not submitted at non-1× speeds). |
| **Screen reader support** | All menu items, buttons, and settings labeled for NVDA (Windows) / VoiceOver (macOS) / Orca (Linux). Gameplay itself is not screen-reader accessible (inherent to the genre). |
| **Hit object customization** | Adjustable hit object size, approach rate override (practice), and color overrides per judgement type. |
| **Subtitle/caption support** | For storyboards with text, optional caption rendering. |

---

## 15. Friction minimization summary

**[PROPOSED]** The following table summarizes the friction-reduction
measures proposed across all screens:

| Screen | Friction point | Solution |
|---|---|---|
| Main menu | Too many clicks to play | `Enter` starts song select; recent strip for one-key resume |
| Song select | Slow scrolling through lists | Fuzzy search with operators; saved searches; random (`F2`) |
| Song select | Difficulty hunting | `Tab` to cycle, `1`–`9` to jump, recommended difficulty highlight |
| Song select | Mod menu navigation | Hotkeys for common mods; searchable mod panel; presets |
| Gameplay | Pause menu latency | Pause within one audio buffer; menu fades in 100 ms |
| Gameplay | Retry friction | Hold `R` for instant retry; `R` on results screen |
| Results | Unsippable animations | Any keypress dismisses; grade animation ≤ 200 ms |
| Results | Finding next map | `↑`/`↓` for adjacent difficulties; `Esc` back to same position in song select |
| Settings | Hunting for options | Search across all categories; logical grouping; tooltips |
| Global | Mouse dependency | Full keyboard navigation; command palette (`F1`) |
| Global | Waiting for transitions | All transitions ≤ 150 ms; no blocking loads during navigation |

---

## Open research questions

1. **Song select layout**: Does a carousel (3DCoverFlow-style) or a
   flat list reduce time-to-selection more? A/B testing needed.
2. **Search query language**: Is a structured query language (with
   operators) too complex for casual users? Should there be a "simple"
   mode that hides operators?
3. **Hit error display**: Does real-time hit error feedback during
   gameplay improve performance, or does it distract? (Some players
   report it helps; others find it stressful.)
4. **Accessibility vs. competitive integrity**: How should speed
   adjustments and aim assists be handled for leaderboard eligibility?
   (Proposed: separate leaderboards, clearly labeled.)
5. **Command palette adoption**: Will users discover and adopt the
   command palette, or is it a power-user feature that adds complexity
   without benefit for most players?
