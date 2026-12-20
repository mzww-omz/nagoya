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

## osu!stable on macOS (Apple Silicon) — preparation checklist (v0.4.2)

Stable compatibility verification is deferred to v0.4.2. The Linux lab
remains blocked environmentally (Wine startup crashes; no XTEST mouse
input under Wine — see the verification report's blockers summary); do
not repeat that troubleshooting. `tools/osu-stable-opener/` (the Wine
launcher) is preserved unchanged. The checklist below prepares a
reproducible macOS verification environment; **no step has been
executed and no support is claimed**:

**Target host**: Mac with Apple Silicon (M-series), macOS 14+
(Sonoma or newer), 16 GB RAM, ~20 GB free disk.

1. **Client acquisition**: obtain the official osu!stable macOS build
   from ppy's own distribution channels only. Note: current public
   stable builds are Windows/x86; running them on macOS requires a
   Windows VM (e.g. UTM/VirtualBuddy with an Arm Windows image) or
   CrossOver/Wine with x86 translation (Rosetta 2 for the Wine
   process). Record exactly which route is used — each has different
   input and networking behavior.
2. **x86 translation requirements** (unverified, to be validated):
   - Rosetta 2 must be installed (`softwareupdate --install-rosetta`)
     for any x86_64 process (Wine, Windows VM guest tools).
   - Wine-on-macOS needs a 32-bit/64-bit prefix capable of running the
     stable installer; .NET/Desktop runtime dependencies of the
     installer must be satisfied inside the prefix.
   - Input automation: the Linux lab's XTEST stack has no macOS
     equivalent; plan for either manual play (a human clicks the
     circles) or an accessibility-API-based automation harness —
     do not assume the XTEST scripts port.
3. **Network setup**: point the client at the Nagoya instance using
   the client's own supported development mechanisms only (no global
   DNS/hosts changes without recording them); TLS termination in
   front of Nagoya with a certificate the client trusts; the stable
   credential is a reusable MD5 digest — use a dedicated test account
   (docs/security.md).
4. **Verification sequence** (record each result PASS/FAIL/BLOCKED/
   NOT TESTED in the verification report): cold startup → login
   (Bancho HTTP) → presence → channel auto-join + member counts →
   chat send/receive → friends list → logout/reconnect → session
   persistence across a server restart → cross-client presence with a
   lazer client on the same instance.
5. **Score submission**: blocked until the Rijndael-256 endpoint
   exists (docs/protocol/score-submission.md) — do not attempt
   workarounds that disable encryption checks.
6. **Evidence**: timestamped proxy logs, screenshots, exact
   client/server versions, and the translation route used; redact
   secrets. Preserve the existing stable protocol integration tests
   (`crates/nagoya-bancho-gateway/tests/`) unchanged as the
   synthetic-client regression baseline.
