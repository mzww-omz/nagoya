# Actual-Client Verification Report — Nagoya v0.3.1

Milestone: verify Nagoya against the **actual** osu!stable and osu!lazer
clients (synthetic clients are not promoted to actual-client verification).

Report date: 2026-12-19 (UTC). Nagoya commits: `9871f88` … `6003af4`
(see "Server commit" per section and the compatibility-driven fix log).

## Result states

- **PASS** — verified using the actual client.
- **FAIL** — actual client behavior did not match expectations.
- **BLOCKED** — external environmental or dependency blocker.
- **NOT TESTED** — operation was not executed.

## Host environment

| Item | Value |
|---|---|
| OS | Ubuntu 24.04.4 LTS, x86_64 (kernel 7.3.9-arch1-1) |
| CPU / RAM | 4 cores / 4 GiB |
| Display | Headless; Xvfb `:99` 1280x720x24 with GLX (Mesa llvmpipe software GL) |
| Wine | WineHQ official repo: wine-stable 11.0, wine-staging 12.0-rc2 |
| .NET SDK | 10.0.100 (required by pinned lazer `global.json`) |
| PostgreSQL | Docker `nagoya-lab-pg` on 127.0.0.1:55433 |
| Lab TLS | Private lab CA + `*.localhost` server cert; TLS proxy on :443 routes `c.localhost`/`osu.localhost` → Nagoya :8080 (incl. WebSocket upgrade tunneling); `*.localhost` resolves via systemd-resolved (RFC 6761) — no DNS/hosts changes |

Lab rules honored: test accounts only (`labstable`, `labpeer`, `lablazer`,
`labpeer2`); no production credentials; no global DNS/hosts/system-security
changes; TLS verification never disabled (lab CA trusted per-process /
per-prefix only); no official-domain impersonation (`-devserver localhost`
and the lazer `DevelopmentEndpointConfiguration` are the clients' own
documented development mechanisms); client binaries only from official
sources (ppy.sh, WineHQ, Microsoft, Ubuntu archives); no hand-written
cryptography.

---

## osu!stable (actual client)

- **Client source**: official installer `https://m1.ppy.sh/r/osu!install.exe`
  (sha256 `8dadcdb090bb77d8da533051e01055acf5fd7ebecf4c3b9b5efbd32d0eb38b8a`,
  32-bit x86 PE), installed into an isolated Wine prefix
  (`tools/client-lab/work/wineprefix`, WINEARCH=win32, winetricks
  `dotnet48 gdiplus corefonts cjkfonts`). The client self-updated from
  official ppy.sh servers to the current `Stable40` stream build
  (2026-12-19).
- **Connection mechanism**: `osu!.exe -devserver localhost` (community-verified
  via osuTitanic SETUP.md and ptrchain/osu-echo README). The client then uses
  `https://c.localhost/` (bancho) and `https://osu.localhost/...` (web) with
  full TLS verification against the lab CA imported into the prefix root store.
- **Server commit**: Nagoya release build on 127.0.0.1:8080 (see git log).

