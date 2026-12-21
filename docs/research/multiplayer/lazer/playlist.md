# Playlist operations and queue semantics

Pinned sources: `ppy/osu-server-spectator @ 69129dd`
`Hubs/Multiplayer/ServerMultiplayerRoom.cs` (`AddPlaylistItem`,
`EditPlaylistItem`, `RemovePlaylistItem`, `HandlePlaylistItemChanged`),
`Standard/StandardMatchController.cs` (`AddPlaylistItem`,
`EditPlaylistItem`, `RemovePlaylistItem`, `HandleGameplayCompleted`,
`updateCurrentItem`, `updatePlaylistOrder`, limits),
`Extensions/MultiplayerPlaylistItemExtensions.cs`,
`Database/DatabaseAccess.cs`; `ppy/osu @ 88a1332`
`Online/Rooms/MultiplayerPlaylistItem.cs`, `Rooms/PlaylistItem.cs`,
`Screens/OnlinePlay/Multiplayer/Match/Playlist/*`,
`Screens/OnlinePlay/Multiplayer/MultiplayerMatchSubScreen.cs`;
`ppy/osu-web @ 110e9d0` `Models/Multiplayer/Room.php`,
`Models/Multiplayer/PlaylistItem.php`,
`Http/Controllers/Multiplayer/Rooms/Playlist/ScoresController.php`,
`Transformers/Multiplayer/PlaylistItemTransformer.php`.

Labels: **S** source-confirmed, **L** lab-observed, **I** inferred,
**U** unknown.

## 1. Two playlist contexts

| Context | Storage/API | Mutations | Score tokens |
|---|---|---|---|
| Playlist room (`MatchType.Playlists`) | REST `rooms` + `playlist` JSON; playlist items have `max_attempts` | Created whole with room via `POST /rooms`; no live playlist edit REST route exists in the pinned API (only read via show/events and scores); room close via DELETE | REST per-item token/submit (§2.11-2.12 of `rest-api.md`) |
| Realtime multiplayer (`HeadToHead`, `TeamVersus`, `Matchmaking`, `RankedPlay`) | DB rows loaded into `ServerMultiplayerRoom`, live-mutated over SignalR `/multiplayer` hub | `AddPlaylistItem`, `EditPlaylistItem`, `RemovePlaylistItem` hub methods; automatic queue reordering/advance | Same REST token/submit endpoints for the room/playlist item |

The hub `MultiplayerPlaylistItem` model does **not** carry the
REST-only `max_attempts` field (it exists on `PlaylistItem` /
`multiplayer_playlist_items` for playlist rooms). For realtime rooms the
hub model's `StarRating`, `BeatmapChecksum`, `OwnerID`, `ID` are
server-populated; clients must not rely on echoing input fields [S].

## 2. Playlist item model and validation

### 2.1 Realtime hub model (`MultiplayerPlaylistItem`)

Fields in `messagepack-schema.md` §2.4: `ID`, `OwnerID`, `BeatmapID`,
`BeatmapChecksum`, `RulesetID`, `RequiredMods`, `AllowedMods`, `Expired`,
`PlaylistOrder`, `PlayedAt`, `StarRating`, `Freestyle` [S:
`MultiplayerPlaylistItem.cs`].

Server validation on **Add** and **Edit** (`StandardMatchController`,
`MultiplayerPlaylistItemExtensions`) [S]:

1. Non-null item (`ArgumentNullException` before hub operation).
2. `Freestyle && AllowedMods.Any()` → `InvalidStateException("Cannot
   enqueue freestyle item with mods.")` (add) / `"Cannot enqueue
   freestyle item with mods."` (edit message differs slightly:
   `"Cannot enqueue freestyle item with mods."` in both source locations
   actually Add and Edit same string; verify text exact: Add lines 330,
   Edit lines 361 `"Cannot enqueue freestyle item with mods."`).
