# Actual-Client Verification Report — Nagoya v0.3.1 / v0.4.0 / v0.4.1 / v0.4.2 / v0.4.3 / v0.5.0

Milestone: verify Nagoya against the **actual** osu!stable and osu!lazer
clients (synthetic clients are not promoted to actual-client verification).

Report dates: 2026-12-19 (v0.3.1), **2026-12-20/21 (v0.4.0, v0.4.1, v0.4.2
and v0.4.3 — see the sections below)**, **2026-12-21 (v0.5.0)**. Nagoya
commits: `9871f88` … `6003af4` (v0.3.1), `b351675` … `ad43383` (v0.4.0),
`9eac507` … `32c81b5` (v0.4.1), `411538c` … v0.4.2 release, plus the
v0.4.3 verification branch (`verify/v0.4.3`, based on merged
`origin/main` `5c74893`), and the v0.5.0 verification branch
(`verify/v0.5.0`, based on `origin/feat/v0.5.0-in-app` `8050632`;
compatibility fix `443cabe`, lab helpers `a6a2b9b`/`97f3eef`/`a81aa53`).
**The detailed v0.5.0 capability matrix, evidence and gaps are in
[v0.5.0-in-app.md](v0.5.0-in-app.md).**

## v0.5.0 final verification — `verify/v0.5.0` (2026-12-21 UTC)

Reused the existing native macOS Apple M5 laboratory (PostgreSQL `55433`,
Nagoya release `127.0.0.1:8080`, TLS observability proxy `:443`) with the
actual lab osu!lazer build (pinned ppy/osu `88a1332` + existing test-only
endpoint/CA commits) and actual osu!stable `b20261118.1` (Whisky 4.8.11).
Only synthetic lab accounts and synthetic beatmaps were used.

### Result summary (honest classification)

| Requirement / area | Result | Evidence |
|---|---|---|
| A Dashboard + profiles + ruleset stats | **PASS** (profile route/counts fix `443cabe`) | Lazer dashboard renders friends, currently online (`users/lookup?ids[]=3&ids[]=5` 200 → `labstable Online`, `lablazer Online`) and search. Profile request `GET /api/v2/users/5/?key=id` initially 404 (trailing slash) and sections were absent; after `443cabe` own profile rendered `#1`, pp 10, ranked score 197,311,999, 78.34 %, 199 play count matching DB, empty other profile rendered zeros/`-`, taiko ruleset switch sent `mode=taiko` and rendered consistent empty stats/listings, counts `Best 2 / Firsts 2 / Recent 199 / Pinned 0→1→0` from real rows. |
| B User search | **PASS** | `GET /api/v2/search?mode=user&query=…` 200 for partial/exact/prefix/partial/unknown/empty; rendered result counts/order; selecting result opened the other profile. |
| C Score listings | **PASS** (include_fails actual **NOT TESTED**) | Profile Best/Firsts/Recent/Pinned rendered real shapes; Recent newest-first included genuine Lazer 238/237/242; `SHOW MORE` pagination `offset=5&limit=51` 200 appended rows; Pinned listing rendered score 238 pinned through the owner API (`PUT /api/v2/score-pins/238` 204) and cleared after `DELETE`. No genuine failed score existed in the lab; `include_fails` is server/integration-tested only (Lazer intentionally skips zero-hit failed submissions). |
| D Rankings | **PASS** (pagination API-level) | Rankings overlay performance + ranked score requests 200, rendered `#1 lablazer` accuracy/play count/score matching DB; clicking player opened profile (`GET /users/5/?key=id` 200) showing DB-matching stats. Client has no page-2 control; server page/cursor pagination integration-tested. |
| E Score details + replay + pins | **PASS** details/replay; pin/unpin UI **BLOCKED** | Leaderboard hover tooltip and `SoloResultsScreen` for score 238 showed date, GREAT 3/OK 1/MISS 2, combo 4x, 55.55 %, 0pp, multiplier 1.00x, 18,408, D and beatmap metadata (92011 Playback, 0:15, 120 BPM, 0.14★, circles 6, CS4/AR6/OD6/HP6) matching DB; mods empty as stored. F1 `GET /api/v2/scores/238/download` 200 9,928 B → imported; F1 again `ReplayPlayer` `Watching lablazer play …` with score 18,408 / 55.55 %. Pinned ppy/osu `88a1332` has no pin UI/request; server pin state + actual profile Pinned section reflection verified via owner API (above) and `GET /api/v2/scores/238` integration/direct HTTP (client never calls it). |
| F Beatmap favourites | **PASS** | Set details 9001; heart POST favourite 200 → DB row + `GET /me/beatmapset-favourites` `[9001]` + filled heart; unfavourite POST 200 → DB 0 + empty array + outline heart; re-favourite; `q=Nagoya&s=favourites` returned only set 9001; client + **server restart** preserved DB row, startup favourites list `[9001]`, and UI favourites search after restart. |
| G Beatmap provider chain | **PASS** (official live timeout scenario unit-tested) | Actual Lazer used local provider for listing/search/details/leaderboard/import metadata lookup. Live chain server (`NAGOYA_BEATMAP_PROVIDERS=mock,local`): startup capabilities logged; mock Unknown fell through to local for detail/search/download (download 200 2,912,469 B zip, MD5 matched); `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES` rejected over-bound archive 503; corrupting `.osu` on disk made serve-time checksum re-verification fail 503. Six provider-chain unit tests PASS (priority, fallback, timeout continuation, Unavailable-wins, capabilities, bound). |
| H Regression (Stable + Lazer + social + restart) | **PASS** (Stable keyboard gameplay lab run FAIL; Stable mark-as-read NOT TESTED) | Stable social suite PASS: login, public/PM chat packets + DB + render, peer copies, channel join/part, friend add/remove/list, peer status, presence, explicit logout/relogin, restart recovery. Stable gameplay suite: mouse gameplay + results screen + **actual submission HTTP 200 → score 245** (`server_computed`, `competitive`, replay `245.osr` 1,540 B); keyboard-input sub-run failed in lab automation (mouse path + submission passed). Lazer actual gameplay submitted **score 242** (97,361 / 19.44 %, `PUT …/solo/scores/{token}` 200) with SignalR replay `bytes=9988 frames=1121` attached; replay 238 download/playback PASS. Cross-client: Lazer message id 19 delivered to Stable polling `SEND_MESSAGE` from `lablazer` exact text; Lazer dashboard showed `labstable Online`; sender auto-read `last_read_message_id=19`. Server restart under both clients: Stable polling continued, Lazer re-negotiated metadata/spectator/notifications WebSockets and chat updates 200. |

### Defects found and fixed during v0.5.0 verification

1. **Profile trailing-slash route 404** (`443cabe`): actual
   `GetUserRequest` requests `users/{id}/?key=id` (no ruleset); added
   the axum route + integration assertion.
2. **Profile `profile_order` missing** (`443cabe`): profile sections were
   not rendered; emitted ordered implemented sections
   `["top_ranks","historical"]` (avoids unimplemented section panels and
   the `Kudosu` null-field crash observed with a full default order).
3. **Profile score counts missing/unscoped** (`443cabe`): emitted real
   `scores_best_count`, `scores_first_count`, `scores_recent_count` and
   ruleset-scoped `scores_pinned_count` from the listing queries.
4. **Laboratory pointer/chord helpers** (`a6a2b9b`, `97f3eef`,
   `a81aa53`): lab-only `gui_probe` improvements; no client binary or
   normal installation was modified.

### Quality gates (final `verify/v0.5.0`)

