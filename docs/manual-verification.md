# Manual client verification procedures

**Status: NOT EXECUTED in the development environment.** No real osu!
client (stable or lazer binary) was run against Nagoya v0.2.0. All
verification used synthetic Rust clients speaking the documented
protocols (evidence level 5, ADR-0006). The procedures below are
reproducible instructions for an authorized environment; results must
be recorded in `docs/compatibility.md` before any claim of actual-client
compatibility (evidence level 6) is made.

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
   - Expected Nagoya-specific behavior: scores with slider-tick
     statistics return `ranked: false` (unverified accuracy policy,
     ADR-0007); classic-statistics scores return `ranked: true` with
     server-computed pp.
6. Known gaps to expect (do not report as regressions): no SignalR hubs
   (multiplayer/spectator/metadata/referee), no replay upload, no
   client version checks, geolocation absent.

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