3. Load beatmap by `item.BeatmapID` from DB (`GetBeatmapAsync`):
   - missing → `"Attempted to add a beatmap which does not exist
     online."`;
   - `item.BeatmapChecksum != beatmap.checksum` (ordinal/exact) →
     `"Attempted to add a beatmap which has been modified."`;
   - `item.RulesetID < 0 || > MAX_LEGACY_RULESET_ID` →
     `"Attempted to select an unsupported ruleset."`;
   - if `beatmap.playmode != 0` and `item.RulesetID != beatmap.playmode`
     → `"Attempted to select an invalid beatmap and ruleset
     combination."`.
4. `item.EnsureModsValid()` (extension method):
   - uppercases every acronym in required/allowed mods (Postel's law;
     error messages show uppercase);
   - validates required and allowed mods individually against the
     ruleset via `ModUtils.InstantiateValidModsForRuleset`; invalid mod
     → `"Invalid mods were selected for specified ruleset:
     <acronyms>"` (the extension reports invalid acronym list);
   - required mods mutually compatible; valid required mods for
     multiplayer (freestyle flag); valid allowed/free mods for
     multiplayer; every allowed mod compatible with required mods
     combined; **allowed mods cannot have custom settings**
     (`!allowedMod.UsesDefaultConfiguration` → `"Cannot specify mod
     settings on free mods"`).
5. Ownership/rating/order:
   - `OwnerID = calling user id` (both Add and Edit reset owner to
     caller? Edit sets item.OwnerID = user.UserID after ownership check
     on existing item; so edits transfer ownership implicitly to editor
     — preserve behavior [S]).
   - `StarRating = beatmap.difficultyrating`.
   - Add: `PlaylistOrder` initially `ushort.MaxValue` in memory, `ID`
     assigned by DB insertion, `Expired=false`, `PlayedAt=null`.

### 2.2 REST playlist item (`PlaylistItem` JSON)

Client `PlaylistItem.cs` JSON properties:

- `id`, `owner_id`, `ruleset_id`, `expired`, `playlist_order`
  (uint16?), `played_at` (DateTimeOffset?), `allowed_mods`, `required_mods`,
  `freestyle`, `beatmap_id` (write), `beatmap` (read; `APIBeatmap`).
- Serialization quirk: `ShouldSerializeID() => false` and
  `ShouldSerializeapiBeatmap() => false`; client sends `beatmap_id` and
  never sends `id` or nested `beatmap`; server responses include `beatmap`
  and `id`.

REST validation from `PlaylistItem::fromJsonParams` / `assertValid` and
`Room::startGame` [S]:

- `beatmap_id`, `ruleset_id` required (int).
- `freestyle` default false; `max_attempts` optional, 1..config limit.
- `allowed_mods`, `required_mods` parsed by osu-web mods helper:
  valid for ruleset/multiplayer/freestyle; freestyle requires
  `allowed_mods` empty; no same acronym in both lists; valid exclusivity.
- Beatmap existence check (`Beatmap::whereIn`), error
  `"beatmaps not found: <comma-separated ids>"`.
- Ruleset convertibility check (`Beatmap::canBeConvertedTo`).
- Room creation playlist limits: playlists require ≥1 item and ≤config
  `max_items_in_playlist`; realtime standard requires exactly 1 item;
  matchmaking/ranked-play generated server-side ignores these REST
  constraints and may seed multiple/fake items (see §6).

## 3. Add / edit / remove semantics (realtime)

### 3.1 Add (`MultiplayerHub.AddPlaylistItem` → `ServerMultiplayerRoom.AddPlaylistItem` → controller) [S]

Preconditions:

- Caller must be in a room (`NotJoinedRoomException` if no room); user
  must be in `room.Users` else `InvalidStateException("User is not in
  the room.")`.
- `QueueMode.HostOnly`: only host or referee may add; otherwise
  `NotHostException`. Other queue modes any player.
