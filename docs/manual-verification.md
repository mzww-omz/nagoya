# Manual client verification procedures

**Status (2026-12-20):** the lazer procedures below **have been
executed** against v0.4.0 and v0.4.1 with the actual client — results
are recorded in `docs/verification/actual-client-report.md` and
`docs/compatibility.md`. The **stable** procedures remain NOT EXECUTED
(GUI login environmentally blocked in the Linux/Wine lab; see the
stable section and the blockers summary in the verification report).
The procedures below are reproducible instructions for an authorized
environment; results must be recorded in `docs/compatibility.md`
before any claim of actual-client compatibility (evidence level 6,
ADR-0006) is made.

Record for every run: client version, server commit SHA, procedure
steps, expected result, observed result.

## osu!lazer (authorized local development configuration)

Primary reference: ppy/osu wiki "Testing web-server-full-stack-with-osu!"
(https://github.com/ppy/osu/wiki/Testing-web-server-full-stack-with-osu!).

1. Build Nagoya with the official API provider:
   `cargo build --release --features official-api`.
2. Obtain your own osu! API OAuth client (client id + secret) from an
   authorized osu! account; never use another party's credentials.
3. Configure:
   ```sh
   export NAGOYA_DATABASE_URL=postgres://…        # persistent storage
   export NAGOYA_BEATMAP_PROVIDER=official
   export NAGOYA_OSU_CLIENT_ID=… NAGOYA_OSU_CLIENT_SECRET=…
   export NAGOYA_BEATMAP_FILE_BASE_URL=https://old.ppy.sh
   export NAGOYA_OAUTH_CLIENTS_FILE=./oauth-clients.json
   ./target/release/nagoya run
   ```
   `oauth-clients.json` registers the client identity your lazer build
   presents (see docs/security.md; generate `secret_phc` with
   `nagoya oauth-client-secret`).
4. Point a lazer build at the server per the ppy wiki (endpoint
   configuration / `EndpointConfiguration`), or use a development
   build with overridden API endpoints.
5. Verify, in order, and record each result:
   - Client startup reaches the server (OAuth password grant succeeds;
     `POST /oauth/token` returns a token pair).
   - `GET /api/v2/me` returns the account.
   - Presence: the user appears online to a second client.
   - Beatmap download/play of a ranked map; score submission
     (`POST …/solo/scores` → `PUT …/solo/scores/{token}`) returns a
     score with server-computed `pp`.
   - Session persistence across restart (refresh token grant).
   - Logout and reconnect.
   - Expected Nagoya-specific behavior (v0.4.1): accuracy is
     recomputed server-side from `statistics` + `maximum_statistics`
     with pinned judgement weights; plays lacking complete maximum
     statistics return `ranked: false` (ADR-0007 policy preserved).
   - Pending score tokens survive a server restart: create a token,
     restart the server, submit with the pre-restart token — the
     submission must succeed and a retry must return the same score.
6. Known gaps to expect (do not report as regressions): spectator/
   multiplayer/referee SignalR hubs answer 404 (metadata hub is
   implemented), no replay **upload** transport (download endpoint
   exists; `has_replay` honestly false), no client version checks,
   geolocation absent.

## osu!stable (authorized test environment only)

The stable client is closed-source; use a legitimately obtained client
and supported connection mechanisms in an environment you are
authorized to test in.

1. Configure DNS/hosts for the test domain to point at the Nagoya
   server (TLS termination in front; the stable credential is a
   reusable MD5 digest — docs/security.md).
2. Verify: login (Bancho HTTP transport), presence, profile stats,
   session persistence, logout/reconnect, stable/lazer presence
   interoperability (shared accounts/presence).
3. Score submission: **blocked in v0.2.0** — the endpoint is not
   implemented (Rijndael-256 blocker, docs/protocol/score-submission.md).
   Do not attempt workarounds that disable encryption checks.
4. Raw TCP transport (port 13381-style) is not implemented; its
   necessity has not been established by protocol evidence.

## Social layer (v0.3.0) — NOT EXECUTED

Procedures for verifying the social layer with real clients in an
authorized test environment (synthetic-client coverage exists in
`crates/nagoya-lazer-gateway/tests/social_cross_client.rs`):

1. **Stable client**: log in against the server (HTTP transport
   configured per docs/development.md); verify the friends list
   arrives at login, `#osu` auto-joins with a true member count, a
   public message sent from a second client arrives as a chat message,
   a PM from a friend arrives, a PM from a stranger is rejected with
   the DM-blocked indication, and channel join/part update member
   counts.
2. **Lazer client**: configure the client for the local server
   (official full-stack testing guide); verify OAuth login, channel
   list, join, message send/receive via updates polling, PM creation
   via chat/new, friends add/list/remove, and block enforcement.
3. **Cross-client**: with one stable and one lazer client online,
   exchange messages in both directions in a shared channel and via
   PM; verify blocking from either client prevents delivery on both.
4. Record client versions, server commit, procedure, expected and
   observed results in this document before claiming any
   actual-client compatibility.

## osu!stable on macOS (Apple Silicon) — executed procedure (v0.4.2)

Status: the macOS laboratory tooling and actual-client verification
below were **executed on 2026-12-20** (Apple M5, macOS 27.2.1, Rosetta
2, Whisky 4.8.11 / Wine 11.19 CrossOver-patched engine). Results and
PASS/FAIL/BLOCKED/NOT TESTED classifications are in
`docs/verification/actual-client-report.md` (v0.4.2 section) and the
environment investigation is in
`docs/verification/macos-stable-environment.md`.

1. **Runtime & opener** (`tools/osu-stable-opener-macos/`):
   - `setup --client-dir <authorized local osu! dir>` installs the
     pinned Whisky 4.8.11 engine (SHA-256 verified), creates an isolated
     WoW64 prefix, installs native GDI+ + Microsoft .NET 4.8 via
     winetricks, stages binaries only (no credentials/assets), creates
     lab CA/server certificates with OpenSSL 3, trusts the CA only in
     the isolated prefix, writes the prefix-local Windows hosts map
     for `*.localhost` to IPv4 loopback, and sanitizes host Apple
     Braille font registry entries.
   - `doctor`, `status`, `launch`, `stop`, `repair`, `logs`, `reset` are
     the supported lifecycle commands (see its README). No existing
     user prefix/installation/system trust/hosts entry is modified.
2. **Native macOS laboratory** (`tools/client-lab/macos/`):
   - `python3 tools/client-lab/macos/lab.py up` starts disposable
     PostgreSQL, Nagoya (local beatmap provider + synthetic beatmap),
     test accounts with generated secrets in a git-ignored 0600 file,
     and the observability TLS proxy in Docker/OrbStack publishing
     loopback `:443` IPv4 **and** IPv6 (no root/sudo).
   - `experiment` creates a timestamped run directory with manifest
     (host/macOS, Wine engine/version, Nagoya commit/hash, client
     hash/build, profile, permissions), timestamped logs/client log
     copies, screenshots + OCR, sanitized network trace/fixtures,
     `network/audit.json`, modals evidence and final classification.
     `--social-suite` and `--gameplay-suite` run the bounded
     actual-client interoperability/gameplay suites and write
     `social-result.json`/`logs/social-evidence.json` or
     `gameplay-result.json`/`logs/gameplay-evidence.json` alongside the
     experiment `result.json`.
3. **Modal acknowledgment (no bypassing restrictions)**:
   - The client shows an `Unsupported operating system` warning modal at
     startup. The lab detects this exact window, captures/OCRs it,
     acknowledges `OK` through normal GUI interaction (focus + CGEvent
     click, Return fallback), records the warning as diagnostic
     evidence, and re-evaluates readiness after dismissal. While the
     modal is present readiness is `modal_blocked` (not success, not
     misclassified as crash/hang). The client binary and online
     restrictions are never modified or disabled.
4. **Force-repair marker**: before each launch attempt the opener
   removes only the transient `.require_update` marker in the isolated
   prefix (left by interrupted updater runs); otherwise osu!stable
   force-repair mode relaunches without `-devserver` and contacts
   official endpoints. Removal and actual args are logged/audited.
5. **Endpoint audit**: verify launch args `["-devserver","localhost"]`,
   DNS (`*.localhost` → loopback), proxy routing/Host headers
   (`osu.localhost`, `assets.localhost`, `c.localhost`, `a.localhost`),
   lab Bancho login traffic (`POST c.localhost /` with `USER_ID` reply)
   versus un-intercepted official updater/asset sockets. Proxy trace
   redacts passwords/tokens and `u`/`h`/`ch` query values.
6. **Verification sequence** (all automated; run with `--login`,
   `--social-suite`, `--gameplay-suite`):
   - cold launch (repeated, 3/3 PASS) → modal acknowledgment → main
     menu render (window screenshot/image stats/OCR) → login success
     (`labstable`, USER_ID=3) and wrong-password failure (`USER_ID=-1`,
     `Nagoya: Incorrect credentials`) → session establishment → polling
     PING/PONG (47/47) → login packet user stats/presence/friends list/
     channel info → auto-join `#osu` → peer→client chat delivery
     (`SEND_MESSAGE` in client polling) → Nagoya restart recovery.
   - `--social-suite` (bounded actual-client GUI run): client-authored
     public `#osu` and private PM, peer copies received, channel
     `/join #japanese` + `/part`, `/addfriend` + `/delfriend`, peer
     status update received in client polling, peer-observed logout/
     re-login presence, explicit Options → Sign Out (packet 2, session
     revoked, signed-out UI), re-login with persisted friend and
     `osu-getfriends.php` body, restart recovery. Expected result:
     overall PASS, 12/12 criteria (`20261220-080959-social-suite3`).
   - `--gameplay-suite`: imports original synthetic `9101.osz` (8 center
     circles, `start_ms=8000`, `interval=2000`, `countdown=0`, sha256
     `905dd24e…`), checks metadata OCR, reads seeded Stable leaderboard
     rows (`osu-osz2-getscores.php`), runs real CGEvent mouse clicks and
     held-Z keyboard play to completion, detects results screens and
     parses score/counts, checks `osu-submit-modular-selector.php`
     observation. Leaderboard rows are **lab-seeded synthetic
     PostgreSQL rows, explicitly not online submissions**. Expected
     result: core PASS, audio NOT TESTED, score submission BLOCKED
     (`20261220-082659-gameplay-suite4`).
   - Run each per-suite step and record PASS/FAIL/BLOCKED/NOT TESTED in
     the verification report; inspect saved screenshots/OCR, sanitized
     fixtures/trace and `logs/nagoya.log`.
7. **Known limits / manual checks**: audible audio playback requires
   manual listening (output device is detected, automated audible check
   is NOT TESTED). Stable score submission remains **BLOCKED** on the
   documented Rijndael-256 limitation (docs/protocol/score-submission.md,
   ADR-0005; re-evaluated 2026-12-20) — do not bypass validation/
   encryption or implement unaudited crypto. Non-core observed endpoints
   (`osu-markasread.php`, `lastfm.php`, `osu-rate.php`) answer honest
   404s.
8. **Evidence discipline**: never commit credentials, prefixes, client
   binaries/assets, screenshots or runtime artifacts (`tools/client-lab/
   work/` is git-ignored); record only sanitized versions, hashes,
   timestamps and PASS/FAIL/BLOCKED/NOT TESTED classifications.
