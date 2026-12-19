# Compatibility matrix

Evidence levels (ADR-0006) — a feature is exactly one of:

1. **Not investigated**
2. **Investigated** (evidence gathered and cited)
3. **Implemented**
4. **Unit-tested**
5. **Integration-tested** (synthetic client against a running server)
6. **Verified with an actual client** (osu!stable / osu!lazer binary)

Evidence sources: **primary** (ppy repositories), **community-verified**
(independent community implementations, cross-checked), **assumed**
(not allowed for implemented behavior).

> **Honest status: nothing in this matrix has been verified with an actual
> osu! client.** All verification used synthetic Rust clients speaking the
> documented protocols. See "Known limitations" below.

## osu!stable (Bancho)

All stable-protocol evidence is **community-verified** (bancho.py @
`f10c03a3`; the stable client and official Bancho are closed-source).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| Packet framing, primitives, strings | community | Unit-tested | Golden fixtures hand-derived; proptest; fuzz harness |
| HTTP transport (POST /, cho-token, osu-token) | community | Integration-tested | ADR-0004; raw TCP transport **not implemented** |
| Login request parsing | community | Integration-tested | Body format + version string mirror the reference |
| Login success sequence | community | Integration-tested | Protocol version → login reply → privileges → notification → channels → menu icon → friends → silence → presence/stats |
| Login failure codes (-1, -2) | community | Integration-tested | -1 wrong credentials/malformed; -2 old client (config-gated) |
| Session polling, multi-packet bodies | community | Integration-tested | In-order processing; 400 on malformed |
| Unknown token → notification + restart | community | Integration-tested | Reference behavior |
| Ping/Pong | community | Integration-tested | Byte-exact over live HTTP |
| Status updates (CHANGE_ACTION) | community | Integration-tested | Incl. Relax/Autopilot mode-byte semantics |
| Presence broadcast to other users | community | Integration-tested | Via bounded domain event outboxes |
| User stats/presence requests (85/97/98) | community | Integration-tested | |
| Logout (client 2, server 12) | community | Integration-tested | Session revoked; UserLeft broadcast |
| Channel join (63) | community | Implemented | Partial: confirms configured channels; no membership tracking |
| Channel info/auto-join at login (65/67/89) | community | Integration-tested | Player count is an online-count approximation |
| Chat messages (1/25, server 7) | community | Implemented (codec) | **Not delivered** by the gateway in v0.1.0 |
| Friends list (72, 73/74) | community | Implemented (codec) | Sent empty; add/remove not persisted in v0.1.0 |
| Privileges packet (71) | community | Integration-tested | Nagoya sends actual privileges; reference ORs SUPPORTER (documented difference) |
| Multiplayer packets (26–61, 70–91…) | community | Investigated | Registry documented; not implemented |
| Spectator packets (13–18, 42/43) | community | Investigated | Not implemented |
| Raw TCP transport (port 13381-style) | — | Not investigated | Future milestone |
| Tournament client | community | Not investigated | |

## osu!lazer

Evidence is **primary** (ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
ppy/osu-server-spectator @ `69129dd`).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| OAuth2 password grant | primary | Integration-tested | Form params + JSON shape per OAuth.cs |
| OAuth2 refresh token grant | primary | Integration-tested | Rotation; old tokens revoked |
| OAuth error shape | primary | Integration-tested | error/message/hint |
| `GET /api/v2/me/{ruleset?}` | primary | Integration-tested | APIMe field subset; gaps documented |
| Bearer auth + 401 shape | primary | Integration-tested | |
| Credential kind enforcement | primary+community | Integration-tested | Stable-MD5 accounts cannot use password grant |
| Remaining API v2 surface | primary | Investigated | Not implemented |
| SignalR hubs (/spectator, /multiplayer, /metadata, /referee) | primary | Investigated | Documented in docs/protocol/lazer.md; not implemented |
| Score submission / replays | primary | Investigated | Not implemented |
| Client version checks | primary | Investigated | osu-server-spectator `CLIENT_CHECK_VERSION`; not implemented |

## Shared / crossplay

| Feature | Level | Notes |
|---|---|---|
| Shared accounts | Integration-tested | One storage, two credential kinds (ADR-0005) |
| Shared sessions | Integration-tested | Same session service for both gateways |
| Shared presence | Integration-tested | Lazer login marks presence; stable clients see it |
| Unified competitive leaderboards | Not investigated | Requires scoring + ranking milestones |

## Known limitations (v0.1.0)

1. **No actual-client verification.** Everything above is synthetic-client
   tested. Real osu!stable/lazer connectivity is unverified.
2. Stable evidence is community-sourced; packet layouts could differ from
   current official Bancho behavior in unverified ways.
3. Chat delivery, friend persistence, channel membership, multiplayer,
   spectator, score submission, replays, pp calculation, rankings and
   beatmap metadata are not implemented.
4. Geolocation is not implemented (presence sends country 0 / 0,0
   coordinates; `/me` omits `country_code`).
5. The lazer gateway accepts any OAuth `client_id`/`client_secret`
   (Nagoya does not issue or validate ppy's client credentials).
6. Channel player counts at login approximate online user counts.
7. Hardware/anti-cheat hashes from stable logins are parsed but not
   persisted.
8. In-memory storage mode is ephemeral (development only).