| Operation | Result | Evidence |
|---|---|---|
| Client installation from official source | PASS | installer sha256 above; prefix install log `work/logs/stable-install.log` |
| Client self-update via official servers | PASS | `Logs/update.log`, `update_success.log`; runtime DLLs downloaded from m1/m2/m3.ppy.sh |
| Client launch under Wine | PASS (intermittent) | main menu rendered (screenshots `work/logs/stable-screen-7/8.png`); see crash note below |
| Startup crash (intermittent) | FAIL (environmental) | ~50% of launches die during early load: `System.AccessViolationException` inside osu!'s obfuscated module initializer (native `osu!auth.dll` anti-tamper path) → CLR fatal `80131506` + `c0000005`. Reproduced on Wine 11.0 and 12.0-rc2, with and without NGEN (`COMPlus_ZapDisable=1`). Crash logs in `work/logs/stable-retry.log`. Correlated trigger: saved-credentials autologin cfg makes startup crashes consistent (experiment 2026-12-19 12:24–12:36 UTC). |
| TLS to lab server with verification | PASS | proxy log `work/logs/proxy.log`: client requests to `https://osu.localhost/...` completed with the lab CA chain; no verification bypass anywhere |
| Main menu render | PASS | blank menu before server endpoints existed; rendered menu after (screenshots) |
| `GET /menu-content.json` | PASS (server-side) | actual client requested it; Nagoya now serves `{"images":[]}` (shape verified against osuTitanic/titanic `menu.go`); client received 200 (proxy log 12:47:11) |
| `GET /web/osu-getseasonal.php` | PASS (server-side) | actual client requested it; Nagoya serves `[]` (shape per osuTitanic `seasonal.go`); client received 200 |
| `GET /web/osu-title-image.php` | PASS (server-side) | client received 200 empty body (reference behavior when no icon configured) |
| Beatmap download `GET /d/{id}` | FAIL (by design) | client requested demo beatmaps (`/d/1011011`, `/d/789529`, …); Nagoya returns 404 — Nagoya does not redistribute beatmap archives without permission |
| Bancho login `POST /` | NOT TESTED | 2026-12-19 ~13:57–14:12 UTC retry loop: attempt 1 crashed (80131506), attempt 3 **survived the danger window** with the main window up; the client loaded menu data (batch of `GET /d/{id}` beatmap requests at 13:59:51, all 404 by design) and held 3 established TLS connections to the lab proxy. GUI login still not completed: window captures were byte-identical across minutes (frozen GL front buffer under Wine/llvmpipe) and a blind keyboard login attempt (X focus + XTEST typing, Tab, Enter) produced no bancho login POST. Mouse input unavailable under Wine (XI2 limitation, below) |
| Presence / stats / friends / channels / chat | NOT TESTED | blocked on login |
| Logout / reconnect | NOT TESTED | blocked on login |
| Score submission | BLOCKED | Rijndael-256 limitation (ADR-0005); no hand-written crypto; unchanged |

### Stable session notes (2026-12-19, this report's final attempt)

- The surviving launch also held one connection to an official
  Cloudflare-fronted ppy.sh endpoint — the client's own update check;
  lab rules do not restrict the client's outbound behavior, only the
  lab configuration.
