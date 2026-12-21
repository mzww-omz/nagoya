# Host transfer and election

In MatchTransferHost the current host sends 70 carrying a signed 32-bit slot index. Check the authenticated sender's room and host role, range 0–15, and occupancy. An invalid target or unauthorized sender causes no transition. On success set host ID to the occupant's user ID, enqueue empty 50 to that user, then publish 26. The host can therefore occupy any slot.

On departure Player.leave_match resets the departing slot before scanning slots in ascending order. If the host left and another player remains, the first occupied slot wins. It receives 50 before the updated room snapshot. Last departure instead cancels pending start and alert timers, removes the room and publishes 28 to lobby subscribers. No election follows. Player.logout invokes the same departure path.

Nagoya should serialize election with competing transfers and joins. A queued host command must recheck authority at execution. Verify the user ID in 26 and the recipient of 50 against a three-member fixture where the lowest occupied slot differs from the longest-tenured member.

Evidence: app/api/domains/cho.py MatchTransferHost; app/objects/player.py Player.leave_match and logout; app/objects/match.py Match.enqueue_state.