- Per-owner active item limit:
  - host or referee: `HOST_PLAYLIST_LIMIT = 50`;
  - other users: `GUEST_PLAYLIST_LIMIT = 3`;
  - counts `OwnerID == user && !Expired`; exceeding throws
    `InvalidStateException("Can't enqueue more than N items at once.")`.
  (Ownership is the caller; edited owner reset to editor can alter
  counts.)
- Validation §2.1.
- Queue mode does not preclude adding by guests in `AllPlayers*`; in
  `HostOnly` guests get `NotHostException`.

State effects/order [S]:

1. Insert DB row (`AddPlaylistItemAsync`) with initial `PlaylistOrder=0`
   and other fields; new item ID assigned by DB (implementation uses
   `SELECT max(id)` after insert).
2. Append to `room.Playlist` in memory.
3. `PostPlaylistItemAddedAsync(roomId, item)` → `PlaylistItemAdded(item)`
   room group + referee `PlaylistItemAdded`.
4. If room State `Open`: `updatePlaylistOrder(db)` recomputes ordering
   per queue mode; for any item whose `PlaylistOrder` changes, updates DB
   and calls `room.HandlePlaylistItemChanged(item, false)` (ensures only
   if current; emits style/unready/countdown stop if current, then
   `PlaylistItemChanged(item)`).
5. If room State `Open`: `updateCurrentItem()` selects current item;
   if current item ID changes (e.g. first item or earlier queue order),
   updates `Settings.PlaylistItemId` and calls
   `room.HandleSettingsChanged(true)` → all-users style validation,
   unready all + reset beatmap availability to `Unknown`
   (emits `UserBeatmapAvailabilityChanged` for each changed user,
   `UserStateChanged(Idle)` for ready users, `CountdownStopped` for
   `MatchStartCountdown`), then `SettingsChanged(Settings)`.
   Note `MultiplayerHub.AddPlaylistItem` calls
   `UpdateRoomStateIfRequired` after controller: under Open with
   auto-start + ready users? all unready so no auto countdown; under
   non-Open controller still accepts add? In `StandardMatchController.Add`,
   addItem only updates order when Open, and updateCurrentItem only if
   Open; add during `WaitingForLoad`/`Playing` is accepted into queue
   but no reorder until later. `UpdateRoomStateIfRequired` may react
   to current room state.
6. If state not Open, item remains with initial order maybe
   `ushort.MaxValue` until next reorder at completion/open transition
   [S].

### 3.2 Edit (`MultiplayerHub.EditPlaylistItem` → `ServerMultiplayerRoom.EditPlaylistItem`) [S]

Preconditions/validation:

- Caller in room; item validation §2.1.
- Existing item must exist by `item.ID`; else `"Attempted to change an
  item that doesn't exist."`.
- If existing item is the current item (`ReferenceEquals(existingItem,
  CurrentItem)`): room State must be `Open`, else `"The current item in
  the room cannot be edited when currently being played."`.
- Ownership: existing item owner == caller or caller host/referee; else
  `"Attempted to change an item which is not owned by the user."`.
- Existing item must not be expired: else `"Attempted to change an item
  which has already been played."`.
- `PlaylistOrder` of incoming ignored/preserved from existing item.
- New item `OwnerID` set to caller, `StarRating` refreshed; `Expired`? DB
  update `multiplayer_playlist_item` persists beatmap_id, ruleset_id,
  mods, freestyle, order, updated_at — **not** `expired`/`played_at`
  (those change only via mark-played/insert). Incoming `Expired`/`PlayedAt`
  not persisted by UpdatePlaylistItemAsync; in-memory item replacement
  takes input object values for expired/played_at? The DB model
  `multiplayer_playlist_item(roomId,item)` copies `expired` and
  `played_at` from input but UpdatePlaylistItemAsync SQL only updates
  beatmap_id,ruleset_id,required_mods,allowed_mods,freestyle,
  playlist_order,updated_at. Room replaces list entry with the incoming
  item object, so memory may differ from DB if client lied about
  expired/played_at [S]; document as source quirk. Clients shouldn't set
  them; Nagoya should reject mutation of server-owned fields.

