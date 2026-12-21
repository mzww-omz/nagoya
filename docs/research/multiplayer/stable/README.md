# Stable multiplayer interoperability research

This directory describes the community Bancho wire contract and records the separate evidence available from Nagoya's Stable laboratory. For each packet, start with the [catalog](packet-catalog.md) and [binary match layout](match-payload.md). Client observations and their limits are recorded in the [lab report](actual-client-observations.md).

All unqualified Python file and symbol citations in this directory refer to [osuAkatsuki/bancho.py at f10c03a](https://github.com/osuAkatsuki/bancho.py/tree/f10c03a3969c1b48a0cf9a423384653633c52fba). This is a public community server. Its readers establish what that server accepts, and its writers establish what it sends. Neither establishes what every Stable build requires. Packet numbers below are decimal. Framing and primitive encodings follow the [Bancho specification](../../../protocol/bancho.md).

| Task | Reading |
|---|---|
| Discover or enter rooms | [Lobby](lobby.md), [room lifecycle](room-lifecycle.md) |
| Manage members | [Slots](player-slots.md), [host migration](host-migration.md), [disconnect and reconnect](reconnect.md) |
| Run a round | [State machine](match-state-machine.md), [gameplay synchronization](gameplay-sync.md), [scoring](scoring.md) |
| Observe another player | [Spectating](spectator.md) |
| Implement and test | [Implementation plan](implementation-plan.md), [verification plan](verification-plan.md), [open questions](open-questions.md) |