- `cargo fmt --all -- --check` — **PASS**.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` — **PASS**.
- `cargo test --locked --workspace --all-features --no-fail-fast` — **PASS**: 868 tests across 85 suites.
- `NAGOYA_TEST_DATABASE_URL=… cargo test --locked -p nagoya-storage --all-features --no-fail-fast` — **PASS**: 83 tests across 10 suites (disposable PostgreSQL).
- `cargo build --locked --workspace --all-features --release` — **PASS**.
- `python3 -m unittest discover -s tools/client-lab/macos/tests` — **PASS** (42 tests); `tools/quality/tests` — **PASS** (3 tests); legacy provider `--self-test` — ok.
- NuGet audit/license check — **PASS** (BouncyCastle 2.6.2 MIT, ILLink.Tasks 10.0.10 MIT).
- gitleaks v8.24.3 (docker) — **PASS** (no leaks, 169 commits scanned). `cargo deny` unavailable locally (not installed); dependency graph unchanged.

Full matrix, evidence file names, reproduction commands and limitations:
[docs/verification/v0.5.0-in-app.md](v0.5.0-in-app.md).

## v0.4.3 final verification — `verify/v0.4.3` (2026-12-20/21 UTC)

Branch `verify/v0.4.3` based on latest `origin/main` (`5c74893`, which
already contains the merged `feat/v0.4.3` feature work and the separate
`research/client` merge). Verification/fix commits on this branch:
`4ab8f45` (stable replay download, stable mark-as-read, shared channel
read state), `ebd9c8e` (lab login panel settling), `1a4b44b` (Lazer
stable-presence bridge + user lookup endpoint), `73f2280` (macOS Lazer
lab helper), `524c120` (lab focus/login OCR robustness), `0fe13c8`
(user lookup integration test), `ac81099` (original skin fixture
generator), plus documentation. **No client implementation crate was
modified.** The lab-patched Lazer build is pinned ppy/osu @ `88a1332`
plus lab-test-only development-endpoint and process-local lab-CA commits
in the git-ignored `tools/client-lab/work/macos/lazer-src` tree; normal
TLS chain/hostname validation remains enforced. Host: MacBook Air Apple
M5, macOS 27.2.1, 16 GiB, Rosetta 2, Whisky 4.8.11 (Wine 11.19),
PostgreSQL 55433 (`nagoya_lab`), loopback TLS proxy 443, release Nagoya
server on 127.0.0.1:8080. Test accounts only (`labstable`,
`lablazer`); credentials/artifacts remain in the git-ignored lab root.

### Result summary (final, honest classification)

| Requirement / area | Result | Evidence |
|---|---|---|
| Stable actual client: live gameplay → Rijndael-256 provider → PostgreSQL → PB/leaderboard | **PASS** | Experiment `20261220-104948-v043-live-gameplay3`: actual Stable `b20261118.1` played synthetic map 91011 and submitted live online scores **235** (total 1398, accuracy 43.75 %, replay `235.osr` 1925 B) and **236** (total 360, accuracy 12.5 %, replay `236.osr` 1312 B); both HTTP 200 bancho.py-compatible charts; Rijndael provider decrypted actual client payloads; PostgreSQL rows `server_computed`, `competitive=t`, `client_kind=stable`, `replay_format=stable_osr`. Clean-map run `20261220-121404-v043-stable-9201` on synthetic set 9201/92011 (`Nagoya Lab Replay [Playback]`): live score **239** (total 360, accuracy 16.6667 %, replay `239.osr` 1453 B); actual song select rendered `Global Ranking` + `Personal Best #1 labstable Score: 360 (6x) 16.67 %`. |
| Stable actual client: replay retrieval/playback | **PASS** | In `20261220-121404-v043-stable-9201`, clicking results `Watch Replay` caused the proxy-observed request `GET /web/osu-getreplay.php?c=239&m=0&u=<redacted>&h=<redacted>` → HTTP **200**, 1453 bytes; the actual client entered `REPLAY MODE - Watching labstable play ...`. New endpoint implemented in `4ab8f45` from pinned bancho.py evidence. |
| Stable mark-as-read and shared read state | **PASS** (implementation/integration + Lazer actual-client shared state); Stable-triggered call **NOT TESTED** | `4ab8f45` implements `GET /web/osu-markasread.php` (bancho.py `Channel.read` contract) and shared `mark_conversation_read`; integration tests `web_integration` PASS. Lazer chat JSON now exposes top-level `last_read_id`/`last_message_id` and `current_user_attributes.last_read_id`; a Lazer-authored message auto-marks the sender read (DB row: `messages.id=15` in channel 1 from `lablazer`, `channel_members` user 5 `last_read_message_id=15`). A Stable client-triggered `osu-markasread.php` request was not observed in the lab window — NOT TESTED (not inferred). |
| Lazer actual client: gameplay → SignalR replay upload → `.osr` storage | **PASS** | Actual lab Lazer (pinned `88a1332` + lab-only patches) played synthetic maps and uploaded two replays: score **237** on 91011 (127919, accuracy 45.8333 %, 3×300 2×100 3 miss) and score **238** on 92011 (184080, accuracy 55.5556 %, 3×300 1×100 2 miss). Server log: `lazer replay uploaded and attached score_id=237 bytes=13317 frames=1208`; `score_id=238 bytes=9928 frames=1112`. DB rows `client_kind=lazer`, `replay_format=stable_osr`, `replay_key=237.osr`/`238.osr`; blobs exist in lab replay dir. |
| Lazer actual client: replay retrieval/playback | **PASS** | Fresh isolated client home `lazer-home-download` with no local score: Global leaderboard showed `#1 lablazer 184,080`; pressing F1 emitted `DownloadReplayRequest GET /api/v2/scores/238/download` → **200**, imported replay; pressing F1 again entered `ReplayPlayer`, displayed `Watching lablazer play Nagoya Lab Replay...`, and replay frames were processed. |
| Two simultaneous actual clients (Stable + Lazer) | **PASS** | `labstable` (Stable) and `lablazer` (Lazer) were online at the same time. After the presence defect fix (`1a4b44b`): shared `PresenceService` broadcasts bridge into the Lazer metadata hub, and `GET /api/v2/users/lookup/?ids[]=…` + `GET /api/v2/users/?ids[]=…` resolve online users. Lazer dashboard rendered `labstable Online` from `GET /api/v2/users/lookup/?ids[]=3&ruleset_id=0`; Stable polling received Lazer `USER_PRESENCE`/`USER_STATS` at 12:22:04Z and a Lazer-authored chat message at 12:39:22Z (`SEND_MESSAGE`, sender `lablazer`, DB message id 15 text `v０４３ーぁぜ２sたbぇー１`, `channel_members.last_read_message_id=15`). Before `1a4b44b`, Lazer “Currently online” was empty despite Stable online. |
| Server restart with both actual clients connected | **PASS** | Nagoya restarted at ~12:35 UTC while both clients were connected. Stable stayed alive, re-polled and completed PING/PONG cycles; Lazer metadata/spectator/notifications connections re-established; after reconnect the Lazer dashboard again showed `labstable Online` and Stable polling received the subsequent Lazer message 15. |
| Legacy cipher provider failure and recovery (live server) | **PASS** | Using live server + captured actual Stable request fixture `fe291e00a0cb.json` (3456 B, multipart boundary `-----------------------------28947758029299`): helper missing → HTTP **503**; helper restored → HTTP **200** `error: no` (duplicate, decrypt succeeded, fresh helper pid spawned); live helper killed → HTTP **503**; next request spawned a fresh helper → HTTP **200** `error: no`; helper binary restored; PostgreSQL still had the single stable 92011 row (no duplicate side effect). |
| Skin interoperability research | **PASS** (separate report; audio/mania gaps) | Original fixture generator + actual Stable/Lazer marker captures are recorded in `docs/verification/client-skin-conformance.md` with fixture `.osk` SHA-256 hashes and per-fixture PASS/FAIL/BLOCKED/NOT TESTED. Actual outcomes include SD/HD selection evidence, animation gap prefix stop (frame 3 unused) in both clients, transparent suppression in both, malformed fallback/no crash in both, future version loads, duplicate combo-color divergence and decimal `AnimationFramerate` rejection difference; F05 audio is BLOCKED/NOT TESTED and F06 mania actual gameplay is NOT TESTED. |
| Research policy | **PASS** | Original deterministic PNG/WAV fixtures only (`tools/client-lab/scripts/make-skin-fixtures.py`); no extracted/redistributed proprietary assets or client UI reproduction; client binaries/screenshots stay git-ignored. |

### Defects found and fixed during final verification

1. **Missing Stable replay download / mark-as-read** (`4ab8f45`):
   `osu-getreplay.php` (authenticated online Stable replay bytes,
   model/score validation, honest 400/404/503) and
   `osu-markasread.php` (validated channel target, shared social read
   state). Integration-tested in `web_integration.rs`.
2. **Shared read state not exposed to Lazer chat** (`4ab8f45`):
   `last_read_id`/`last_message_id`/`current_user_attributes.last_read_id`
   derived from `channel_members.last_read_message_id`; sending a message
   updates the sender's read marker. Verified by integration tests and
   live Lazer-authored message 15.
3. **Stable presence invisible to Lazer** (`1a4b44b`): shared presence
   events were not bridged into the Lazer SignalR metadata hub, so the
   actual Lazer dashboard showed no online Stable user. Added bounded
   presence-event bridge with lag resynchronization and unit coverage;
   actual Lazer dashboard then resolved `labstable Online`.
4. **Lazer user lookup endpoint missing** (`1a4b44b`):
   `GET /api/v2/users/lookup/?ids[]=…` and `GET /api/v2/users/?ids[]=…`
   (authenticated, bounded ≤50 IDs, restricted accounts omitted, honest
   subset; unit + integration test `0fe13c8`). Actual dashboard
   `Currently online` resolved user 3.
5. **Laboratory robustness** (`ebd9c8e`, `524c120`, `73f2280`,
   `ac81099`): settled login panel/username verification, focus raises
   target windows (macOS AXRaise), moves skinned cursor off login fields
   before OCR, added Lazer helper, and added the deterministic skin
   fixture generator. Also switched the host input source back to
   ABC/US during this hermetically isolated lab run after macOS
   Kotoeri had been selected by the desktop session; this was a host
   input-layout reset, not a client or server change.

### Quality gates (final `verify/v0.4.3`)

- `cargo fmt --all -- --check` — **PASS**.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  — **PASS**.
- `cargo test --workspace --all-features` — **PASS**: 472 tests across
  52 suites (one pre-existing timing-sensitive
  `beatmap_discovery::leaderboard_reflects_submitted_scores_and_personal_best`
  failure observed once in an early run; passed standalone and in the
  clean full rerun).
- `NAGOYA_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55433/nagoya_test_v043_final
  cargo test -p nagoya-storage --all-features` — **PASS**: 76 tests
  across 9 suites against disposable PostgreSQL database.
- `cargo build --workspace --release` — **PASS**.
- `python3 -m unittest discover -s tools/client-lab/macos/tests` —
  **PASS**: 42 tests.
- `tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider
  --self-test` — `self-test ok`.

### Honest limitations (final v0.4.3)

- Audible audio verification remains **NOT TESTED/BLOCKED** (no
  calibrated loopback audio capture in the lab); skin F05 hitsound
  identity/audibility and corrupt-WAV playback are **NOT TESTED**.