Effects/order:

1. DB update; replace list entry at existing index.
2. `room.HandlePlaylistItemChanged(item, existingItem.BeatmapChecksum !=
   item.BeatmapChecksum)`:
   - if item is current (`item.ID == Settings.PlaylistItemId`):
     `ensureAllUsersValidStyle()` (may emit `UserStyleChanged`/
     `UserModsChanged` per user), then `unreadyAllUsers(beatmapChanged)`:
     every `Ready` user → `Idle` (`UserStateChanged`), if beatmap checksum
     changed reset every user's `BeatmapAvailability` to `Unknown`
     (`UserBeatmapAvailabilityChanged`), and stop all
     `MatchStartCountdown` (`CountdownStopped`);
   - `PostPlaylistItemChangedAsync(roomId, item)` →
     `PlaylistItemChanged(item)` room group + referee event.
3. `MultiplayerHub.EditPlaylistItem` does not call
   `UpdateRoomStateIfRequired` after (no auto start after unready);
   subsequent user ready/countdown triggers handle it.

### 3.3 Remove (`MultiplayerHub.RemovePlaylistItem` → `ServerMultiplayerRoom.RemovePlaylistItem`) [S]

Preconditions/validation:

- Caller in room; item found by ID else `"Item does not exist in the
  room."`.
- If removing current item:
  - only one non-expired upcoming item remains (`UpcomingItems.Count()
    == 1`) → `"The only item in the room cannot be removed."`;
  - room State must be `Open` else `"The current item in the room cannot
    be removed when currently being played."`.
- Ownership: existing item owner == caller or caller host/referee; else
  `"Attempted to remove an item which is not owned by the user."`.
- Expired item → `"Attempted to remove an item which has already been
  played."`.
- Any score token exists for playlist item (`AnyScoreTokenExistsFor`) →
  `"Attempted to remove an item which has already been played."`
  (protects play history/score tokens).
- Does not check `HostOnly` queue mode ownership; any owner can remove own
  item in all modes; guest cannot remove others.

Effects/order:

1. DB delete row; remove from in-memory list.
2. Recompute current index: `currentPlaylistItemIndex =
   room.Playlist.IndexOf(UpcomingItems.First())`.
3. If State Open: `updatePlaylistOrder(db)` (DB updates + per-item
   `PlaylistItemChanged` for changed order).
4. If State Open: `updateCurrentItem()` (may change
   `Settings.PlaylistItemId` and trigger `HandleSettingsChanged(true)` as
   in Add; result emits style/unready/settings events).
5. **After** settings update: `PostPlaylistItemRemovedAsync(roomId,
   playlistItemId)` → `PlaylistItemRemoved(id)` room group + referee
   event. Comment in source explicitly requires removal broadcast after
   settings change so clients' `PlaylistItemId` always valid.
6. `MultiplayerHub.RemovePlaylistItem` calls `UpdateRoomStateIfRequired`
   after controller.

### 3.4 Playlist update broadcast helper caveat [S]

`MultiplayerEventDispatcher.PostPlaylistItemChangedAsync` always sends
`PlaylistItemChanged(item)`; `ServerMultiplayerRoom.HandlePlaylistItemChanged`
is the recomposition wrapper that conditionally validates style/unreadies
when item is current. Static callers that only want a notification (e.g.
order updates) use `eventDispatcher` directly without unreadying if item
isn't current, or `HandlePlaylistItemChanged(item,false)` does conditional
style/unready if current. Be careful in implementation: every
`PlaylistItemChanged` does not mean current item changed; compare IDs.

## 4. Queue modes and ordering

