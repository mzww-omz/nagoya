# Stable multiplayer lab procedure

Use the [macOS lab instructions](../../../../tools/client-lab/macos/README.md) to provision the isolated prefix, lab CA, two disposable accounts and original beatmap. Check services with `python3 tools/client-lab/macos/lab.py status`. Record the client revision, server commit, map checksum, client roles and proxy start offset. Verify both clients use only the lab destination. Use separate prefixes for simultaneous clients. A synthetic participant must be labeled in each observation.

1. Log in as A and open multiplayer. Record the lobby request and the list shown, including the empty-list case. Create an unlocked room. Have B enter the lobby afterward. Compare A's private snapshot and B's listing.
2. Repeat with a disposable password. Try one incorrect password followed by the correct one, and separately invite B. Record recipient, response order and password presence only. Keep invitation links, private payloads and raw captures local.
3. Move B, lock an empty slot, then an occupied slot. Repeat each privileged action as B. Change host, map, ruleset, teams, scoring mode, mods and FreeMod one at a time. Compare snapshots for A, B and a lobby observer after each action.
4. Test both map availability states, ready and unready. Attempt a countdown, cancel it, then start. Delay B's load and skip requests separately. Record exact ordering at each client including which recipients see score updates, failure, completion and results.
5. Repeat with A leaving before start, during loading and during play. Repeat by stopping only A's client. Poll with B until the server observes expiry. Reauthenticate A and check room membership. Remove the last participant and observe a fresh lobby enumeration.
6. Use a third account to spectate A while B plays. Compare spectator frames and match score messages by connection. Stop spectating and verify delivery ceases.

Record direction, packet ID, length, decoded non-sensitive fields, recipient role, relative timestamp, HTTP batch, UI effect and run ID per transition. Report missing packets only for a recorded interval. Preserve partial observations if the server lacks a handler. Verify synthetic fixtures separately. Never classify synthetic peer behavior as a Stable UI result.

## Reproducing the 2026-12-21 trace

Run from the repository root with the provisioned isolated lab. Back up the idle prefix and lab state before launch.

```sh
python3 tools/client-lab/macos/lab.py experiment --name multi-retry --login --duration-secs 15 --launch-timeout-secs 45 --attempts 3 --keep-running
```

Check the positive login reply. If username entry missed the field, verify the managed window and retry sign-in after the form settles. From the idle logo use P, P, M to open multiplayer. Select New Game, keep the eight-player default and submit Start Game. Observe for 20 seconds, cancel and return to menu. Read the live proxy log for interactions after the harness has finalized the experiment. Filter HTTP response records by time and extract only IDs and lengths from bancho_client_packets and bancho_server_packets. The request records duplicate the client side of each batch.

For the separate labpeer session use lab.py peer_stable_login and stable_peer_http with the lab CA. Send the C30 and C32 frames from fixtures/control.hex separately, poll with C4, leave with C29 and log out. Repeat the experiment as multi-cold without --keep-running to verify clean restart and teardown.