- Skin F06 mania actual-client gameplay (repeated `[Mania]` sections,
  column/note rendering) is **NOT TESTED** (no original mania beatmap
  driver run in this window); its package import was observed only.
- Stable client-triggered `/web/osu-markasread.php` was **NOT TESTED**;
  the endpoint is integration-tested and shared read state was observed
  from the actual Lazer sender's auto-read marker.
- Live spectating remains out of scope; `lzma-rs` is literal-only;
  multi-hour soak and Ubuntu VPS execution remain follow-up runs with
  the portable script.
- Skin fixture `hitcircle@2x` color was occluded by the diagnostic
  filled approachcircle at 1×; SD-vs-HD selection is proven by HD-only
  approachcircle/cursor but hitcircle-specific HD pixel identity is
  **NOT TESTED** (details in the skin conformance report).
- Wine-side stable startup still intermittently reports
  `Unsupported operating system` / startup access violations; the lab
  only acknowledges the modal through normal GUI clicks and never
  disables it.



## v0.4.3 initial branch verification (earlier 2026-12-20 run; superseded by final section above)

> **Historical note:** this section records the earlier run in which the
> host display session became locked before actual-client re-verification
> and the lab-patched Lazer endpoint was not yet built. Its BLOCKED /
> NOT TESTED rows for live Stable submission, Lazer replay upload,
> two-client presence/chat and restart recovery were superseded by the
> **v0.4.3 final verification** section above (`verify/v0.4.3`). Keep
> this section as history of the initial run and its operational soak
> measurements.

Branch: `feat/v0.4.3` from `v0.4.2` (`03f878f`) (later merged into
`origin/main` `5c74893`; final verification is on `verify/v0.4.3`). Server commits on the
branch: `78a5fc9` (policy), `ebb8cb3` (legacy provider), `bdc791d` /
`7e06442` (stable submission + observed client header fix), `cf70b46`
(spectator replay transport), `04521f1` (macOS lab provider/replay
classification), `042a92d` (portable soak + provider recovery test),
plus documentation commits. Host: MacBook Air Apple M5, macOS 27.2.1,
16 GiB, Rosetta 2, existing macOS Stable laboratory (`tools/client-lab/
work/macos`, Whisky 4.8.11 / Wine 11.19, PostgreSQL 55433, TLS proxy
443). No system trust/DNS changes; no client binaries/assets/credentials
committed.

### Result summary (honest classification)

| Area | Result | Evidence |
|---|---|---|
| Engineering policy (Rust-first, not Rust-only) | **PASS** (documented) | AGENTS.md §5, ADR-0005 amendment; non-Rust dependency checklist in ADR-0013 |
| Legacy Rijndael-256 provider | **PASS** | `tools/legacy-crypto-provider` NativeAOT self-test (published Gladman vector); `nagoya-legacy-crypto` 8 tests (independent CBC KAT from Bouncy Castle Java 1.87, bad padding, bounds, concurrency, missing helper, timeout kill + recovery); helper has no network/DB access, bounded 64 KiB, 2 s timeout |
| Stable submission endpoint | **PASS** (integration + captured actual-client request accepted) | `stable_score_submission.rs` 3 tests; captured actual-client POST (fixture `0dde4fc85efa`, 2026-12-20T09:25:36Z) accepted with HTTP 200 charts, PostgreSQL row 232 (`stable`, `server_computed`, total 450, accuracy 18.75, `competitive=true`, `stable_osr`, replay 2294 B); duplicate → `error: no`, no second row |
| Stable actual client: live gameplay → fixed endpoint → DB | **BLOCKED** (host display session locked) | Actual client gameplay/import/metadata/results/login PASS in `20261220-092400-v043-gameplay-suite` (mouse counts 300:1 100:1 50:1, captured submission POST); pre-fix endpoint returned empty 200 (bug fixed in `7e06442`). Subsequent GUI attempts (`093027`, `093541`) hit known intermittent Wine `AccessViolation` startup crashes; host GUI probe then reported `frontmost_app=loginwindow` + `Display 1 Shield` (locked screen), so no further GUI input was possible. No bypass attempted. |
| Lazer replay transport (SignalR spectator) | **PASS** (synthetic integration + portable soak) | `spectator_replay.rs`: negotiate → WebSocket → handshake → positional Begin/Send/End (including MessagePack-CSharp DateTimeOffset timestamp extension) → HTTP score PUT → `ReplayService` attach → authenticated download of valid `.osr`; token ownership rejection, oversized bundle error, honest live-spectating error; soak script upload/download + reconnect; `lzma-rs` blocks independently decoded with Python `lzma FORMAT_ALONE` |
| Lazer actual client: gameplay → replay upload → retrieval/playback | **BLOCKED / NOT TESTED** | No lab-patched lazer build/endpoint on this macOS host (installed `osu!.app` is production-endpoint; host display locked); previous v0.4.0/v0.4.1 actual Lazer gameplay/submission evidence remains historical, v0.4.3 replay path not driven with actual binary |
| Two-client interoperability (Stable + Lazer same instance) | **BLOCKED / NOT TESTED** (actual); integration PASS | Workspace cross-client integration suite (`social_cross_client.rs`, social/moderation tests) PASS; previous v0.4.2 actual Stable social and v0.4.1 actual Lazer chat evidence remains historical; current simultaneous actual-client run blocked by locked display / no lab-patched Lazer endpoint |
| Restart recovery | Integration **PASS**; actual v0.4.3 **NOT TESTED** | `restart_recovery.rs` and storage suites pass; soak reconnect upload PASS; previous actual Stable (v0.4.2) and actual Lazer (v0.4.1) restart recovery remains historical; no new actual-client restart run due host blocker |
| Social and moderation operations | Integration **PASS** (regression) | `cargo test --workspace --all-features`: 466 passed / 52 suites; PostgreSQL-gated: 76 passed / 9 suites (disposable `nagoya_test_v043`); Python macOS lab tests 42 passed |
| Operational hardening | **PASS** (measured) | Two reproducible soak runs (below); provider failure/recovery test; SIGTERM graceful exit 0 |
| Research branch inspection | **PASS** (reviewed, nothing merged) | Published `origin/research/client` (b189272; separately merged to `origin/main` in d4d8d33) inspected: `docs/research/client/stable-behavioral-study.md` contains no verified finding contradicting/needing adoption for this milestone. Requested `research/stable-protocol` branch was not present at `git ls-remote`. Nothing from research branches was merged. |

### Stable score submission evidence detail

1. **Actual client request captured**: experiment
   `20261220-092400-v043-gameplay-suite` ran actual Stable
   `b20261118.1`, imported synthetic `9101.osz`, played with real
   CGEvent input, reached results, and POSTed
   `/web/osu-submit-modular-selector.php` (fixture `0dde4fc85efa`,
   4297 bytes; second POST `a55a50723d7c`, 3628 bytes). The request
   multipart fields (`x=0`, `ft=0`, `score` base64, `fs`, `bmk`,
   `c1`, `st`, `pass`, `osuver=20261118`, `s`, `i`, `iv=32-byte
   base64`, `score` replay 1620/2294 bytes) were decrypted locally with
   an independent Bouncy Castle Java 1.87 check to confirm the 18-field
   payload exactly (score fields: beatmap MD5 `53f01e0d…`, username
   `labstable`, checksum, counts 1/1/1/0/0/5, score 450, combo 2,
   `False`, grade `D`, mods 0, `True`, mode 0, client time,
   `20261118`). The actual client did **not** send the reference
   `token` header; Nagoya now accepts its absence (bounded if present).
2. **Bug found & fixed**: the first fixed run returned empty HTTP 200
   because of the strict `token` header requirement; fixed in
   `7e06442` and covered by the integration suite.
3. **Captured-request acceptance through the real server**: with a
   synthetic online Stable session for `labstable` (test credential from
   git-ignored lab secrets) and the captured actual client body POSTed
   to `127.0.0.1:8080`, Nagoya answered **200** with a 707-byte
   bancho.py-compatible charts body (`beatmapId:91011|…|chartId:beatmap|
   …|chartId:overall|…`). PostgreSQL `scores` row:
   `id=232 user_id=3 beatmap_id=91011 submission_key=5e7d8510… client_kind=stable
   total_score=450 accuracy_percent=18.75 accuracy_source=server_computed
   competitive=t replay_format=stable_osr replay_key=232.osr`;
   `lab/replays/232.osr` is 2294 bytes. A repeat POST returned
   `error: no` with no duplicate row. The lab still contains the two
   explicitly lab-seeded leaderboard rows (100000/123456) used for
   separate leaderboard rendering evidence; the new online row is
   separate from those seeds.
4. **Limitation**: a fully live post-fix actual-client
   gameplay→results→submission→client leaderboard refresh could not be
   repeated because the host display session locked (GUI probe:
   `loginwindow` + `Display 1 Shield`) and Wine startup crashes were
   observed before that; classed **BLOCKED (environment)**, not FAIL.
   The reproducible procedure is in `docs/manual-verification.md` for a
   future unlocked session.

### Lazer replay transport evidence detail

- Integration test `crates/nagoya-lazer-gateway/tests/spectator_replay.rs`
  covers both the full flow and another-user token rejection.