Server state: each `StandardMatchController` tracks `queueMode` initialized
from `room.Settings.QueueMode`; `room.Playlist` list preserves insertion
order in memory; `PlaylistOrder` is a `ushort` used for active items
(lower values played first); expired item order is undefined [S].

`updatePlaylistOrder(db)` (only room State Open; throws internal if not
Open) [S]:

| QueueMode | Algorithm |
|---|---|
| `HostOnly` (0) and `AllPlayers` (1) | Active items (`!Expired`) sorted by `ID` ascending (creation order), then assigned `PlaylistOrder = 0..n-1`; DB updated and `HandlePlaylistItemChanged(item,false)` emitted for each item whose order changed. |
| `AllPlayersRoundRobin` (2) | Group active items by `OwnerID` in order of each item's `ID`; use `EnumerableExtensions.Interleave` over per-user groups after ordering each group. First interleaved set: preserve each user's items by `PlaylistOrder` then `ID`; record `firstSetOrderByUserId` mapping owner → index in first set. Subsequent interleaved sets: order each user's items by the owner's index in first set (not by item order within? source adds range sorted by firstSetOrderByUserId per owner, so within a user's later group order is original group order by ID because group enumerated by item ID; across owners order determined by first set order). Assign `PlaylistOrder=0..n-1`; DB + change events. |

- `AllPlayersRoundRobin` interleave semantics: for users A,B,C with A
  items A1..A4, B B1..B2, C C1..C3, output groups `[A1,B1,C1]`,
  `[A2,B2,C2]`, `[A3,C3]`, `[A4]` (test in
  `EnumerableExtensionsTest` documents this) — within each group order
  follows first-set user order (A,B,C). [S]
- Queue mode change (`HandleSettingsChanged`):
  - if `queueMode` changed to `HostOnly` and all playlist items are
    expired, adds a clone of current item via `addItem` (DB insert,
    `PlaylistItemAdded`, then order update) before reordering;
  - if room State Open: updates playlist order + current item after
    order (can trigger settings changed/style/unready events).
- `PlaylistOrder` uses ushort, max 65535; limits per owner
  (50 host/referee, 3 guests active) keep total bounded but guest count
  can be up to 16*3+50; order recomputation assumes fits ushort [S/I].

### 4.1 Current item selection (`updateCurrentItem`) [S]

- Requires room State Open (internal exception otherwise).
- `UpcomingItems = Playlist.Where(!Expired).OrderBy(PlaylistOrder)`.
- Selects `UpcomingItems.FirstOrDefault() ?? Playlist.OrderByDescending(
  PlayedAt).First()` (next unplayed item; if all expired, most recently
  played historical item).
- Sets `currentPlaylistItemIndex` to selected item's index.
- `lastItemID = Settings.PlaylistItemId`; sets
  `Settings.PlaylistItemId = nextItem.ID`; if changed calls
  `room.HandleSettingsChanged(true)` (validates styles, unready users,
  resets availability, stops countdown, broadcasts `SettingsChanged`).
- `StandardMatchController.CurrentItem => Playlist[currentPlaylistItemIndex]`.

Client-side display helpers (`PlaylistExtensions` / client
`MultiplayerRoomExtensions`): `GetHistoricalItems` = expired ordered by
`PlayedAt`; `GetUpcomingItems` = non-expired ordered by `PlaylistOrder`;
`GetCurrentItem` = last historical if all expired else first upcoming
(or null empty). Used by UI only; server is authoritative via
`Settings.PlaylistItemId`.

### 4.2 Advancing after gameplay (`HandleGameplayCompleted`) [S]

`StandardMatchController.HandleGameplayCompleted`:

1. DB `MarkPlaylistItemAsPlayedAsync(roomId, currentItem.ID)` sets
   `expired=1, played_at=now`; re-reads the row into room playlist entry
   (with DB expired/played_at).
2. `room.HandlePlaylistItemChanged(CurrentItem, true)`:
   because the item ID equals `Settings.PlaylistItemId` (still current
   during call), validates styles/resets, unready all, resets availability
   (beatmapChanged true), stops match countdown, then broadcasts
   `PlaylistItemChanged(expired item)`. Note settings still point to
   expired item for this broadcast.
3. `updatePlaylistOrder(db)` (only active items reordered; expired item
   untouched).
4. In `HostOnly` mode, if all playlist items are expired after advance,
   `addItem(db, CurrentItem.Clone())` creates a duplicate of the just
   expired item (new ID, `Expired=false`) appended and `PlaylistItemAdded`
   broadcast; this is kept only for host-only mode. (Clone copies
   owner/mods/beatmap/checksum/ruleset/freestyle, then addItem resets
   order/expired/playedAt, DB insert.)
5. `updateCurrentItem()` switches `Settings.PlaylistItemId` to next
   active item (or the duplicate/historical last) and if changed triggers
   `HandleSettingsChanged(true)` (style/unready/availability reset/
   `SettingsChanged`). So post-completion ordering includes
   `PlaylistItemChanged(current expired)` → order `PlaylistItemChanged`s →
   `PlaylistItemAdded(duplicate)` (host-only all-expired) → style/mod
   events → `UserStateChanged(Idle)`/availability/`CountdownStopped` →
   `SettingsChanged` for new current item.

## 5. Playlist-specific permissions and REST/score token rules

- Hub add/edit/remove permissions and validations are above. Hub
  `MultiplayerRoom.CanAddPlaylistItems(user)` client-side helper allows
  host/referee or non-`HostOnly` queue mode; server enforces queue mode
  only for Add, not Edit/Remove beyond ownership; `Add` owner limit and
  host-only check are server-side. Clients should not rely on owner limits
  alone.
- REST playlist rooms: no live edit endpoint; creation validation in
  `Room::startGame` / `PlaylistItem::assertValid` (§2.2). Score token
  rules (`Room::startPlay` / `assertValidStartPlay`) [S]:
  - room not ended;
  - freestyle item allows choosing any beatmap from the same beatmapset
    as the playlist item beatmap (and ruleset must be valid for that
    beatmap via ScoreToken `assertValid`; non-freestyle exact
    `beatmap_id` + `ruleset_id` match playlist item);
  - `beatmap_hash` must equal beatmap checksum, `ruleset_id` valid and
    beatmap convertible (`ScoreToken::assertValid`);
  - room-level `max_attempts` (if set; attempts tracked in
    `multiplayer_rooms_high`) and playlist-item-level `max_attempts`
    (if set; attempts tracked in `multiplayer_scores_high`) must not be
    reached;
  - item not expired and `played_at` null;
  - playlist item still passes `assertValid` (ruleset/mod/max attempts)
    to defend against external DB changes.
- Score submission (`ScoreLink::complete` / `Score::assertCompleted`):
  required mods all present; if not freestyle, submitted mods must be
  subset of required ∪ allowed (ignoring mods always valid for
  submission); required/allowed checks; stats/score/rank rules as in
  `rest-api.md` §2.12.
- Valid submission creates score link; updates `UserScoreAggregate`
  (attempts/completed/accuracy/total_score per room) and
  `PlaylistItemUserHighScore` (per user+item best score with `passed`/
  `total_score`/`score_id`/`accuracy`; non-passing scores ignored for
  playlist rooms: `updateWithScoreLink` rejects failed if room not
  realtime; for realtime rooms failed accepted into high-score aggregate
  but ranking scopes use passing >0) [S:
  `PlaylistItemUserHighScore.updateWithScoreLink`].
- Highest score determination: `total_score` strictly higher replaces
  row; ties do not replace existing; ranking order `total_score DESC,
  score_id ASC` (`forRanking`), single-user high score per item; playlist
  room aggregate ranks users by `total_score` via
  `UserScoreAggregate`/`PlaylistItemUserHighScore`.
- For realtime rooms, `PlaylistItemUserHighScore` is still updated via
  score link complete; playlist item owner and item remain in DB until
  room disband; completed scores list available through REST score index
  and event playlist item `scores`.

## 6. Special playlist behavior per match type [S]

- **HeadToHead:** standard controller; slots optional if
  `MaxParticipants` set; current item initial selected by order after
  DB load; playlist operations as above.
- **TeamVersus:** standard controller plus team state; same playlist
  logic.
- **Matchmaking:** controller overrides `AddPlaylistItem`,
  `EditPlaylistItem`, `RemovePlaylistItem` as no-ops (client hub calls
  succeed but do nothing) and `HandleGameplayCompleted` differs: marks
  current item played, broadcasts changed, collects all scores from DB
  including missing-score dummies, records placement points via
  `MatchmakingRoomState.RecordScores` (points by placement, ties share
  next placement), then ResultsDisplaying stage; does not use
  StandardMatchController queue/host-only duplication. On initialise,
  `MatchmakingMatchController.Initialise(pool, users, beatmapSelector,
  ...)` adds pool beatmaps as playlist items (owner likely BanchoBot?
  `ToPlaylistItem` owners default?), sets `Settings.PlaylistItemId` to
  random initial item; `GameplayItem` chosen by picks/random. Non-solo
  picks constraints.
- **RankedPlay:** controller overrides playlist add/edit/remove no-ops;
  creates a dummy playlist item (ID 0, default fields) so `CurrentItem`
  non-null; deck/cards map to beatmap effects. On `ActivateCard`, adds
  effect as new playlist item with `AddPlaylistItemAsync`, appends and
  broadcasts `PlaylistItemAdded`; sets `Settings.PlaylistItemId =
  effect.ID`, calls `HandleSettingsChanged(true)`; removes dummy item ID
  0 and broadcasts `PlaylistItemRemoved(0)` if dummy was previous current
  (lastPlaylistItem == 0); gameplay/RESULTS stages read scores for
  `Settings.PlaylistItemId` and completed card items stay in DB. Card
  removal does not remove effect playlist item from history.

## 7. Client playlist UI request behavior [S]

- `MultiplayerQueueList` sends `RemovePlaylistItem(item.ID)`.
- Playlist add/edit through `MultiplayerPlaylistDisplay`/settings
  construct `MultiplayerPlaylistItem` copies:
  `StarRating`, `BeatmapChecksum`, etc from local beatmap; server
  re-validates and overrides owner/star/order.
- Host-only mode: `MultiplayerMatchSubScreen` hides add controls for
  non-host/referee based `CanAddPlaylistItems`; client obtains updated
  playlist from `PlaylistItemAdded/Removed/Changed` events and snapshot.
- `PlaylistItemChanged` updates both local hub room playlist and API room
  playlist at matching ID; assumes item exists (client throws if local
  missing) — event loss breaks client UI; reconnect requires rejoin/
  snapshot (see `reconnect.md`).

## 8. Compatibility limitations

- No playlist edit REST for playlist rooms in pinned API.
- Realtime playlist state persists partly in DB (`multiplayer_playlist_items`
  rows, expired/played_at/order) but in-memory sorting/controller state
  and match-specific limits are process-local; restart loses transient
  state. An independent server should persist authoritative playlist
  state durably and expose same wire behavior.
- Upstream `EditPlaylistItem` DB SQL does not update `expired`/`played_at`
  while in-memory replacement takes client values; do not copy this
  permissiveness; reject client attempts to toggle server-owned
  fields (documented divergence suggestion in `open-questions.md`).
- `StarRating` derived from DB `osu_beatmaps.difficultyrating`; in an
  independent server update from its beatmap provider at add/edit.
- Exact test fixtures for ordering (e.g. round-robin with 3 users)
  should be generated in Nagoya tests without copying upstream unit
  tests; spec algorithm above is sufficient.
