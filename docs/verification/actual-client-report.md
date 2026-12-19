# Actual-Client Verification Report — Nagoya v0.3.1

Milestone: verify Nagoya against the **actual** osu!stable and osu!lazer
clients (synthetic clients are not promoted to actual-client verification).

Report date: 2026-12-19 (UTC). Nagoya commit: see "Server commit" per section.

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
| Lab TLS | Private lab CA + `*.localhost` server cert; TLS proxy on :443 routes `c.localhost`/`osu.localhost` → Nagoya :8080; `*.localhost` resolves via systemd-resolved (RFC 6761) — no DNS/hosts changes |

Lab rules honored: test accounts only (`labstable`, `labpeer`, `lablazer`);
no production credentials; no global DNS/hosts/system-security changes; TLS
verification never disabled (lab CA trusted per-process / per-prefix only);
no official-domain impersonation (`-devserver localhost` uses the client's own
documented development mechanism); client binaries only from official sources
(ppy.sh, WineHQ, Microsoft, Ubuntu archives); no hand-written cryptography.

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
- **Server commit**: `eda f675` era + web-endpoint commit (see git log);
  Nagoya release build on 127.0.0.1:8080.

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
| Bancho login `POST /` | NOT TESTED (in progress) | one `POST / → 200` observed in proxy log but no successful-login log line; autologin-cfg path correlates with startup crashes; mouse input unavailable under Wine (see below) |
| Presence / stats / friends / channels / chat | NOT TESTED | blocked on login |
| Logout / reconnect | NOT TESTED | blocked on login |
| Score submission | BLOCKED | Rijndael-256 limitation (ADR-0005); no hand-written crypto; unchanged |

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
  (`work/certs/lab-bundle.crt`; verified with curl against both
  `assets.ppy.sh` and `osu.localhost`). No system trust-store changes.
- **Server commit**: same Nagoya build as above, `NAGOYA_LOG=debug`.

| Operation | Result | Evidence |
|---|---|---|
| Build from pinned source | PASS | `work/logs/lazer-rebuild*.log`; binary `osu.Desktop/bin/Debug/net10.0/osu!` |
| Client launch (native) | PASS | window title `osu! (development)`; first-run wizard and main menu rendered (screenshots `work/logs/lazer-screen-2.png`, `lazer-click-1.png`); "DEVELOPER BUILD" watermark |
| GUI automation | PASS | SDL2 receives XTEST mouse+keyboard; wizard driven with xdotool (click on "Get started" advanced the UI) |
| API endpoint configuration | PASS | client log: `API endpoint root: http://127.0.0.1:8080` (first patch), then `https://osu.localhost` (second patch) |
| HTTP→HTTPS auto-upgrade behavior | FAIL (first patch) | client log 12:47:45: `Request to http://127.0.0.1:8080/api/v2/seasonal-backgrounds failed ... SSL connection could not be established` — plain-HTTP API root unusable; fixed by second patch |
| API requests over verified TLS to Nagoya | IN PROGRESS | pending rebuild with second patch + `SSL_CERT_FILE` bundle |
| OAuth login (password grant, client_id 5 public) | NOT TESTED | pending |
| Profile / presence / chat / friends | NOT TESTED | pending |
| Beatmap identification / score submission / pp / leaderboards | NOT TESTED | pending |
| Realtime (SignalR spectator/multiplayer/metadata) | BLOCKED (expected) | lab TLS proxy does not tunnel WebSocket upgrades; Nagoya does not implement SignalR hubs — to be recorded as unsupported |

---

## Cross-client verification

| Operation | Result |
|---|---|
| Both clients connected simultaneously | NOT TESTED (both were up simultaneously on :99 at 12:47 UTC, but neither was logged in) |
| Shared presence | NOT TESTED |
| Stable → Lazer message | NOT TESTED |
| Lazer → Stable message | NOT TESTED |
| Blocking / muting enforcement | NOT TESTED |
| Reconnect without session corruption | NOT TESTED |

## Reproducible lab

Scripts in `tools/client-lab/scripts/` (committed): `make-lab-certs.sh`,
`stable-prefix.sh`, `stable-install.sh`, `stable-retry-launch.sh`,
`tls_proxy.py`, `lazer-build.sh`, `lazer-launch.sh`, `lab-up.sh`,
`lab-down.sh`, `create-test-accounts.sh`. Runtime artifacts, binaries,
prefixes, logs and credentials live in git-ignored `tools/client-lab/work/`.

## Known environmental blockers (summary)

1. osu!stable intermittent startup crash under Wine (AV in native
   `osu!auth.dll` path → CLR 80131506); ~50% launch survival; consistent
   crash with saved-credentials autologin cfg.
2. No mouse input injection into Wine apps on this host (XI2/XTEST
   limitation; no uinput; WM reparenting breaks GL presentation).
3. Wine prefix creation deadlocks on this kernel (rundll32 pipe wait) —
   prefix was created with Ubuntu Wine 9.0 and upgraded in place.
4. osu!stable self-updater cannot replace mapped DLLs under Wine
   (community-documented); stale instances cause re-update loops —
   mitigated in `stable-retry-launch.sh`.
5. Stable score submission: Rijndael-256 (ADR-0005) — unchanged.