- Stored `.osr` layout verified by unit tests and offline inspection of
  `lab/replays/29.osr`: ruleset 0, version 30000019, beatmap MD5,
  username, score hash, counts/score/combo/perfect/mods, empty health
  graph, .NET UTC ticks, LZMA replay block (decoded to
  `1000|64|192|1,…, -12345|0|0|0`), legacy online id `-1`, LZMA
  `LegacyReplaySoloScoreInfo` JSON
  (`online_id=29, mods=[], statistics={great:40}, maximum_statistics={great:40},
  rank=X, user_id=5, total_score_without_mods=1000000, pauses=[]`).
- **Actual-client gap**: the macOS host has no lab-patched lazer build
  and the display is locked; actual-client replay upload/retrieval/play
  is **NOT TESTED/BLOCKED**. No compatibility claim is promoted from
  synthetic evidence.

### Operational measurements (2026-12-20, UTC)

Tooling: `tools/client-lab/scripts/soak_test.py` (stdlib only; portable
to the Ubuntu VPS), release binary (`cargo build -p nagoya-server
--release`), local PostgreSQL 55433 (`nagoya_lab`), local synthetic map
`91011` (`53f01e0d…`), test account `lablazer`. Server started on
loopback `18082` with `NAGOYA_SCORE_TOKEN_TTL_SECS=5`,
`NAGOYA_MAINTENANCE_INTERVAL_SECS=1`, local replay dir.

Long run (128 submissions, 16 workers, 16-way duplicate race, 12 replays
× 60 frames, 30 s idle polling):

| Metric | Measured |
|---|---|
| Concurrent submissions | 128/128 HTTP 200, 128 unique ids, 0 errors, 0.139 s wall |
| Duplicate-token race | 16/16 HTTP 200, 1 unique score id, 0 errors |
| Replay uploads | 12/12 PASS; each download 682 B, valid `.osr` header; replay dir 0 → 12 files / 8184 B (+ reconnect file → 13 / 8567 B) |
| Reconnect after dropped WebSocket | PASS (fresh connection uploads same token, download 200, >32 B) |
| Score-token expiry (TTL 5 s) | submit after expiry → HTTP 404 PASS; maintenance log `expired score tokens expired=1` |
| Idle polling | 30 GET `/api/v2/me` over 30 s, 0 errors |
| RSS (sampled) | 30,474,240 B start → 33,062,912 B after scores → 33,570,816 B after replays → 11,517,952 B end (allocator release; ~30–34 MB peak sampled) |
| File descriptors | 15 → 21 → 21 → 21 |
| DB connections (shared database) | 11 → 17 → 17 → 17 (includes the other lab server instance; pool cap is 8 per instance) |
| Graceful shutdown | SIGTERM → exit code 0, log `nagoya server stopped`; no data loss of committed rows |
| Provider failure/recovery | Rust test: timed-out helper killed, next request spawns fresh helper and decrypts KAT PASS; missing helper → unavailable |

Short run (32 submissions, 8 workers, 8 replays × 30 frames, 5 s idle)
also PASS with 0 errors (32 unique ids; duplicate race 8/8 one id;
replay files 8 / 4295 B; token expiry 404; SIGTERM exit 0). Earlier
v0.4.1 REST load baseline (230–245 req/s, RSS ~90 MB, 4-core Ubuntu lab)
is retained in the v0.4.1 section; figures here describe this Apple M5
host only. Limitations: short-duration measurements (not multi-hour
soak), single host/loopback, shared DB, no VPS execution yet.

### Quality gates (branch)

- `cargo fmt --all -- --check` — PASS
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  — PASS
- `cargo test --workspace --all-features` — PASS, 466 tests across 52
  suites
- `NAGOYA_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55433/nagoya_test_v043
  cargo test -p nagoya-storage --all-features` — PASS, 76 tests across 9
  suites (disposable DB)
- `cargo build --workspace --release` — PASS
- Python macOS lab unit tests — PASS, 42 tests
- `tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider
  --self-test` — `self-test ok`

### Honest limitations added by v0.4.3

- Live actual Stable submission GUI re-run after fix blocked by locked
  host display / intermittent Wine startup crashes.
- Actual Lazer replay upload/retrieval/playback and simultaneous
  two-actual-client verification not tested on this host.
- Live spectating remains out of scope; `lzma-rs` encoder literal-only;
  long-duration soak/VPS run is a follow-up using the portable script.
- Research branch requested as `research/stable-protocol` was not
  published at verification time; only `research/client` was present and
  was reviewed without merging.

---

## v0.4.2 macOS Stable laboratory verification (2026-12-20, UTC)

Tooling: `tools/osu-stable-opener-macos/` and
`tools/client-lab/macos/` (see their READMEs and ADR-0012). Client-
runtime artifacts and credentials live under the git-ignored
`tools/client-lab/work/macos/`; nothing proprietary is committed.
Server commits since v0.4.1: `411538c` (stable filename resolution in
the local beatmap provider), `b832fb6` (stable web endpoints + avatar
host), `38b8b82` (category-specific PostgreSQL leaderboard ordering +
personal-best rank), `ffe2a2c` (restore presence/chat routing for
persisted sessions after restart), `0074ae2` (clippy), plus laboratory
tooling `caca562`/`213734b`.

### Host environment (macOS)

| Item | Value |
|---|---|
| Host | MacBook Air, Apple M5 (arm64, 10 CPUs), 16 GiB unified memory, local Aqua session |
| OS | macOS 27.2.1 (Darwin 27.2.0), Rosetta 2 installed |
| Display / audio | Built-in 2560×1664 Liquid Retina, Metal 4; default output JBL Go 5 (Bluetooth) + built-in devices |
| Wine runtime | Whisky 4.8.11 engine = Wine **11.19** (CrossOver sources + macOS patches), pinned SHA-256 `3eaf9e3679942b614ad7360ee99edbdb4fd4e053653d1adefa680b3d4307b852`; isolated WoW64 prefix with .NET 4.8 + native GDI+ |
| Client | actual osu!stable `Stable40`, build `b20261118.1`; `osu!.exe` SHA-256 `512b7f90…`; binaries staged from an authorized local install, no assets |
| Server | Nagoya `release` build from the v0.4.2 tree (server code through `ffe2a2c`; lab tooling `213734b`), PostgreSQL 16.15 local disposable cluster port 55433, local synthetic beatmap sets 9001 and 9101 |
| Network lab | Docker/OrbStack-published TLS proxy `127.0.0.1:443` + `[::1]:443` → container adapter; per-prefix lab CA trust only; isolated prefix Windows hosts mapping to IPv4 loopback |
| Permissions | Accessibility and Screen Recording available to the lab helper; no system trust/DNS/hosts changes |

Environment investigation and sources: `docs/verification/macos-stable-environment.md`.

### Acceptance / evidence table

