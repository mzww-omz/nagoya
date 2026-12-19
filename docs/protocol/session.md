# Bancho session specification

Evidence: `bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba /
app/api/domains/cho.py` (`bancho_handler`) and `app/packets.py`
(`BanchoPacketReader`). Community-verified.

## 1. Session identifier

- Issued at login in the `cho-token` response header.
- Presented by the client on every subsequent request as the `osu-token`
  request header (`bancho_handler`: `osu_token: str | None = Header(None)`).
- bancho.py generates tokens with `Player.generate_token()`; Nagoya uses
  256-bit cryptographically random tokens, stored server-side only as
  SHA-256 digests (ADR-0005).

## 2. Request/response cycle (polling)

`bancho_handler` (authenticated path):

1. Look up the session by `osu-token`. If unknown (e.g. server restarted),
   respond with packet 24 NOTIFICATION "Server has restarted." + packet 86
   RESTART with `0` ms — the client reconnects immediately.
2. Read the request body as a **sequence of framed packets**
   (`BanchoPacketReader` iterates the whole body; unknown packet IDs are
   skipped).
3. Handle each packet against the session's player state.
4. Respond with the concatenation of all packets queued for this session
   since the previous poll (`player.dequeue()`).

Consequences for Nagoya:

- The gateway is request/response; server-initiated data is delivered on the
  client's next poll. Queue sizes must be bounded per session.
- A single request may contain multiple packets (e.g. status update +
  message + ping) and must be processed in order.

## 3. Session lifecycle

- **Login** (no token) → create session, return `cho-token`.
- **Poll** (token) → process packets, return queued packets.
- **Logout**: client packet 2 (LOGOUT) ends the session; the server
  broadcasts packet 12 USER_LOGOUT (i32 user_id, u8 0) to other clients
  (`app/packets.py` `logout`).
- **Expiry**: sessions expire after a configurable idle timeout; Nagoya
  additionally supports explicit revocation (ADR-0005). bancho.py treats a
  session as replaceable when the previous poll is older than 10 seconds
  ("user-already-logged-in" check in `handle_osu_login_request`).
- **Restricted users** only get a subset of packet handlers
  (`packet_map = app.state.packets["restricted"]`).

## 4. Presence and status updates

- Client packet 0 CHANGE_ACTION updates the sender's status
  (`ChangeAction` in `cho.py`): u8 action, string info_text, string map_md5,
  u32 mods, u8 mode, i32 map_id. The reference server then broadcasts
  packet 11 USER_STATS to all online players.
- Relax/Autopilot encoding (community convention, `ChangeAction.__init__`):
  the mode byte is offset by +4 for Relax and +8 for Autopilot when the
  corresponding mod bit is set; unsupported combinations (rx!mania,
  ap!taiko/catch/mania) have the mod bit cleared. Nagoya's domain model
  represents these as explicit ranking categories instead of overloading the
  mode byte (see `docs/architecture.md`); the gateway performs the
  conversion at the protocol boundary only.
- Client packet 3 REQUEST_STATUS_UPDATE asks the server to re-send the
  user's stats packet.
- Client packet 85 USER_STATS_REQUEST (i32 list of user IDs) and packets
  97/98 (presence requests) ask for other users' stats/presence.
- Client packet 4 PING is answered with packet 8 PONG (bancho.py's `Ping`
  handler is a no-op because the client only needs the response body;
  Nagoya answers PING with PONG explicitly, which is safe within the
  request/response model).

## 5. Error handling

- Unknown/expired token → notification + restart packets (see §2.1).
- Malformed packet sequence → Nagoya rejects the request (HTTP 400) and
  counts a protocol violation against the session; repeated violations
  terminate the session. bancho.py silently skips unknown packet IDs; known
  IDs with malformed payloads raise inside handlers — Nagoya never panics
  and never partially applies a malformed packet (ADR-0002).
