# Bancho protocol specification

Evidence basis: the osu!stable client and official Bancho server are
closed-source. All stable-protocol behavior below is **community-verified**
through the bancho.py implementation unless a primary source is cited.
Primary citation format: `repo @ commit / file / symbol`.

Primary secondary source for this document:
`https://github.com/osuAkatsuki/bancho.py.git @ f10c03a3969c1b48a0cf9a423384653633c52fba`
(MIT licensed), files `app/packets.py` and `app/api/domains/cho.py`.

## 1. Packet framing

Every packet consists of a 7-byte header followed by a payload
(`app/packets.py`, `BanchoPacketReader._read_header`, struct format
`"<HxI"`):

| Offset | Size | Type | Meaning |
|---|---|---|---|
| 0 | 2 | u16 LE | Packet ID |
| 2 | 1 | padding | Always `0x00` ("x" in struct format) |
| 3 | 4 | u32 LE | Payload length in bytes |
| 7 | n | bytes | Payload, packet-specific |

- All multi-byte integers are **little-endian** (`app/packets.py` header
  comment: "osu! packets are sent in 'little endian' ordering").
- **Multiple packets may be concatenated** in a single transport message; the
  reader iterates until the buffer is exhausted
  (`BanchoPacketReader.__next__`).
- Unknown packet IDs must be skipped by advancing past their payload; they
  are not errors (`BanchoPacketReader.__next__`: "packet type not handled,
  remove from internal buffer and continue").
- A truncated header (< 7 bytes remaining) or a payload length exceeding the
  remaining buffer is malformed input; implementations must reject it without
  panicking (Nagoya requirement; bancho.py relies on Python slicing which
  silently shortens — Nagoya is stricter, see ADR-0002).

## 2. Primitive types

From `app/packets.py` (`BanchoPacketReader.read_*` and `write_*` /
`_noexpand_types`):

| Type | Encoding |
|---|---|
| `i8` / `u8` | 1 byte, two's complement / unsigned |
| `i16` / `u16` | 2 bytes LE |
| `i32` / `u32` | 4 bytes LE |
| `i64` / `u64` | 8 bytes LE |
| `f32` / `f64` | 4 / 8 bytes LE, IEEE 754 |
| string | see §3 |
| `i32_list` (i16 length) | u16 LE count, then count × i32 LE (`read_i32_list_i16l`, `write_i32_list`) |
| `i32_list4l` (i32 length) | u32 LE count, then count × i32 LE (`read_i32_list_i32l`) |

### 3. String encoding

`app/packets.py` `read_string` / `write_string`:

- Empty string: single byte `0x00`.
- Non-empty string: byte `0x0B`, then the byte length as **ULEB128**
  (unsigned LEB128, 7 bits per byte, high bit = continuation), then that many
  bytes of UTF-8.
- ULEB128 encoder: `write_uleb128`.
- Decoders must bound the ULEB128 loop (max 5 bytes for u32 lengths) and
  reject lengths exceeding the remaining buffer or configured limits.

### 4. Compound structures

| Structure | Layout | Evidence |
|---|---|---|
| message | string sender, string text, string recipient, i32 sender_id | `read_message` / `write_message` |
| channel | string name, string topic, i16(u16) player count | `read_channel` / `write_channel` (note: reader uses i32, writer uses 2 bytes — see registry notes) |
| score frame | `<iBHHHHHHiHH?BB?` (29 bytes) + optional two f64 if score_v2 | `SCOREFRAME_FMT`, `read_scoreframe` |
| replay frame | u8 button_state, u8 taiko_byte, f32 x, f32 y, i32 time | `read_replayframe` |
| match | see `read_match` / `write_match` (multiplayer; not implemented in v0.1.0) | `read_match` |

## 5. Directions

Packet IDs are **direction-specific**: client→server IDs and server→client
IDs are separate enumerations (`ClientPackets`, `ServerPackets` in
`app/packets.py`). The full registry with evidence states is in
[packet-registry.md](packet-registry.md).

## 6. Transport

Two transports exist for osu!stable:

1. **HTTP transport** (implemented by Nagoya v0.1.0, ADR-0004): framed
   packets are the body of `POST /` requests. Login is a request without an
   `osu-token` header; the login response sets a `cho-token` response header;
   subsequent requests send `osu-token` and receive queued server packets
   (`app/api/domains/cho.py` `bancho_handler`).
2. **Raw TCP transport** (official `cho.ppy.sh:13381`): same framing over a
   persistent TCP stream. Not implemented in v0.1.0; tracked in
   `docs/compatibility.md`.

## 7. Error handling

- Login failures are reported in-band via the login reply packet (ID 5) with
  a negative i32 user ID; see [login.md](login.md) §4.
- Server-initiated reconnect: notification packet (24) + restart packet (86)
  (`app/api/domains/cho.py` `bancho_handler`, "Server has restarted" path).
- Malformed packets: connection-level concern; Nagoya rejects the request
  with an HTTP 400 and closes the session on repeated violations.

## 8. Version-specific behavior

- The server sends its Bancho protocol version in packet 75
  (`protocol_version`); bancho.py sends **19**
  (`app/api/domains/cho.py` `handle_osu_login_request`:
  `app.packets.protocol_version(19)`).
- Replay frame bundles include an `extra` i32 field "bancho proto >= 18"
  (`read_replayframe_bundle`).
- Client version strings are parsed from the login body
  (`parse_osu_version_string`); old clients may be rejected with login
  failure -2 (OLD_CLIENT) plus a version update packet (19).

## 9. Stable web endpoints (implemented v0.4.2; replay/read added v0.4.3)

Observed missing during macOS actual-client verification and implemented
in `nagoya-bancho-gateway` on shared services (`b832fb6`, filename
resolution `411538c`, ranking `38b8b82`; v0.4.3 `4ab8f45` adds replay
download and read acknowledgement); contracts cross-checked with
bancho.py @ `f10c03a3` `app/api/domains/osu.py` (`banchoConnect`,
`osuGetFriends`, `osuGetBeatmapInfo`/`BeatmapInfoService.fetch_beatmap_info`,
`getScores`, `osuGetReplay`, `osuMarkAsRead`) and osu-web grade/status
conventions:

| Endpoint | Contract |
|---|---|
| `GET /web/bancho_connect.php` | Unauthenticated connectivity probe requiring `v`; `200` empty body. Query credentials/hardware values redacted by the lab proxy. |
| `GET /web/osu-getfriends.php` | Authenticates stable player (`u` username, `h` password MD5); `200` friend user IDs joined by `\n` (`4` in the lab), `401` on auth failure. |
| `POST /web/osu-getbeatmapinfo.php` | JSON `{"Filenames":[…],"Ids":[…]}`, bounded; each resolved filename line is `{index}\|{beatmap_id}\|{set_id}\|{md5}\|{status}\|{grades}` (status 0 pending, 1 ranked, 2 approved, 3 qualified, 4 loved; grades four characters osu/taiko/fruits/mania or `N`). Resolves canonical stable filename `Artist - Title (Creator) [Version].osu` case-insensitively plus `<diff_id>.osu` provider alias. |
| `GET /web/osu-osz2-getscores.php` | Authenticates (`us`/`ha`), resolves beatmap by MD5 `c`; returns legacy leaderboard for Stable partition with category-separated ordering and personal best/rank; unsupported scopes (mods/friends/country) return an honest empty board; unknown map `-1\|false`, needs-update `1\|false`, unranked `0\|false`. |
| `GET /web/osu-getreplay.php` | v0.4.3 (`4ab8f45`): authenticates stable player (`u`/`h`), validates `c` score id and `m` mode; serves the stored `.osr` replay bytes for an online Stable score with `Content-Type: application/octet-stream`; missing/offline/unavailable score or missing blob honest `404`; malformed params `400`; provider/storage failure `503`. Actual Stable `Watch Replay` in v0.4.3 fetched score 239 replay (200, 1453 B) and entered replay mode. |
| `GET /web/osu-markasread.php` | v0.4.3 (`4ab8f45`): authenticates stable player (`u`/`h`), validates `channel` target, updates shared `channel_members.last_read_message_id` via `nagoya-social::mark_conversation_read` (monotonic GREATEST; same read state exposed to Lazer chat JSON). Integration-tested (`web_integration.rs`); actual Stable-triggered request not observed yet (NOT TESTED). |
| `GET a.localhost/{id}` | Avatar host: optional operator `NAGOYA_AVATARS_DIR` serves bounded numeric IDs / `default.jpg`; otherwise honest `404`. |

Integration coverage lives in
`crates/nagoya-bancho-gateway/tests/web_integration.rs`; actual-client
evidence (200s, rendered lab-seeded leaderboard rows, honest avatar
404, replay download/playback, live submission) is in
`docs/verification/actual-client-report.md`. Stable score submission is
specified in `docs/protocol/score-submission.md`.