| # | Operation | Result | Evidence |
|---|---|---|---|
| 1 | Cold launch and startup phases | **PASS** (3/3 cold runs) | `qualify --runs 3 --login`: all 3 overall PASS; opener phases loading → main_menu; intermittent Wine-side AccessViolation startup exits retried within bounded attempts |
| 2 | Updater / force-repair state | **PASS** | No `.require_update`/force-repair mode on launch (stale marker cleared each attempt); updater reported `NoUpdate`; audit distinguishes interleaved official updater/asset sockets from lab Bancho traffic |
| 3 | Unsupported-OS warning modal | **PASS** | detected via native window title; acknowledged via normal GUI click on OCR-located OK; dismissed; `modals.jsonl` + `modals/*.png` record warning/OCR/coordinates/readiness re-evaluation; readiness stayed blocked until dismissal; restriction not bypassed/disabled |
| 4 | Main menu reached + rendering | **PASS** | main window `osu!` observed; window screenshot non-black/high color variance; OCR detects main menu/login panel texts (`Guest`, `Click to sign in!`, `SIGN IN`, `Username`, `Password`, `Sign In`) |
| 5 | Mouse + keyboard input to actual client | **PASS** (GUI interaction) | normal CGEvent focus/click + physical-key input dismissed modal, filled `Username=labstable` and password field, clicked `Sign In`; dedicated `--input-test` classification not run |
| 6 | Login success | **PASS** | `experiment --name login8 --login` (`20261220-061611-login8`): `POST c.localhost /` → 200, login reply `USER_ID=3`; `notifications=["Welcome to Nagoya."]`, protocol version 19, privileges, channel info, main-menu icon, friends list, silence-end, presence/stats |
| 7 | Login failure | **PASS** | `experiment --name login-failure --login-wrong-password` (`20261220-062830-login-failure`): `USER_ID=-1`, notification `Nagoya: Incorrect credentials`; classified expected failure |
| 8 | Session establishment | **PASS** | PostgreSQL `sessions` row created for user 3 client_kind `stable`; token persisted; subsequent polls authenticated |
| 9 | Ping/pong + polling | **PASS** | 15 s logged-in run: 47 client PING packets / 47 server PONG packets over HTTP transport, all 200 |
| 10 | User stats / presence packets | **PASS** (packet + peer observed) | login response contains USER_PRESENCE + USER_STATS; channel/status request response includes USER_STATS; social suite: actual client polling decoded peer `USER_STATS action=2` for `labpeer`, and peer observed actual client logout (`USER_LOGOUT`) + re-login presence (`USER_PRESENCE`/`USER_STATS`) |
| 11 | Channel discovery + auto-join + join/part | **PASS** | login response CHANNEL_INFO #osu/#japanese + CHANNEL_INFO_END; client sent `CHANNEL_JOIN #osu`; social suite: actual client `/join #japanese` sent packet 63 + DB membership and `/part` sent packet 78 + DB removal (`20261220-080959-social-suite3`) |
| 12 | Friends list / add / remove | **PASS** | FRIENDS_LIST sent in login response; social suite: `/addfriend labpeer` packet 73 + PostgreSQL row, `/delfriend labpeer` packet 74 + row removed; after logout/re-login `/web/osu-getfriends.php` returned 200 body `4` and the persisted friend row survived |
| 13 | Chat delivery (peer → actual client) | **PASS** | `core-ops2`: `labpeer` logged in over Bancho HTTPS via lab proxy, joined `#osu`, sent public message; actual client's subsequent polling response decoded SEND_MESSAGE with matching sender/text; social suite also verified post-restart peer message delivery |
| 14 | Chat client → server (actual client authored) | **PASS** | social suite: actual client authored public `#osu` message (packet 1, DB persisted, OCR rendered, peer received SEND_MESSAGE) and a private message to `labpeer` (packet 25, DB persisted in PM channel, OCR rendered, peer received SEND_MESSAGE) |
| 15 | Logout / re-login via actual client UI | **PASS** | social suite: Options → Sign Out click sent packet 2, session revoked in PostgreSQL, signed-out login UI rendered, peer observed `USER_LOGOUT`; re-login succeeded (`USER_ID=3`), friend row remained, peer observed re-login presence |
| 16 | Server restart recovery | **PASS** | `core-ops2`: Nagoya stopped/restarted mid-session; client stayed alive and received 24 Bancho 200 responses after restart; social suite restart step (`18824→22690`) kept client alive, delivered peer chat after restart and persisted message row; `ffe2a2c` restores persisted-session presence/chat routing on the next poll |
| 17 | Endpoint audit (args/DNS/Host headers/external traffic) | **PASS** | `network/audit.json`: launch args `["-devserver","localhost"]`; lab names resolve loopback; Host headers observed `osu.localhost`, `assets.localhost`, `c.localhost`, `a.localhost` (`b.localhost` in gameplay); `u`/`h`/`ch`/`us`/`ha`/`p`/`pass` query values + `osu-token`/credentials redacted; one un-intercepted official Cloudflare endpoint recorded separately from lab Bancho login POST; proxy rejects unknown hosts |
| 18 | Audio playback | NOT TESTED | output device detected by doctor/lab; automated audible verification unavailable — manual listening check required (marked NOT TESTED in gameplay suite) |
| 19 | Stable web endpoints (actual client) | **PASS** | `bancho_connect.php` 200 empty; `osu-getfriends.php` 200 body `4`; `osu-getbeatmapinfo.php` 200 line `0\|91011\|9101\|53f01e0d30c8ef99acf46f4374dd9058\|1\|S\|N\|N\|N`; `osu-osz2-getscores.php` 200 seeded rows; avatar `a.localhost/{id}` honest 404 (no operator avatar dir configured) |
| 20 | Synthetic beatmap import + metadata | **PASS** | gameplay suite (`20261220-082659-gameplay-suite4`): original `9101.osz` (8 center circles, `start_ms=8000`, `interval=2000`, `countdown=0`, sha256 `905dd24e…`) imported through `osu!.exe C:\lab_import\9101.osz`; actual client rendered title/mapper/length 00:22/BPM 120/Objects 8/Circles 8/CS4 AR6 OD6 HP6/star rating/Clockwork |
| 21 | Leaderboard retrieval (actual client) | **PASS** | `osu-osz2-getscores.php` returned 200 with Stable-partition rows; actual client rendered `labpeer 123,456 (8x)` and `labstable 100,000 (8x)` in song select. **These rows are lab-seeded synthetic PostgreSQL data, explicitly not online client score submissions.** |
| 22 | Gameplay rendering / mouse + keyboard input / completion / results | **PASS** | mouse run (real CGEvent clicks) reached results screen score 2440 / `100 1x`; keyboard run (held Z key taps, 75 ms hold, 8 objects) reached results screen score 3851 / `300 8x 100 0x 50 0x` / 8 combo / 100.00%; screenshots `gameplay-mouse-*`, `gameplay-keyboard-*` and `gameplay-result.json` |
| 23 | Stable score submission | **BLOCKED** | actual client sent `POST /web/osu-submit-modular-selector.php` → 404 and displayed "Score submission is disabled"; Rijndael-256 blocker retained after v0.4.2 crates.io re-evaluation (docs/protocol/score-submission.md; ADR-0005) |

### Verified flow and fixes discovered during macOS bring-up

1. Stock/Kegworks Wine 9.0 and Gcenx Wine Staging 11.23 crashed the
   current client's mixed-mode initializer on this host; the pinned
   Whisky 4.8.11 (Wine 11.19 + CrossOver patches) runtime reached the
   main menu, rendered and logged in.
2. The startup `Unsupported operating system` modal blocked launch
   readiness and login interaction. The lab now detects this exact
   window, acknowledges it via normal GUI click on OK (OCR-located,
   Accessibility/focus-aware), records the warning as evidence, and
   re-evaluates readiness; modal blocking is classified separately from
   startup crashes and loading/updater stalls.
3. A stale `.require_update` force-repair marker caused the updater
   child to relaunch without `-devserver` (audited with Wine `+process`:
   child cmdline `"C:\osu!\osu!.exe"`), sending traffic to official
   endpoints instead of Nagoya. The opener now removes that transient
   marker before each attempt; audit after the fix shows `-devserver
   localhost` reached the lab proxy.
4. Proxy/audit fixes: support both IPv4/IPv6 loopback mappings for
   `*.localhost`, cap proxy TLS at 1.2 for Wine 11.19 GnuTLS, forward
   `Content-Length` to the upstream gateway (without it login bodies were
   truncated → malformed-login `-1`), decode notification/message/login
   reply packets, and redact `u`/`h`/`ch` query parameters.
5. Observed stable web 404s at first: `/web/bancho_connect.php`,
   `/web/osu-getfriends.php`, `a.localhost/{user_id}`, plus later
   observed `/web/osu-getbeatmapinfo.php` and
   `/web/osu-osz2-getscores.php`; `/web/osu-getseasonal.php` and
   `/menucontent.json` returned 200 from Nagoya. The missing stable web
   contracts were then implemented in `b832fb6` (shared services,
   filename resolution from `411538c`, category-specific Stable
   leaderboard ordering + personal-best rank in `38b8b82`) and
   re-verified with the actual client. Remaining observed but
   unimplemented endpoints (`/web/osu-markasread.php`, `/web/lastfm.php`,
   `/web/osu-rate.php`) answer honest 404s and are not part of the core
   social/gameplay acceptance flow.
6. Persisted-session restart recovery (`ffe2a2c`): PostgreSQL sessions
   survived a Nagoya restart while presence and the social router were
   process-local; the next client poll now restores ephemeral presence
   and router registration, so post-restart presence/chat delivery
   works. Laboratory runs also stop any leftover managed client before
   restarting Nagoya so a still-polling old session cannot re-register
   stale presence and suppress join/leave broadcasts for the fresh login.
7. Actual-client input findings for gameplay: Stable gameplay polls key
   state per frame (UI buttons saw discrete key events, but 15 ms taps
   were missed); the GUI probe timeline now supports bounded key hold
   durations and keyboard runs use 75 ms Z holds/90 ms taps. Results
   screen score/hit-count OCR can split/misread stylized digits
   (`Scorc`, `737 12345`), so classification parses grouped digits and
   waits for the results screen to settle; failed-play screens are
   explicitly distinct from passed results. The synthetic 9101 map puts
   all 8 circles at the playfield center with no countdown.
8. Proxy observability hardening: fixtures are captured for observed
   `osu.localhost/web/*` and `a.localhost/*` requests, server packet
   decoding covers `USER_STATS`/`USER_PRESENCE`/`USER_LOGOUT`/messages,
   and `us`/`ha`/`p`/`pass`/`ch` query parameters join `u`/`h` in the
   default redaction set; the trace size cap was raised to 64 MiB.

### Reproducibility

See `tools/osu-stable-opener-macos/README.md` and
`tools/client-lab/macos/README.md`. Key commands (work artifacts stay in
`tools/client-lab/work/macos/`):

```sh
cargo run -p osu-stable-opener-macos -- setup --client-dir <authorized-local-osu!>
python3 tools/client-lab/macos/lab.py up
python3 tools/client-lab/macos/lab.py experiment --name login8 --login --duration-secs 15
python3 tools/client-lab/macos/lab.py experiment --name core-ops2 --login \
  --peer-message "nagoya macos lab hello" --restart-server-delay 5 --duration-secs 20
python3 tools/client-lab/macos/lab.py experiment --name login-failure --login-wrong-password --duration-secs 5
python3 tools/client-lab/macos/lab.py experiment --name social-suite --social-suite \
  --duration-secs 10 --launch-timeout-secs 120 --attempts 5
python3 tools/client-lab/macos/lab.py experiment --name gameplay-suite --gameplay-suite \
  --duration-secs 10 --launch-timeout-secs 120 --attempts 5
python3 tools/client-lab/macos/lab.py qualify --runs 3 --login --duration-secs 10
python3 tools/client-lab/macos/lab.py down
```

Executed suites for this report:
- Social interoperability: `work/macos/experiments/20261220-080959-social-suite3/`
  (`social-result.json` overall PASS, all 12 criteria PASS; sanitized
  evidence `logs/social-evidence.json`, screenshots, fixtures/trace).
