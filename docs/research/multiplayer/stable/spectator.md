# Spectating a match participant

Client 16 names the watched player by i32 account ID. The reference resolves an online session and calls Player.add_spectator. Switching targets first detaches the old subscription. Repeating the same target has a separate re-announcement path for map acquisition. An unknown target produces no subscription. Empty 17 detaches. Servers use 13/14 for the watched player's membership notifications and 42/43 for fellow watchers, carrying i32 spectator IDs.

The watched player uploads replay bundles with 18. Server 15 relays the payload to that player's watchers. A room scoreboard subscription does not create this relationship. Empty 21 while watching causes 22 with the watcher's i32 user ID to reach the host and watchers in the ordinary visible-spectator case. Authorization and resource bounds should apply before allocating or forwarding frame bundles.

Test with a room participant, another player and a separate watcher. Record per-recipient packet IDs for subscription, map acquisition, gameplay, watch termination and target disconnect. Determine whether a watcher receives any room lifecycle packets solely through the watch relationship. No client-observed result is asserted here.

Community evidence only. osuAkatsuki/bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba, app/api/domains/cho.py (StartSpectating, StopSpectating, SpectateFrames, CantSpectate), app/objects/player.py (Player.add_spectator, Player.remove_spectator), app/packets.py (BanchoPacketReader.read_replayframe_bundle).