- Late in the session both clients degraded under CPU contention (4
  cores shared; lazer busy-looped after its window was covered by
  stable's). This coincided with X window manipulation, not with any
  server deploy (last deploy 13:53 UTC; lazer's last successful
  `chat/ack` 14:06:37 UTC). Both clients were stopped cleanly; Xvfb,
  the TLS proxy, Nagoya and PostgreSQL were left running.

### Stable input-automation limitation (environmental)

- Keyboard input via XTEST works (verified with Wine notepad:
  `work/logs/notepad-test.png`).
- Mouse input via XTEST does **not** reach osu!stable under Wine
  (Wine reads pointer input via XInput2; XTEST does not generate XI2
  events). No window manager present; openbox reparenting broke the
  client's GL presentation (black screen). `ydotool` unavailable
  (no `/dev/uinput` on this kernel). Consequence: GUI login could not
  be driven yet; the client's own saved-credentials cfg mechanism
  (`Username`/`Password` MD5 in `osu!.<user>.cfg`) was tried instead and
  correlated with startup crashes (see above).

---

## osu!lazer (actual client)

- **Client source**: pinned `ppy/osu` @ `88a1332` (pristine copy
  `work/lazer-src` @ `b74464f`), built with .NET SDK 10.0.100, Debug
  configuration (`UseDevelopmentServer` → `DevelopmentEndpointConfiguration`).
- **Recorded LAB TEST-ONLY changes** (git-tracked in `work/lazer-src`,
  no gameplay/scoring logic touched):
  - `0b9ae6a` — dev endpoints → `http://127.0.0.1:8080` (superseded)
  - `2925236` — dev endpoints → `https://osu.localhost` (lab TLS proxy →
    Nagoya), because osu.Framework automatically upgrades insecure HTTP
    API roots to HTTPS (observed in client log:
    "Insecure request was automatically converted to https").
- **Trust**: lab CA trusted **process-locally** via `SSL_CERT_FILE`
  pointing at a bundle of the system CA store + lab CA
  (`work/certs/lab-bundle.crt`). No system trust-store changes.
- **Launch**: the built apphost `osu!` is executed directly with
  `DOTNET_ROOT` pointing at the lab .NET install (running it via
  `dotnet <path>` fails; the apphost is a native executable).
- **Server commits**: `9871f88` (notifications bundle + chat ack),
  `b8ff8af` (notifications WebSocket + proxy tunneling), `bd19fb7`
  (channel show shape + join push), `6003af4` (multipart POST params).

| Operation | Result | Evidence |
|---|---|---|
| Build from pinned source | PASS | `work/logs/lazer-rebuild*.log`; binary `osu.Desktop/bin/Debug/net10.0/osu!` |
| Client launch (native) | PASS | window title `osu! (development)`; main menu rendered; "DEVELOPER BUILD" watermark (screenshots `work/logs/lazer4-menu.png`) |
| GUI automation | PASS | XTEST mouse clicks + keyboard drive the SDL2 client (`tools/client-lab/scripts/xinput.py`); F8 toggles chat overlay; menu idles to logo after ~6 s, Return wakes it |
| OAuth login (password grant, client_id 5 public) | **PASS** | 2026-12-19T13:17:07Z: Nagoya log `lazer login (password grant) user_id=4 username=lablazer`; proxy `POST /oauth/token → 200`; screenshot `work/logs/lazer3-loggedin.png` shows the logged-in user panel ("lablazer", profile card). Subsequent launches auto-login from persisted config. |
| `GET /api/v2/me/` (identity) | PASS | client log `Request to https://osu.localhost/api/v2/me/ successfully completed` (trailing-slash route added after observed 404, commit `2e327b6`) |
| `GET /api/v2/notifications` | PASS | proxy log 13:27:05 → 200 after implementation (`9871f88`); bundle shape per ppy/osu `APINotificationsBundle` + osu-web `NotificationsController@index` |
| Notifications WebSocket connect | **PASS** | proxy log 13:36:19 and 13:48:35 `websocket tunnel open /api/v2/notifications/ws`; Nagoya log `lazer notifications socket connected user_id=4`; client sends `{"event":"chat.start"}` (Nagoya log `lazer chat.start received`) |
| Channel listing / join / history | **PASS** | client log 13:36:19: `GET /api/v2/chat/channels`, `PUT /api/v2/chat/channels/1/users/4`, `GET /api/v2/chat/channels/1/messages` all completed — the client autonomously joined `#osu` |
| Chat heartbeat `POST /api/v2/chat/ack` | PASS | proxy log: 200 every ~60 s (multipart body accepted; presence re-affirmed server-side) |
| Realtime push server→client (`chat.message.new`) | **PASS** | messages posted by `labpeer2` (REST) rendered in the actual client's `#osu` channel: screenshot `work/logs/lazer4-chat4.png` (3 messages, senders resolved via the required `users` array) |
| Client→server message send | **PASS** (after fix) | message typed into the actual client arrived as `POST /api/v2/chat/channels/1/messages` with `content-type: multipart/form-data`; initially 422 (fixed in `6003af4`); retry 13:54:29 → **200**; message rendered in the client (screenshot `work/logs/lazer4-sent2.png`) and persisted in PostgreSQL |
| Persistence / cross-user history | PASS | `labpeer2` history fetch returns all four channel messages incl. the actual client's own ("hi from the actual lazer client", sender `lablazer`) |
| Reconnect without corruption | PASS (lazer side) | client survived two Nagoya restarts; WebSocket and REST connectors re-established automatically (backoff up to ~2 min); no duplicate sessions or corrupted social state observed |
| **Actual-client-driven defect: crash on first channel message** | FAIL → **FIXED** | 13:37:58 client crash: `NullReferenceException` in `WebSocketChatClient.joinChannel` via `GetChannelResponse.Channel == null`. Root causes: (1) `GET /api/v2/chat/channels/{id}` returned the bare channel object instead of `{"channel":…, "users":[…]}`; (2) REST joins never pushed `chat.channel.join`, leaving the client's socket-side channel map empty. Fixed in `bd19fb7` with regression tests; re-verified with the actual client (no crash, message rendered). |
| **Actual-client-driven defect: 422 on message send** | FAIL → **FIXED** | client sends POST parameters as multipart/form-data (osu.Framework `WebRequest.AddParameter`); `merged_params` only parsed urlencoded/JSON. Fixed in `6003af4` (multer-based multipart parsing) with regression test; re-verified 200 + render + persistence. |
| `PUT /api/v2/chat/channels/{id}/mark-as-read/{msg}` | FAIL (known gap) | observed 404 (proxy log 13:50:34). osu-web contract: 204 + persisted read state (`ChannelsController@markAsRead`). Not implemented; the client treats it as fire-and-forget (no crash, no retry storm). Read-state sync across sessions unavailable. |
| User presence display (user list / friends online) | **BLOCKED** | lazer presence arrives via the SignalR **metadata** hub (`UserPresenceUpdated`/`FriendPresenceUpdated`, ppy/osu `OnlineMetadataClient`). The actual client speaks SignalR **MessagePack protocol only** (`HubClientConnector.cs`: `builder.AddMessagePackProtocol(...)`, no JSON protocol registered; union-workaround resolver for derived `UserActivity`). Nagoya does not implement SignalR hubs; `POST /signalr/{spectator,multiplayer,metadata}/negotiate` → 404 (client retries harmlessly in background). Full server contract mapped from pinned `osu-server-spectator` `MetadataHub.cs` (see `docs/protocol/lazer.md`); implementation requires a MessagePack hub protocol stack (rmp-serde + union keys + LongPolling framing) — out of scope for this session, precisely scoped as future work. |
| Spectator / multiplayer hubs | BLOCKED | same SignalR/MessagePack limitation; only needed when entering those modes |
| Beatmap identification / score submission / pp / leaderboards | NOT TESTED | not exercised with the actual client this session (mock beatmap provider active; solo score endpoints exist from v0.2.0) |

---

## Cross-client verification

| Operation | Result | Evidence |
|---|---|---|
| Actual lazer ↔ synthetic REST peer (`labpeer2`) messaging | **PASS** | both directions: WS push rendered in the actual client (`lazer4-chat4.png`); actual client's own message accepted (200), persisted, and returned in the peer's history fetch |
| Both actual clients connected simultaneously | NOT TESTED | stable login still blocked (see stable section) |
| Shared presence (stable ↔ lazer) | NOT TESTED | blocked on stable login + lazer SignalR presence hub |
| Stable → Lazer message | NOT TESTED | blocked on stable login |
| Lazer → Stable message | NOT TESTED | blocked on stable login |
| Blocking / muting enforcement with actual clients | NOT TESTED | enforced server-side and covered by synthetic cross-gateway tests (`social_cross_client.rs`); not yet driven with two actual clients |
| Reconnect without session corruption (lazer) | PASS | see lazer table |

## Compatibility-driven fix log (actual client → server defect → fix)

Each fix was driven by an observed actual-client request or crash, verified
against the pinned references, implemented with a regression test, committed
separately, and re-verified with the actual client:

1. `e4ede93` — OAuth token endpoint accepts multipart/form-data (observed
   client request shape).
2. `2e327b6` — `/api/v2/me/` trailing-slash route (observed 404).
3. `9871f88` — `GET /api/v2/notifications` + `POST /api/v2/chat/ack`
   (observed 404s after login).
4. `b8ff8af` — notifications WebSocket (`notification_endpoint`) + lab
   proxy WebSocket upgrade tunneling (observed upgrade attempt).
5. `bd19fb7` — channel show response shape `{"channel", "users"}` +
   non-member 404 + `chat.channel.join` push on REST join (observed
   actual-client crash).
6. `6003af4` — multipart/form-data parameter parsing on social POST
   endpoints (observed 422 on the client's chat message).

## Reproducible lab

Scripts in `tools/client-lab/scripts/` (committed): `make-lab-certs.sh`,
`stable-prefix.sh`, `stable-install.sh`, `stable-retry-launch.sh`,
`tls_proxy.py` (TLS termination + routing + WebSocket upgrade tunneling),
`xinput.py` (XTEST input injection), `lazer-build.sh`, `lazer-launch.sh`,
`lab-up.sh`, `lab-down.sh`, `create-test-accounts.sh`. Runtime artifacts,
binaries, prefixes, logs, screenshots and credentials live in git-ignored
`tools/client-lab/work/`. Evidence screenshots referenced above are in
`work/logs/` (not committed — binary artifacts).

## Known environmental blockers (summary)

1. osu!stable intermittent startup crash under Wine (AV in native
   `osu!auth.dll` path → CLR 80131506); ~50% launch survival; consistent
   crash with saved-credentials autologin cfg.
2. No mouse input injection into Wine apps on this host (XI2/XTEST
   limitation; no uinput; WM reparenting breaks GL presentation) — stable
   GUI login not yet driven.
3. Wine prefix creation deadlocks on this kernel (rundll32 pipe wait) —
   prefix was created with Ubuntu Wine 9.0 and upgraded in place.
4. osu!stable self-updater cannot replace mapped DLLs under Wine
   (community-documented); stale instances cause re-update loops —
   mitigated in `stable-retry-launch.sh`.
5. Stable score submission: Rijndael-256 (ADR-0005) — unchanged.
6. lazer user-presence display: SignalR MessagePack-only client protocol;
   Nagoya SignalR hubs unimplemented (precisely scoped in the lazer table
   and `docs/protocol/lazer.md`).