- Gameplay/leaderboards: `work/macos/experiments/20261220-082659-gameplay-suite4/`
  (`gameplay-result.json` core criteria PASS, audio NOT TESTED, score
  submission BLOCKED; sanitized `logs/gameplay-evidence.json`).

### Honest status

macOS runtime, modal handling, login success/failure, session,
polling/ping-pong, stats/presence packets, channel discovery/auto-join
and join/part, friends list/add/remove, client-authored public and
private chat, peer→client chat, explicit logout/re-login, peer-observed
presence, server-restart recovery, synthetic beatmap import/metadata,
Stable leaderboard retrieval (lab-seeded synthetic rows), gameplay
rendering, mouse + keyboard gameplay, completion and results screens,
and the observed stable web/avatar endpoints are **actual-client
verified** on macOS. Remaining items: audible audio playback is
**NOT TESTED** (manual listening required); stable score submission is
**BLOCKED** by the documented Rijndael-256/ADR-0005 limit (v0.4.2
re-evaluation retained the blocker); observed non-core endpoints
(`osu-markasread.php`, `lastfm.php`, `osu-rate.php`) remain honest
404s. These limitations are documented in `docs/compatibility.md` and
`CHANGELOG.md`; v0.4.2 releases with them explicit.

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

## v0.4.1 verification (2026-12-20, UTC) — Gameplay Integrity & Reliability

Server commits: `9eac507` (judgement-weight accuracy recomputation,
migration 0008), `0b9f1cd` (persistent score tokens, migration 0009,
ADR-0010), `37df6bc` (mark-as-read, migration 0010), `19dd85d`
(ranking recalculation), `f209219` (replay service + download
endpoint, ADR-0011), `32c81b5` (maintenance task). Same host
environment as the v0.4.0 section (table above); lab PostgreSQL
`nagoya_lab` on 127.0.0.1:55433; migrations 0008/0009/0010 applied
cleanly. Test account `v041test` (user_id 8) created via the CLI for
REST-level checks; the actual client ran as `lablazer` (user_id 4).

### Acceptance tests

| # | Operation | Result | Evidence |
|---|---|---|---|
| 1 | Cold startup + login | PASS (regression) | actual client (running since the v0.4.0 session) reconnected to the redeployed v0.4.1 server: notifications WS 200 + tunnel, chat channels/updates 200 |
| 2 | Metadata hub connection | PASS (regression) | `OnlineMetadataClient connected!` count 5→6→7 across two server restarts; proxy log negotiate 200 + WS tunnel |
| 3 | Two-client presence display | NOT TESTED | no second actual client driven this session (remaining work) |
| 4 | Beatmap discovery + metadata | PASS (regression) | lab set 9001 / diff 90011 served and rendered as in v0.4.0 |
| 5 | Gameplay completion | PASS | manual XTEST play via `tools/client-lab/scripts/play.py`: 40/40 GREAT, SS, 100.00%, PP 16, #1 — screenshot `work/logs/v041-results.png` |
| 6 | Score token creation | PASS | actual client requested a token after gameplay; token row persisted in PostgreSQL (`score_tokens`, state transitions observed) |
| 7 | Score submission | PASS | `PUT /api/v2/beatmaps/90011/solo/scores/5119752956627359603` → **200** (proxy log 02:48:50) |
| 8 | Server-side accuracy validation | PASS | DB score id 2: `accuracy_source=server_computed`, competitive=true, `statistics_json`/`maximum_statistics_json` = `{great:40,…}` — **confirms the actual client submits `maximum_statistics`** exactly as ppy/osu @ `88a1332` predicts; conservation + grade checks passed on real data |
| 9 | PostgreSQL persistence | PASS | scores 1–3 present; token row `state=consumed score_id=2`; all v0.4.1 scores `server_computed` + competitive |
| 10 | Personal best retrieval | PASS (regression) | results screen shows PB #1 (screenshot `work/logs/v041-results.png`) |
| 11 | Leaderboard updates | PASS (regression) | global leaderboard rendered in the client after submission |
| 12 | Replay upload + retrieval | NOT TESTED (upload) / PASS (honest download) | spectator-hub upload transport not implemented; `GET /api/v2/scores/{id}/download` without a replay → honest **404**, `has_replay=false` in the submission response (verified live); the 200 path is integration-tested with MD5 re-verification |
| 13 | Server restart during a pending submission | PASS | token created → server killed + restarted → submit with the **pre-restart token** → **200**, score id 3, ranked=true, accuracy=1.0 (persistent tokens verified live) |
| 14 | Safe retry after restart | PASS | idempotent retry with the same token → 200, **same score id 3** (no duplicate); expired token (expiry forced via SQL) → **404** |
| 15 | Bidirectional realtime chat | PASS (regression) | REST-posted messages appeared live in the client's #osu overlay — screenshots `work/logs/v041-chat.png`, `v041-chat2.png`; history survived both restarts |
| 16 | Mark-as-read behavior | PASS (REST) / NOT TESTED (client-triggered) | `PUT …/mark-as-read/{id}` → **204** (was 404 in v0.4.0); DB: `channel_members.last_read_message_id=7` for user 8. The actual-client-triggered call was not observed this session (the client considered the channel read) |
| 17 | Reconnection without duplicate state | PASS | client survived two server restarts: chat ack 200, metadata hub reconnect, no duplicate channels/messages/scores |

### Notes

- Quality gates at each v0.4.1 commit: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `cargo test --workspace --all-features` (374 passed), live PostgreSQL
  tests (75 passed, `NAGOYA_TEST_DATABASE_URL` against the lab instance).
- Secrets redacted: lab passwords and tokens appear only in the
  git-ignored `tools/client-lab/work/` directory, never in this report.

### Measured operational results (synthetic load, 2026-12-20)

Reproducible generator: `tools/client-lab/scripts/load_test.py`
(configuration via environment variables; no hardcoded secrets).

- **Host**: the lab host from the table above (Ubuntu 24.04.4 LTS
  x86_64, 4 cores / 4 GiB RAM); Nagoya release build + PostgreSQL
  (Docker) + load generator all on the same host, loopback HTTP
  (no TLS proxy in the load path).
- **Workload**: 8 concurrent workers × 25 iterations × 3 rounds
  (2472 requests total). Per iteration: OAuth password grant →
  `GET /api/v2/me` → `GET /api/v2/chat/channels` → solo score token
  creation; every 10th iteration a full score submission (accuracy
  recomputation + rosu-pp path). One test account.
- **Throughput / errors**: round 1: 824 requests in 3.36 s
  (245.5 req/s); round 2: 3.41 s (241.7 req/s); round 3: 3.60 s
  (229.1 req/s). **0 errors; every response 200.**
- **Latencies (round 1, ms)**: `oauth_token` p50 42.8 / p95 119.4 /
  max 183.3 (Argon2id verification dominates); `get_me` p50 14.3 /
  p95 41.8; `chat_channels` p50 17.5 / p95 53.2; `score_token_create`
  p50 29.2 / p95 62.6; `score_submit` p50 66.0 / p95 131.0 /
  max 145.6.
- **Resources**: server RSS 30 MB (warm idle) → 89.7 MB after round 1
  → 89.8 MB after round 2 → 90.0 MB after round 3 — stabilized
  (+0.3 MB over 1648 further requests; no leak observed at this
  scale). PostgreSQL connections 5 → 9 (pool growth), then stable.
- **Maintenance task observed live**: 10 pending tokens force-expired
  via SQL were transitioned to `expired` on the first maintenance tick
  after deploying the binary containing `32c81b5` (log:
  `expired score tokens expired=10`; pending 528 → 518).
- **Client resilience during load**: the actual client (pid 322251)
  survived all three load rounds and a further server restart,
  reconnecting automatically (notifications WS tunnel, chat ack 200,
  metadata hub connected count 8).
- **Limitations**: single host, loopback, one account, synthetic
  workload, ~10 minutes total — **not a long-duration soak test**;
  no multi-instance deployment tested; figures describe this modest
  lab host, not a general benchmark. A multi-hour soak and a
  two-instance deployment test remain future work.

---

## v0.4.0 verification (2026-12-20, UTC) — Playable Lazer

**Primary acceptance criterion: MET.** The full chain was executed with
the actual osu!lazer client (pinned `ppy/osu` @ `88a1332`, debug build with
the recorded lab endpoint patch): log in → select a beatmap → complete
gameplay → submit a score → retrieve the personal best and the leaderboard.

Server commits: `aa85d57` (discovery/leaderboards), `b351675` +
`0ae9b3f` + `38f92fc` (SignalR metadata hub), `d1d517c` (lookup),
`f481b14` (multipart token), `e5ebf4c` (token Int64 range), `fc92354`
(tags), `4d912b7` (non-nullable omission), `7316156` (search filters),
`1213b80` (difficulty attributes + dates), `15b0478` (content
statistics), `ad43383` (news). Lab tooling: `647c989` (XTEST mouse
input), `c20ecd7` (map generator bounds), `f45c0b1` (manual player).

### Acceptance tests

