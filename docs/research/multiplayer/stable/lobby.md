# Lobby discovery

An authenticated session sends 30 (empty) to enter the lobby. LobbyJoin sets its lobby flag and queues 27 with one match per existing room. An empty list produces no room packets. There is no count or end marker in this handler. LobbyPart handles 29 (empty) by clearing the flag. Channel membership is a separate operation. Player.join_channel checks the lobby flag before admitting a session to #lobby.

For ongoing changes Match.enqueue_state queues 26 for the room, followed by 26 for #lobby subscribers if lobby publication is enabled. Player.join_match calls this on creation as well as admission. Thus a subscriber can first learn about a new room through 26. On last departure Player.leave_match queues 28 with the room ID to #lobby. A proposed client-side model would upsert by ID on 26/27 and delete on 28. The Stable client's own duplicate-handling behavior needs observation.

**Nagoya password boundary.** Use the concealed form for both lobby paths. Test initial enumeration and subsequent updates with a passworded synthetic room. Assert the concealed marker and absence of the secret from every lobby frame.

Evidence: app/api/domains/cho.py LobbyJoin and LobbyPart, app/objects/player.py Player.join_channel, join_match and leave_match, app/objects/match.py Match.enqueue_state, app/packets.py new_match, update_match and write_match.
