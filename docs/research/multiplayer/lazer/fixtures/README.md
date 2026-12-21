# Original synthetic fixtures

These files are **independently produced research fixtures** for the
multiplayer/playlist/spectator interoperability specifications. They are
not captures from any live session and contain no upstream code, assets,
user data or private traffic.

| File | Purpose |
|---|---|
| `derive_fixtures.py` | Stdlib-only generator: defines every synthetic value, encodes MessagePack, verifies local round-trip, writes the JSON fixtures below |
| `signalr_negotiate_response.json` | Negotiate JSON (`negotiateVersion`, `connectionId`, `connectionToken`, `availableTransports`) |
| `rest_room_list_realtime.json` | `GET /api/v2/rooms?category=realtime` item shape (RoomTransformer includes) |
| `rest_room_create_request.json` | `POST /api/v2/rooms` playlist-room creation body |
| `rest_room_created_response.json` | Room show response fields/includes |
| `rest_room_events_response.json` | `GET /api/v2/rooms/{id}/events` response |
| `rest_score_token_response.json` | `POST .../playlist/{id}/scores` token response |
| `rest_playlist_score_submission.json` | `PUT .../scores/{token}` body |
| `rest_playlist_score_submit_response.json` | `MultiplayerScore` response with includes |
| `rest_playlist_scores_page.json` | `GET .../playlist/{id}/scores` page |
| `messagepack_payloads.json` | Unframed payload hex, VarInt-framed hex and decoded shape for each core MessagePack object |
| `signalr_hub_messages.json` | Synthetic SignalR handshake bytes and framed invocation/completion/callback messages with decoded shape |

## Notes on encoding

- `payload_hex` is the raw MessagePack payload for one SignalR hub
  message or value; `framed_hex` prefixes it with the SignalR VarInt
  length prefix.
- `__f32__` in `decoded_shape` marks a MessagePack float32 (`0xca`) as
  opposed to float64 (`0xcb`). `max_combo`/coordinates in the models are
  float-valued fields; `double` vs `float` matters to byte-exact encoding.
- `__ext__` shows an extension value. `FrameHeader.ReceivedTime` is a
  two-element array `[timestamp-ext(-1), offsetMinutes]` matching
  MessagePack-CSharp `DateTimeOffsetFormatter`; the timestamp extension
  itself encodes Unix time (not .NET ticks).
- `APIMod.Settings` is emitted as an empty array (`[]`) in these
  fixtures because the pinned client's `ModSettingsDictionaryFormatter`
  writes an array header from `Dictionary.Count`. For non-empty settings
  the upstream serializer writes `count` key/value token pairs under an
  array header of `count` (a non-canonical shape); see
  `../open-questions.md` before implementing non-empty settings.
- `StandardMatchRoomState` has keys 1 and 2 only, so its positional
  array is `[nil, locked, slots]`; the nil is the key-0 gap required by
  MessagePack-CSharp array encoding. TeamVersusRoomState fills key 0 with
  teams.