| # | Operation | Result | Evidence |
|---|---|---|---|
| 1 | Cold startup | PASS | client launched on Xvfb `:99`, main menu → song select; auto-login from persisted config |
| 2 | Login | PASS | `lablazer` (user_id 4); password grant verified 2026-12-19T13:17:07Z (v0.3.1 section); session persisted in PostgreSQL |
| 3 | Account/profile loading | PASS | `GET /api/v2/me/` completed; user panel renders "lablazer" |
| 4 | Metadata hub connection | **PASS** | client log `OnlineMetadataClient connected!` (2026-12-20 01:22:05); proxy log: `POST /signalr/metadata/negotiate → 200` + `websocket tunnel open /signalr/metadata?id=…` (01:01:26, 01:44:08) |
| 5 | Presence display (other users) | NOT TESTED | the hub connection is verified (row 4) and presence contracts are integration-tested (`0ae9b3f`); displaying a *second* user's presence in the actual client UI was not driven this session |
| 6 | Beatmap selection | PASS | song select shows the lab set with the RANKED badge (online status via `GET /api/v2/beatmaps/lookup`); screenshots `work/logs/EVIDENCE-songselect-fixed-2026-12-20.png`, `EVIDENCE-setpage-fixed-2026-12-20.png` |
| 7 | Gameplay completion | PASS | manual XTEST play of the synthetic lab map (set 9001 / diff 90011, 40 circles): **40/40 GREAT, SS, 100.000%, full combo** — screenshot `work/logs/EVIDENCE-results-ss-100percent.png`; player script `tools/client-lab/scripts/play.py` |
| 8 | Score submission | PASS | token `POST /api/v2/beatmaps/90011/solo/scores` → 200 (multipart); `PUT /api/v2/beatmaps/90011/solo/scores/2733017736122227072` → **200** |
| 9 | PostgreSQL persistence | PASS | row: id 1, user_id 4, beatmap_id 90011, total_score 1000000, n300=40, grade `x`, passed, category `vanilla`, client_kind `lazer` |
| 10 | Personal best retrieval | PASS | client panel "Persönliche Bestleistung (#1 aus 1)" — screenshot `work/logs/EVIDENCE-acceptance-pb-leaderboard.png` |
| 11 | Leaderboard retrieval | PASS | client leaderboard "Typ: Global": #1 lablazer 1,000,000 SS (`GET …/scores?type=global` → 200) — same screenshot |
| 12 | Replay storage / retrieval | NOT TESTED | not implemented in v0.4.0; `has_replay` is honestly false (limitation 8 in compatibility.md) |
| 13 | Server restart + client reconnection | PASS | client survived multiple Nagoya restarts: notifications WebSocket and metadata hub re-established automatically (proxy log: metadata negotiate 502 during downtime → 200 + tunnel open at 01:44:08 after restart); chat history intact after restart |
| 14 | Bidirectional realtime chat regression | PASS | apiuser → client inbound rendered (`EVIDENCE-chat-inbound.png`); lablazer → API outbound accepted id 6 (`EVIDENCE-chat-outbound.png`); history survived restart |

### Actual-client-driven defects found and fixed in v0.4.0

Each fix follows the cycle observe → evidence → implement → regression
test → commit → re-verify with the actual client:

1. **No online beatmap identity at import** — the client resolved
   import-time metadata via `GET /api/v2/beatmaps/lookup` (404); without
   it imported difficulties kept no online ID and no score token was ever
   requested. Fixed in `d1d517c`.
2. **422 on score token creation** — the client POSTs the token request
   as multipart/form-data. Fixed in `f481b14`.
3. **Token id overflow** — generated token ids exceeded the client's
   Int64 range. Fixed in `e5ebf4c`.
4. **Set panel showed CS/AR/OD/HP = 0 and "submitted vor 2027 Jahren"** —
   `APIBeatmap` difficulty fields and `submitted_date` are non-nullable
   client-side. Fixed in `1213b80` (difficulty attributes parsed from the
   .osu `[Difficulty]` section + operator-declared dates); re-verified:
   panel now shows CS 4 / AR 6 / OD 6 / HP 6, "submitted vor 19 Tagen",
   "ranked vor 15 Tagen" (`EVIDENCE-setpage-fixed-2026-12-20.png`).
5. **Set page showed 00:00 length, 0 BPM, 0 object counts** —
   `APIBeatmap.BPM/HitLength/Length/CircleCount/…` non-nullable. Fixed in
   `15b0478` (content statistics derived from the .osu body); re-verified:
   01:01, 120 BPM, 40 circles (`EVIDENCE-setpage-fixed-2026-12-20.png`).
6. **"An unobserved error has occurred" when opening the News overlay** —
   `GET /api/v2/news` 404. Fixed in `ad43383` with an honest empty
   listing; re-verified: overlay opens cleanly, proxy log
   `GET /api/v2/news → 200` (`EVIDENCE-news-empty-2026-12-20.png`).
7. **Tags array crashed set deserialization** — osu-web emits tags as a
   space-joined string. Fixed in `fc92354`.
8. **Non-nullable value-type fields emitted as null** — omitted instead
   (`4d912b7`); search category/featured-artist filters honored honestly
   (`7316156`).

### Additional actual-client findings (2026-12-20)

- **Autopilot does not submit scores**: a full Autopilot run completed
  with SS but produced no submission — the client's Autopilot
  (`ReplayPlayer`) is not a `SubmittingPlayer`. Evidence:
  `work/logs/EVIDENCE-autopilot-no-submission.png`. Nagoya correctly
  never received a score; this is client behavior, not a server defect.
- **Spectator/multiplayer hubs honestly 404**: the client negotiates
  `/signalr/spectator` and `/signalr/multiplayer` in the background and
  retries harmlessly (proxy log: repeated 404s); only `/signalr/metadata`
  is implemented in v0.4.0.
- **Lab input stack** (required before any server bug investigation):
  XTEST mouse input works with the actual client only with the full
  stack — SDL2 (`OSU_SDL3=0`), the `libXi` forwarding shim stripping
  XI_Motion selections, the `UseRelativeMode=false` lab patch, and
  `xdotool windowfocus` (host active tracking). Documented in
  `tools/client-lab/scripts/` (`647c989`, `f45c0b1`).

---

## v0.3.1 verification (2026-12-19, UTC)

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
| User presence display (user list / friends online) | **BLOCKED** (v0.3.1) → **PASS (hub connection) v0.4.0** | v0.3.1: lazer presence arrives via the SignalR **metadata** hub; the client speaks SignalR **MessagePack protocol only**, Nagoya had no hubs. v0.4.0 (`b351675`/`0ae9b3f`/`38f92fc`): `nagoya-signalr` crate + metadata hub implemented — actual client connects (`OnlineMetadataClient connected!`, negotiate 200 + WS tunnel). See the v0.4.0 section rows 4–5; presence display of a second user in the UI remains NOT TESTED |
| Spectator / multiplayer hubs | BLOCKED (v0.3.1) → honestly 404 (v0.4.0) | same SignalR/MessagePack limitation in v0.3.1; v0.4.0 implements only the metadata hub — other hub paths answer 404 so clients retry harmlessly (observed in proxy log) |
| Beatmap identification / score submission / pp / leaderboards | NOT TESTED (v0.3.1) → **PASS (v0.4.0)** | see the v0.4.0 acceptance table rows 6–11: full play → submit → PB → leaderboard chain verified with the actual client |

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

v0.4.0 additions (2026-12-20, full detail in the v0.4.0 section above):

7. `d1d517c` — `GET /api/v2/beatmaps/lookup` (import-time metadata
   resolution; observed during .osz import).
8. `f481b14` — multipart/form-data on the solo score token endpoint
   (observed 422 on token creation).
9. `e5ebf4c` — solo score token ids kept within the client's Int64 range.
10. `fc92354` — beatmapset tags emitted as a space-joined string.
11. `4d912b7` — unknown non-nullable value-type fields omitted from
    beatmap JSON.
12. `7316156` — search category and featured-artist filters honored.
13. `aa85d57` — beatmap discovery, download and leaderboard endpoints.
14. `b351675`/`0ae9b3f`/`38f92fc` — `nagoya-signalr` crate + lazer
    metadata hub + wire-protocol integration tests + completion/close
    fixes (client connected: `OnlineMetadataClient connected!`).
15. `1213b80` — beatmap difficulty attributes + submitted/ranked dates
    (set panel showed 0s / "vor 2027 Jahren").
16. `15b0478` — beatmap content statistics (set page showed 00:00/0).
17. `ad43383` — honest empty `GET /api/v2/news` (News overlay error).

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
6. lazer user-presence display: **resolved for the hub connection in
   v0.4.0** (`nagoya-signalr` + metadata hub; actual client connects).
   Displaying a second user's presence in the client UI remains
   NOT TESTED (v0.4.0 report row 5).
7. Replay upload/storage: not implemented in v0.4.0 (`has_replay`
   always false) — see compatibility.md limitation 8.

## nagoya! client foundation (feat/client-foundation) — addendum (2026-12-21)

The first client implementation milestone (`crates/nagoya-client-*`,
ADR-0015) was verified **headless only** in the development
environment (Linux VPS, no GPU/audio/display): deterministic unit and
integration tests (841 workspace tests passing), skin F00–F11
conformance fixtures at S1, replay record/verify incl. cross-process
hash reproduction, and partition-invariance across render schedules.

**Actual-client verification of the nagoya! client: NOT TESTED.** No
interactive shell exists yet (windowing/wgpu/OS input/audio device are
documented gaps). Nagoya has not yet been compared against the same
fixtures in the reference clients. All Nagoya client compatibility claims
remain at ADR-0006 level 4 / skin S1; proposed V-metric thresholds in
`gameplay-verification.md` §1 are targets, not measurements. The Mac
reference-client skin comparison is recorded in
[client-skin-conformance.md](client-skin-conformance.md); it does not
establish Nagoya S2/S3 conformance.

