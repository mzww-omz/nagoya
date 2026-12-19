# Bancho login specification

Evidence: `bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba /
app/api/domains/cho.py` — symbols `bancho_handler`,
`handle_osu_login_request`, `parse_login_data`,
`parse_osu_version_string`, `parse_adapters_string`. Community-verified
(the stable client is closed-source).

## 1. Transport-level shape (HTTP transport, ADR-0004)

- Login request: `POST /` with **no** `osu-token` header
  (`bancho_handler`: `if osu_token is None: # the client is performing a login`).
- The `User-Agent` header is `osu!` (`_user_agent: Literal["osu!"]`).
- Login response: HTTP 200 whose body is a concatenation of framed packets,
  with a **`cho-token` response header** carrying the session token
  (`return Response(content=..., headers={"cho-token": ...})`).

## 2. Login request body format

`parse_login_data` — the body is newline-separated text (not framed packets):

```text
<username>\n<password_md5>\n<client_data>\n
```

where `<client_data>` is pipe-separated:

```text
<osu_version>|<utc_offset>|<display_city>|<client_hashes>|<pm_private>
```

and `<client_hashes>` is colon-separated (with a trailing colon that the
reference parser strips via `client_hashes[:-1]`):

```text
<osu_path_md5>:<adapters_str>:<adapters_md5>:<uninstall_md5>:<disk_signature_md5>:
```

Field notes:

- `password_md5` is the hex MD5 digest of the user's password, computed by
  the client. Nagoya treats this string as the credential (ADR-0005); it
  never stores it in plain form.
- `utc_offset` is an integer; `display_city` and `pm_private` are `"0"`/`"1"`.
- `osu_version` looks like `b20240101.1` (stream prefix + date + build);
  parsed by `parse_osu_version_string` into stream (`stable`, `beta`,
  `dev`, `tourney`) and date. Malformed versions are rejected with login
  failure -1 plus a notification.
- `adapters_str` is a `.`-, `,`-separated list of network adapter MACs;
  `parse_adapters_string` validates it. Empty adapter lists (unless running
  under Wine) are rejected with login failure -1.

Nagoya v0.1.0 parses and validates the full structure but only *records*
`osu_version`, `utc_offset` and `pm_private`; hardware hashes are accepted
and discarded (documented limitation, `docs/security.md`).

## 3. Successful login response

`handle_osu_login_request` builds the response body in this order
(community-verified sequence):

1. Packet 75 PROTOCOL_VERSION — i32 protocol version (bancho.py sends 19).
2. Packet 5 USER_ID (login reply) — i32 user ID.
3. Packet 71 PRIVILEGES — i32 privileges (bancho.py adds SUPPORTER bit).
4. Packet 24 NOTIFICATION — welcome message string.
5. Packet 65 CHANNEL_INFO for each auto-join channel the user can read.
6. Packet 89 CHANNEL_INFO_END.
7. Packet 76 MAIN_MENU_ICON — string `"<icon_url>|<onclick_url>"`.
8. Packet 72 FRIENDS_LIST — i32 list (i16 length prefix) of friend IDs.
9. Packet 92 SILENCE_END — i32 remaining silence seconds.
10. Packet 83 USER_PRESENCE + packet 11 USER_STATS for the logging-in user,
    then for every other online user (presence and stats are exchanged
    both ways).

The `cho-token` header value is the session token used as `osu-token` on all
subsequent requests.

## 4. Failed login responses

Body is a concatenation of packets; the login reply (packet 5) carries a
negative i32 (`LoginFailureReason`, see
[packet-registry.md](packet-registry.md)):

| Situation | Packets sent (evidence) |
|---|---|
| Malformed version string | login_reply(-1) + notification "Please restart your osu! and try again." |
| Old client (when configured) | version_update (19) + login_reply(-2) |
| Bad adapters string / empty adapters | login_reply(-1) + notification |
| Incorrect credentials | notification "`<domain>`: Incorrect credentials" + login_reply(-1) |
| Already logged in (active session < 10 s) | login_reply(-1) + notification "User already logged in." |
| Restricted hardware match (unverified account) | notification + login_reply(-1) |

Nagoya implements: incorrect credentials (-1 + notification), malformed
request (-1 + notification), and old-client rejection (-2 + version update)
behind a configuration flag.

## 5. Session establishment

On success the server creates a session keyed by the token from the
`cho-token` header. See [session.md](session.md).
