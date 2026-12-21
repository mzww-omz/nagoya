# Round state transitions

| Trigger | Reference transition | Ordered emissions |
|---|---|---|
| Host sends 44 | Every occupied slot except no-map becomes playing, including not-ready. Set in-progress. | 46 to room excluding no-map users, then 26 to room and lobby with audience-specific password encoding. |
| Participant sends 52 | Mark sender loaded. Test only playing slots for outstanding loads. | 53 to room when none remain. |
| Participant sends 56 | Announce failure without changing slot status. | 57 with slot index. |
| Participant sends 49 | Mark complete. Wait while any slot is playing. When none remain, change completed slots to not-ready, reset load flags and clear in-progress. | 58 excluding room members who did not complete, then 26 to room and lobby. |

The host check applies to the start command. The reference does not enforce a ready quorum there. Its timed start command lives in chat command handling. No distinct countdown wire event or client timer behavior has been established here. For Nagoya, bind transient flags and barrier decisions to one round and re-evaluate on departure. Verify duplicate notifications and mid-load departure with two clients.

Community evidence only. osuAkatsuki/bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba, app/objects/match.py (Match.start, Match.enqueue_state), app/api/domains/cho.py (MatchStart, MatchLoadComplete, MatchFailed, MatchComplete), app/commands.py (mp_start).
