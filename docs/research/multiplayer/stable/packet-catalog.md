# Multiplayer packet catalog

All rows use the seven-byte Bancho header and [primitive encodings](../../../protocol/bancho.md). “Match” denotes the [snapshot](match-payload.md). An em dash indicates an empty body. Numeric response IDs follow causal order when joined by “then”. The sequences describe the pinned community server. Actual Stable evidence covers C30, C31 and C29 plus accompanying traffic in the [trace](actual-client-observations.md). Other multiplayer rows remain NOT TESTED with Stable. Room actions require an authenticated participant unless a narrower role is listed. Ignore stale room actions and validate all indices before mutation as Nagoya implementation requirements.

Evidence for client rows is osuAkatsuki/bancho.py at f10c03a3969c1b48a0cf9a423384653633c52fba, app/api/domains/cho.py, handler symbol in each row. Server rows cite app/packets.py, ServerPackets and its matching packet writer at the same revision. Directions below distinguish IDs from opposite-direction replies.

## Client to server

| ID | Handler | Ordered body | State and reference effect |
|---|---|---|---|
|16|StartSpectating|i32 user ID|Online target. Establish spectator membership, notify host and peers.|
|17|StopSpectating|—|Leave current spectating session.|
|18|SpectateFrames|replay bundle|Spectated host sends stream to watchers as 15.|
|21|CantSpectate|—|Watcher reports inability, 22 identifies watcher.|
|29|LobbyPart|—|Clear lobby subscription.|
|30|LobbyJoin|—|Subscribe and receive 27 for each existing room.|
|31|MatchCreate|Match|Eligible creator supplies own host ID. Allocate and join.|
|32|MatchJoin|i32 room ID, password string|Existing available room, correct password. 36 on acceptance, 37 on denial.|
|33|MatchPart|—|Remove member, refresh room or dispose when empty.|
|38|MatchChangeSlot|i32 slot|Open target 0–15. Move occupant, send 26.|
|39|MatchReady|—|Member becomes ready, 26.|
|40|MatchLock|i32 slot|Host toggles target lock, ignores own occupied slot, 26. Occupied eviction requires verification.|
|41|MatchChangeSettings|Match|Host changes settings, 26.|
|44|MatchStart|—|Host starts round, 46 for participants, 26 for room state.|
|47|MatchScoreUpdate|score frame|Member submits frame, server sets sender slot and relays 48.|
|49|MatchComplete|—|Mark complete. Last playing slot finishing triggers 58 then 26.|
|51|MatchChangeMods|i32 mods|Host controls shared mods. FreeMod allows personal mods. Send 26.|
|52|MatchLoadComplete|—|Mark loaded. When all playing slots loaded, send 53.|
|54|MatchNoBeatmap|—|Member lacks map, 26.|
|55|MatchNotReady|—|Member becomes unready, 26.|
|56|MatchFailed|—|Relay 57 with reporting member's slot.|
|59|MatchHasBeatmap|—|Restore unready status, 26.|
|60|MatchSkipRequest|—|81 for individual vote then 61 if all playing slots voted.|
|70|MatchTransferHost|i32 slot|Host selects occupied target, 50 to new host then 26.|
|77|MatchChangeTeam|—|Member switches team, 26.|
|87|MatchInvite|i32 target user|Room member, target online. Deliver 88.|
|90|MatchChangePassword|Match|Host supplies new password through snapshot. Send 26.|
|93|TourneyMatchInfoRequest|i32 room ID|Tournament observer requests room snapshot.|
|108/109|TourneyMatchJoinChannel / TourneyMatchLeaveChannel|i32 room ID|Tournament observer joins/leaves room channel.|

## Server to client

| ID | Packet | Ordered body | Recipient and trigger |
|---|---|---|---|
|13/14|SPECTATOR_JOINED / LEFT|i32 user ID|Host, watcher arrival/departure.|
|15|SPECTATE_FRAMES|replay bundle|Watchers, after 18.|
|22|SPECTATOR_CANT_SPECTATE|i32 user ID|Spectator group, after 21.|
|26|UPDATE_MATCH|Match|Existing room changed. Lobby receives password-masked projection when included.|
|27|NEW_MATCH|Match|Lobby subscriber, room advertised.|
|28|DISPOSE_MATCH|i32 room ID|Lobby subscriber, room removed.|
|36/37|MATCH_JOIN_SUCCESS / FAIL|Match / —|Requester, accepted / denied.|
|42/43|FELLOW_SPECTATOR_JOINED / LEFT|i32 user ID|Other watcher membership changed.|
|45|ALL_PLAYERS_LOADED|unestablished|Enum only. Use of 45 in place of 53 lacks evidence.|
|46|MATCH_START|Match|Round participant at start.|
|48|MATCH_SCORE_UPDATE|score frame|Room recipient, after 47.|
|50|MATCH_TRANSFER_HOST|—|New host, before updated state.|
|53|MATCH_ALL_PLAYERS_LOADED|—|Room members, loading barrier reached.|
|57|MATCH_PLAYER_FAILED|i32 slot|Room members, after 56.|
|58|MATCH_COMPLETE|—|Round participants, completion barrier reached.|
|61|MATCH_SKIP|—|Room members, skip barrier reached.|
|81|MATCH_PLAYER_SKIPPED|i32 user ID|Individual skip notification.|
|88|MATCH_INVITE|sender string, message string, target string, i32 sender ID|Invited user receives room link. Treat body as sensitive.|
|91|MATCH_CHANGE_PASSWORD|string|Writer exists. C90 handler emits snapshot update. Delivery trigger unresolved.|
|106|MATCH_ABORT|—|Abort notification. Actual recovery sequence unresolved.|

Score frame layout is i32 time, u8 slot, six u16 counts (300,100,50,geki,katu,miss), i32 total score, u16 max combo, u16 current combo, byte perfect, u8 HP, u8 tag, byte ScoreV2. Reader expects two more f64 values (combo and bonus portions) when ScoreV2 is true. Source symbols are SCOREFRAME_FMT and BanchoPacketReader.read_scoreframe. Reference MatchScoreUpdate forwards the body with the slot replaced.

Replay bundle fields in wire order are i32 extra (protocol 18+), u16 frame count, that many frames, u8 action, one score frame and u16 sequence. Each frame contains u8 button state, u8 legacy taiko field, f32 X, f32 Y and i32 time. The reference relays the original bundle bytes. Source symbols are BanchoPacketReader.read_replayframe_bundle and read_replayframe.

For C93, C108 and C109 the community implementation checks the room exists, ID is in 0–63, and requester has its donor privilege. These are service policy. C93 replies with password-masked S26. C108 also excludes players occupying the room. C109 requires a registered tournament observer. Failed checks yield no response in these handlers.
