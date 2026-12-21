# Stable multiplayer lab procedure

Use the [macOS lab instructions](../../../../tools/client-lab/macos/README.md) to provision the isolated prefix, lab CA, two disposable accounts and original beatmap. Check services with `python3 tools/client-lab/macos/lab.py status`. Record the client revision, server commit, map checksum, client roles and proxy start offset. Verify both clients use only the lab destination. Use separate prefixes for simultaneous clients. A synthetic participant must be labeled in each observation.

1. Log in as A and open multiplayer. Record the lobby request and the list shown, including the empty-list case. Create an unlocked room. Have B enter the lobby afterward. Compare A's private snapshot and B's listing.
2. Repeat with a disposable password. Try one incorrect password followed by the correct one, and separately invite B. Record recipient, response order and password presence only. Keep invitation links, private payloads and raw captures local.
3. Move B, lock an empty slot, then an occupied slot. Repeat each privileged action as B. Change host, map, ruleset, teams, scoring mode, mods and FreeMod one at a time. Compare snapshots for A, B and a lobby observer after each action.
4. Test both map availability states, ready and unready. Attempt a countdown, cancel it, then start. Delay B's load and skip requests separately. Record exact ordering at each client including which recipients see score updates, failure, completion and results.
5. Repeat with A leaving before start, during loading and during play. Repeat by stopping only A's client. Poll with B until the server observes expiry. Reauthenticate A and check room membership. Remove the last participant and observe a fresh lobby enumeration.
6. Use a third account to spectate A while B plays. Compare spectator frames and match score messages by connection. Stop spectating and verify delivery ceases.

Record direction, packet ID, length, decoded non-sensitive fields, recipient role, relative timestamp, HTTP batch, UI effect and run ID per transition. Report missing packets only for a recorded interval. Preserve partial observations if the server lacks a handler. Verify synthetic fixtures separately. Never classify synthetic peer behavior as a Stable UI result.
