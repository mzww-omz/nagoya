# Player slots

Sixteen slots are addressed by zero-based index. Status values are open 1, locked 2, not-ready 4, ready 8, no-map 16, playing 32, complete 64 and quit 128. Only the five occupied statuses from 4 through 64 carry user IDs in the snapshot. Team values are neutral 0, blue 1, red 2.

A member requests a move with 38 and an i32 destination. Require an open destination within 0–15. Move the occupant, status, team and mods, reset the source and publish the new room state. Invalid destinations produce no transition. Empty 39 sets ready, 55 sets not-ready, 54 sets no-map and 59 returns to not-ready. These changes publish room-only snapshots.

Host-only 40 toggles a target identified by i32 slot index. The reference rejects attempts to lock the host’s own slot. Locking an occupied slot changes the serialized status but leaves the occupant object in place in the handler. Client departure timing and recovery are unresolved. For Nagoya, test the departing player, host and third-party views before choosing an eviction sequence.

Under FreeMod, 51 selects per-slot mods excluding speed-changing bits. Only the host may change room-wide speed bits. Outside FreeMod the host selects the whole room mask. Capture snapshots before and after toggling FreeMod to verify how individual choices appear.

Community evidence only. osuAkatsuki/bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba, app/objects/match.py (SlotStatus, MatchTeams, Slot.copy_from), app/api/domains/cho.py (MatchChangeSlot, MatchReady, MatchLock, MatchChangeMods, MatchHasBeatmap), app/packets.py (write_match).