## v0.6.0 — Social & Multiplayer (feat/v0.6.0) — verification checklist (2026-12-21)

Implementation complete on `feat/v0.6.0`; **integration-tested with
synthetic clients** (service-level, codec golden bytes, stable wire-level
HTTP, lazer REST HTTP, live PostgreSQL). **Actual-client verification of
all multiplayer and notification flows: NOT TESTED** — no laboratory
environment (macOS Stable lab / Windows) was available in this session.
The checklist below is the acceptance plan for a laboratory run; every
row is honestly NOT TESTED until executed with the actual clients.

Evidence levels: stable wire contracts community-verified (bancho.py @
`f10c03a3`); lazer contracts primary (ppy/osu @ `88a1332`, osu-web @
`110e9d0`). Semantics: ADR-0016; spec: `docs/protocol/multiplayer.md`.

| # | Scenario | Method | Status |
|---|----------|--------|--------|
| 1 | Stable: open multiplayer (lobby), room list renders created rooms | actual osu!stable GUI | NOT TESTED |
| 2 | Stable: create match, second actual client joins, both see slots/host | two actual stable clients | NOT TESTED |
| 3 | Stable: ready toggle, host start, both clients play, live scores visible | two actual stable clients | NOT TESTED |
| 4 | Stable: match completes, results screen renders placements | two actual stable clients | NOT TESTED |
| 5 | Stable: `#multiplayer` match chat delivered between clients | two actual stable clients | NOT TESTED |
| 6 | Stable: host leaves → host migration observed by remaining client | two actual stable clients | NOT TESTED |
| 7 | Stable: password-protected room join wrong/right password | actual stable client | NOT TESTED |
| 8 | Stable: disconnect/reconnect mid-room keeps slot (grace) | actual stable client + network drop | NOT TESTED |
| 9 | Lazer: rooms list (`GET /api/v2/rooms`) renders created rooms in the lounge | actual osu!lazer | NOT TESTED |
| 10 | Lazer: room details open; private room hidden from non-participant | actual osu!lazer | NOT TESTED |
| 11 | Lazer: notifications bundle renders a persisted notification; mark-read clears unread count | actual osu!lazer | NOT TESTED |
| 12 | Match result persisted in PostgreSQL after a completed match; survives restart | lab DB inspection | NOT TESTED (integration-tested at service level) |
| 13 | Room cleanup: empty room disposed; disconnected player removed past grace | lab observation | NOT TESTED (integration-tested at service level) |
| 14 | Regression: stable + lazer solo gameplay, chat, presence, score submission unchanged | existing lab suites | NOT TESTED this session (workspace + gateway suites green) |
| 15 | Cross-client multiplayer (stable + lazer in one room) | two actual clients | NOT IMPLEMENTED — requires the lazer SignalR `/multiplayer` hub (honest 404 today) |

Integration-tested evidence (this session): 26 service tests
(`nagoya-storage/tests/multiplayer_service.rs`), 9 codec tests with
independently derived golden bytes
(`nagoya-bancho-protocol/tests/multiplayer_codec.rs`), 4 stable
wire-level HTTP tests (`nagoya-bancho-gateway/tests/multiplayer.rs`),
6 lazer HTTP tests (`nagoya-lazer-gateway/tests/multiplayer_rooms.rs`),
live PostgreSQL adapter tests
(`nagoya-storage/tests/multiplayer_postgres.rs`), 2 notification
service tests. Full workspace suite green.

## v0.7.0 — Multiplayer Maturity & Compatibility (feat/v0.7.0) — verification record (2026-12-21)

Scope: stable multiplayer defect fixes (16), the lazer SignalR
`/multiplayer` hub, room REST completion, notification hardening (7),
plus one actual-client-found defect fixed during this session's lab
run (creation-time playlist pushes, see below).
Semantics/deviations: `docs/protocol/multiplayer.md` §4, ADR-0018.

Lab environment: Xvfb display, lab TLS proxy, the v0.7.0 release
binary against a disposable PostgreSQL lab database; actual osu!lazer
debug build from the pinned ppy/osu @ `88a1332` source with the
recorded lab-only endpoint patch (`tools/client-lab/`). Test accounts
were session-local lab accounts; credentials were never committed.

| # | Scenario | Method | Status |
|---|----------|--------|--------|
| 1 | Stable multiplayer flows (lobby, create/join, ready/start, scores, completion, chat, host migration, passwords, reconnect) with actual osu!stable clients | actual client lab | NOT TESTED (stable not installed in the lab wineprefix this session; synthetic wire + service suites green) |
| 2 | Lazer OAuth login with the client's real token request (multipart/form-data incl. `client_secret`/`scope`) | actual osu!lazer | PASS (2026-12-21; password grant 200, `GET /api/v2/me` + chat REST 200 as the lab user) |
| 3 | Lazer `/signalr/multiplayer` negotiate + WebSocket + SignalR handshake | actual osu!lazer | PASS (negotiate 200 — honest 404 before v0.7.0; client log `OnlineMultiplayerClient connected!`) |
| 4 | Lazer lounge: rooms list renders (`GET /api/v2/rooms?category=realtime`) | actual osu!lazer | PASS (200, lounge UI rendered) |
| 5 | Lazer: create a realtime room through the hub; snapshot renders (participants, playlist queue, chat) | actual osu!lazer | PASS after fixing the defect below (room UI rendered, no client crash) |
| 6 | Lazer: ready → start → play → results through the hub | actual osu!lazer | BLOCKED (lab content state: the client had not downloaded the beatmap .osz locally, so it refused to ready up — "Beatmap not downloaded"; not a server failure). Room score REST routes are also deferred, so a full actual match journey is not yet possible |
| 7 | Lazer: reconnect mid-room returns a fresh snapshot (idempotent rejoin) | actual osu!lazer | NOT TESTED (integration-tested synthetically) |
| 8 | Notifications bundle renders; mark-read clears unread | actual osu!lazer | NOT TESTED |
| 9 | Cross-client multiplayer (stable + lazer in one room) | two actual clients | NOT CLAIMED — shared service/router only; wire interop unverified |

### Actual-client defect found and fixed this session

The first actual-client room-creation attempt **crashed the client**:
`System.InvalidOperationException: Sequence contains more than one
matching element` in `MultiplayerRoom.CurrentPlaylistItem`
(`.Single(item => item.ID == Settings.PlaylistItemId)`), via
`MultiplayerRoomPanel.onRoomUpdated`.

Root cause: the server pushed `PlaylistItemAdded` for creation-time
playlist items while the `CreateRoom` invocation was still in flight.
Upstream clients queue pushes that arrive during an invocation and
apply them **on top of** the response snapshot once the join
completes — so the item existed twice client-side with the same ID.

Fix: `MultiplayerService::create_room_with_playlist` creates the room
and inserts the initial items atomically **without per-item realtime
events** (the response snapshot already carries them; no other
participants exist yet, so no notification is lost). `create_room`
delegates to it; both the hub `CreateRoom` handler and
`POST /api/v2/rooms` use it. Regression test:
`create_room_playlist_items_are_not_pushed_to_the_creator`
(`nagoya-lazer-gateway/tests/multiplayer_hub.rs`). Re-verified with
the actual client: room created and rendered, zero unhandled
exceptions.

### Observed gaps (honest, not claimed)

- `GET /api/v2/beatmaps/?ids[]=…` (batch beatmap lookup) is not
  implemented (honest 404). Observed effect in the actual client: the
  room shows "currently playing unknown beatmap", the playlist panel
  renders without metadata, and the player status stays "no map".
- See row 6 for the ready-up blocker.

Integration-tested evidence (this session, all green):

- Stable: extended wire-level HTTP tests
  (`nagoya-bancho-gateway/tests/multiplayer.rs`) incl. score-frame
  burst relay, S50-before-S26 host ordering, idle no-map status 16;
  35 service tests (`nagoya-storage/tests/multiplayer_service.rs`)
  incl. 13 new regression tests for the 16 fixed defects.
- Lazer hub: 11 codec golden/round-trip tests byte-exact against the
  independent research fixtures
  (`nagoya-lazer-gateway/tests/multiplayer_codec.rs`); 8 hub
  integration tests over real HTTP + WebSocket covering create/join/
  leave, the full ready→countdown→play→finish→results lifecycle,
  host transfer, kick, rolls, password join, unsupported-method
  errors, malformed input, reconnect/rejoin and the creation-push
  regression (`nagoya-lazer-gateway/tests/multiplayer_hub.rs`).
- Lazer REST: 13 HTTP scenarios (`nagoya-lazer-gateway/tests/
  multiplayer_rooms.rs`) covering public discovery, researched
  filters, creation, join/part/close, validation errors, realtime
  close rejection, password join, private-room visibility.
- Notifications: service/adapter/gateway regression tests incl. live
  PostgreSQL (malformed mark-read 400, honest 404/500, has_more,
  restricted users, details validation, idempotent creation via
  migration 0014, retention prune).
- Live PostgreSQL suite (`nagoya-storage`, `NAGOYA_TEST_DATABASE_URL`
  against a disposable container): all suites green.
- Full workspace suite green; clippy `-D warnings` clean; fmt clean;
  release build green.

Evidence levels (ADR-0006): rows 2–5 are actual-client PASS for the
specific flows listed; everything else remains at the
integration-tested level or NOT TESTED/BLOCKED as marked. No
compatibility claim is made from synthetic tests alone.
