# Room lifecycle and admission

| Request | Community server behavior in order |
|---|---|
| Create (31) | Parse match. Check claimed host against session and bound name. Reject restricted/silenced users with 37 and a notification. Allocate free room ID and instanced chat. Admit creator to slot 0. |
| Join (32) | Resolve room by i32 ID. Check membership, password, spectator conflict and free slot. Choose first open slot in array order. Join room channel, leave #lobby channel if joined, assign not-ready and red for team modes, send 36 to entrant, publish 26. |
| Invite (87) | Member names an online target by user ID. Target receives 88 containing a chat message whose room link carries room ID and password. Admission still runs through 32. Avoid recording invitation text or links. |
| Change password (90) | Full match input. Validate claimed host and authenticated host. Apply password field and publish state. Writer 91 exists, but the reference handler uses state updates. |
| Leave (33) | Reset slot, leave room channel, elect successor or dispose room, clear departing session's room association. |

An unknown room, incorrect password, occupied membership or full room can yield 37. Invalid create metadata can receive no reply. Failed channel admission in Player.join_match returns early without a dedicated failure frame. The reference contains staff and server-specific policy exceptions. Nagoya should enforce its own access policy, bounds-check IDs before lookup, and commit room allocation and first admission together so a failed admission cannot leave an orphan.

Evidence: app/api/domains/cho.py validate_match_data, MatchCreate, MatchJoin, MatchInvite, MatchChangePassword, MatchPart; app/objects/player.py Player.join_match and leave_match; app/objects/match.py Match.get_free and url; app/packets.py match_invite.
