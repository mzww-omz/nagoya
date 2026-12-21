# Match snapshot

Fields occur in this order. Numeric words are little endian. Integers below describe the wire width. The reference reads a signed room ID and writes an unsigned one. Only nonnegative allocated room IDs are evidenced.

| Order | Fields | Encoding |
|---|---|---|
| 1 | room ID, in progress, match type, global mods | 16 bits, byte (1=true), byte (writer emits 0), 32-bit mask |
| 2 | room name, password, beatmap display name | Three Bancho strings |
| 3 | beatmap ID, beatmap MD5 text | signed i32, string |
| 4 | slot statuses, then teams | Two parallel arrays of exactly 16 bytes each |
| 5 | occupant user IDs | One i32 per status with any bit in 0x7c set, ascending slot index |
| 6 | host user ID | i32, distinct from the host's slot index |
| 7 | ruleset, win condition, team type, FreeMod | Four bytes |
| 8 | slot mod masks | Sixteen 32-bit masks, including empty slots, only when FreeMod byte equals 1 |
| 9 | random seed | 32 bits |

String marker 0 means absent/empty. Marker 0x0b precedes a ULEB128 UTF-8 byte count and text. Preserve raw distinction for the password field. The concealed projection used for lobby updates uses 0b 00 for a protected room and 00 for an open room. A member projection may carry the password. See [lobby discovery](lobby.md) for the proposed audience rules. Redact the entire field in traces.

Statuses in decimal are open 1, locked 2, unready 4, ready 8, missing map 16, playing 32, complete 64 and quit 128. Team values are neutral 0, blue 1 and red 2. Rulesets 0–3 represent standard, taiko, catch and mania. Win conditions 0–3 select score, accuracy, combo and ScoreV2. Team type 0–3 selects head-to-head, tag co-op, team versus and tag team versus respectively.

Evidence is osuAkatsuki/bancho.py at f10c03a3969c1b48a0cf9a423384653633c52fba, app/packets.py symbols BanchoPacketReader.read_match and write_match, and app/objects/match.py symbols SlotStatus, MatchTeams, MatchWinConditions and MatchTeamTypes. Actual Stable round-trip is NOT TESTED.

## Applying a settings snapshot

MatchChangeSettings first checks the authenticated host. A map ID of −1 clears the selection and makes ready players unready. From that cleared state a selected map supplies ID, display name and digest. The community server looks up the digest and uses its own map metadata when available. For a known map it derives the ruleset from the host's status. For an unknown map it uses the requested ruleset. Test a map change as two transitions before assuming a direct replacement works.

Enabling FreeMod copies non-speed mods from the room to each occupied slot, leaving speed mods shared. Disabling it merges the host's personal mods with the shared speed mods and clears occupied slot masks. During FreeMod, MatchChangeMods changes the sender's personal non-speed mods and allows the host to set shared speed mods. Outside FreeMod only the host can change room mods. Changing team type ordinarily assigns neutral to every occupant for head-to-head or tag co-op, red for either team-versus mode. MatchChangeSettings also updates the win condition and room name before publishing state.

Evidence: app/api/domains/cho.py MatchChangeSettings and MatchChangeMods at the pinned revision.
