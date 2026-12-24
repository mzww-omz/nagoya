# macOS Stable laboratory

Native macOS extension of `tools/client-lab/` for launching, observing,
stopping and reproducing **actual osu!stable** experiments against
Nagoya. Linux tooling (`scripts/`) is preserved unchanged.

Runtime artifacts live under the git-ignored laboratory root (default
`tools/client-lab/work/macos`; override with `--root` or
`NAGOYA_MACOS_LAB_ROOT`). No client binaries, assets, credentials or
generated traces are committed.

## Components

- `lab.py` — unified orchestrator and CLI:
  - PostgreSQL (disposable local cluster via Homebrew `initdb`/`pg_ctl`
    on `127.0.0.1:55433`, database `nagoya_lab`; no Docker required),
  - Nagoya release server on `127.0.0.1:8080` with local synthetic
    beatmaps and test accounts (`labstable`, `labpeer`, `lablazer`; random
    passwords generated into a `0600` git-ignored secrets file, never
    logged or passed in argv),
  - TLS lab proxy on `127.0.0.1:443` **and `[::1]:443`** using
    Docker/OrbStack port publishing (no root/sudo needed),
  - experiments with bounded timeouts and clean stop, including
    `--social-suite` (client-authored public/PM chat, channel join/part,
    friend add/remove, peer status/presence, explicit logout/re-login,
    restart recovery) and `--gameplay-suite` (synthetic `.osz` import,
    metadata, seeded Stable leaderboard retrieval, mouse/keyboard
    gameplay, results screens, honest score-submission observation),
  - repeated cold-launch qualification summaries.
- `proxy.py` — observability TLS proxy (stdlib only): per-request
  correlation IDs, timestamped request/response records, HTTP Host
  headers, TLS version/cipher diagnostics, Bancho packet framing/packet
  name decoding, message/presence/stats/logout/login packet decoding,
  sanitized fixtures (including observed `osu.localhost/web/*` and
  `a.localhost/*` web/avatar requests), connection/timeout errors,
  bounded fixture capture (64 KiB per body) and trace rotation (64 MiB).
  Routes only allowed `*.localhost` hosts and rejects others locally
  (never forwards/intercepts unrelated application traffic). Forces TLS
  1.2 maximum because Wine 11.19's GnuTLS SslStream fails TLS 1.3
  decryption with this proxy; osu!stable uses TLS 1.2. Redacts
  passwords, session tokens, cookies, Authorization, and
  `u`/`h`/`ch`/`us`/`ha`/`p`/`pass` query parameters by default; the
  login password digest is never written to traces/fixtures (only
  non-sensitive shape metadata).
- `lazer_lab.py` — osu!lazer laboratory helper (v0.4.3): launches the
  lab-built pinned Lazer client in an isolated HOME with process-local
  lab CA trust, primes a normal OAuth session, and supports screenshots,
  OCR-based clicks, physical keys, typing and normal `.osk` file-argument
  import (`NAGOYA_LAZER_HOME` selects the isolated client home). Never
  commits binaries, credentials or captures.
- `gui_probe.swift` — native CoreGraphics/AppKit/ApplicationServices/
  Vision helper compiled on demand to `<root>/tools/gui_probe`:
  - `observe` (windows/focus/permissions), `permissions [--request]`,
  - `screenshot <path> [--window-id|--pid]` (requires Screen Recording),
  - `input move|click|key|type|type-stdin|clear|timeline` (requires
    Accessibility; credentials are passed over stdin; physical US-key
    events work with Wine where unicode-string events are ignored;
    `timeline` runs bounded monotonic click/move/key events from stdin,
    with optional key hold milliseconds for frame-polled gameplay input),
  - `focus`, `ocr <image>` (Vision OCR with bounding boxes),
    `image-stats`, `ax-press` (Accessibility action on a titled button).
- Original diagnostic skin packages for actual Stable/Lazer comparison
  are no longer part of this backend-only repository (ADR-0019).
- `tests/test_lab.py` — pure tests (run on any OS): redaction, window
  and modal classification, process attribution, trace/network audit,
  experiment result classification (pass/fail/blocked/not-tested,
  modal-blocked vs crash vs stall), packet fixture redaction, proxy
  packet decoding, server packet decoding, social/gameplay classifiers,
  results-screen OCR parsing, client version parsing (42 tests).

## Quick start

See the prerequisite setup in
`docs/verification/macos-stable-environment.md` and
`tools/osu-stable-opener-macos/README.md`.

```sh
# 1. One-time isolated runtime/prefix setup (client binaries imported
#    from an authorized existing installation; no assets copied):
cargo run -p osu-stable-opener-macos -- setup --client-dir /path/to/osu!

# 2. Start PostgreSQL, Nagoya, and the TLS lab proxy:
python3 tools/client-lab/macos/lab.py up

# 3. Run one observable experiment including actual-client login:
python3 tools/client-lab/macos/lab.py experiment --name baseline --login \
    --duration-secs 15 --launch-timeout-secs 120 --attempts 4

# 4. Core Bancho checks: login + peer chat delivery + server restart:
python3 tools/client-lab/macos/lab.py experiment --name core-ops \
    --login --peer-message "nagoya macos lab hello" \
    --restart-server-delay 5 --duration-secs 20 --attempts 4

# Expected login failure check:
python3 tools/client-lab/macos/lab.py experiment --name login-failure \
    --login-wrong-password --duration-secs 5 --attempts 4

# Actual-client social interoperability suite (12 checks):
python3 tools/client-lab/macos/lab.py experiment --name social-suite \
    --social-suite --duration-secs 10 --launch-timeout-secs 120 \
    --attempts 5 --keep-running

# Actual-client synthetic gameplay/leaderboard suite:
python3 tools/client-lab/macos/lab.py experiment --name gameplay-suite \
    --gameplay-suite --duration-secs 10 --launch-timeout-secs 120 \
    --attempts 5 --keep-running

# Repeated cold launches:
python3 tools/client-lab/macos/lab.py qualify --runs 3 --login \
    --duration-secs 10 --launch-timeout-secs 90 --attempts 4

# Teardown:
python3 tools/client-lab/macos/lab.py down
```

The gameplay suite seeds two synthetic Stable-partition leaderboard rows
directly in PostgreSQL (`seed_stable_leaderboard_score`) to verify the
actual client's leaderboard retrieval/rendering; they are explicitly
lab-seeded data, never presented as online score submissions. Since
v0.4.3 `lab.py` also configures the isolated Bouncy Castle Rijndael-256
provider (`tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider`
when built) and `NAGOYA_REPLAY_DIR`, and classifies stable score
submissions by HTTP status, persisted non-seeded PostgreSQL rows and
replay blob existence (see `docs/verification/actual-client-report.md`).
If the host Aqua session is locked (`loginwindow` shield), GUI
experiments cannot proceed; classify BLOCKED rather than inventing
results.

## Modal handling (do not bypass client restrictions)

The client displays an **`Unsupported operating system`** modal warning
during startup under Wine. The laboratory:

1. detects that exact window title (owned by a managed osu process),
2. captures a window screenshot, OCRs the dialog and extracts the `OK`
   button location,
3. acknowledges it through normal GUI interaction (normal focus + CGEvent
   click, with Return fallback; an Accessibility `AXPress` attempt is
   recorded first),
4. records the warning as diagnostic evidence (`logs/modals.jsonl` and
   `modals/*.png`: title, bounds, screenshot, OCR text, click method,
   acknowledgement/dismissal, duration, blocked → post-dismissal
   readiness re-evaluation),
5. re-evaluates readiness strictly: while the modal exists the phase is
   `modal_blocked`, never ready/success; after dismissal the next sample
   determines `loading`/`main_menu`/etc.

The laboratory **never** disables, removes, or works around the client's
online restriction or modifies the client binary. A blocked modal is
classified separately from a startup crash or loading/updater stall
(`failure_class`: `modal_blocked`, `startup_crashed`, `loading_stalled`,
`updater_stalled`, `preflight_failed`, `none`).

## Experiment artifacts

Each experiment directory (`<root>/experiments/<UTC-timestamp>-<name>/`)
contains:

- `manifest.json` — host/macOS/arch, Wine engine/version, client build
  metadata/hashes, Nagoya commit + dirty flag + binary hash, profile,
  permissions, settings, phases, screenshots/stats, client logs list,
  network summary + `network_audit`, diagnostics, modals, input/login/
  peer/restart evidence, final result classification.
- `result.json` — PASS/FAIL/BLOCKED/NOT TESTED per criterion + overall
  + `failure_class`.
- `logs/` — orchestrated events (`opener-events.jsonl`, `opener-launch.log`,
  `nagoya.log`, `proxy-container.log`, `samples.jsonl`, `modals.jsonl`,
  `login.json`, sanitized `client/` logs); suites additionally write
  `social-evidence.json` / `gameplay-evidence.json` and
  `social-result.json` / `gameplay-result.json` at the experiment root.
- `network/trace.jsonl` (redacted), `network/summary.json`,
  `network/audit.json`, sanitized `network/fixtures/*.json` (login request
  body redacted; headers/tokens/credentials absent).
- `screenshots/` (phase transitions, final main menu, input tests),
  `gui-ocr.json`, `modals/` dialog captures.

## Network audit (distinguishing official vs lab traffic)

`network/audit.json` records, for each experiment:

- launch arguments actually passed (`-devserver localhost`, profile,
  Wine binary/version),
- host DNS resolution for lab names (`127.0.0.1`/`::1`) and whether the
  isolated prefix hosts file is configured,
- proxy-routed Host headers (`osu.localhost`, `assets.localhost`,
  `c.localhost`, `a.localhost`), rejected hosts, Bancho login request
  metadata (username length/hash prefix, digest shape — never digest),
- Bancho login replies (`USER_ID`) and server packets,
- un-intercepted remote TCP endpoints observed via `lsof` on the actual
  osu! process (e.g. official update/asset checks to Cloudflare-fronted
  ppy.sh) and loopback endpoints to the lab proxy.

Bancho login traffic is identified by `POST c.localhost /` through the
lab TLS proxy with a login body and a `USER_ID` reply; official updater/
asset traffic is not intercepted and is recorded separately.

## Verification notes

- Startup crashes occur intermittently under Wine (`System.AccessViolationException`
  in the client's mixed-mode auth/module initializer, exit status 5).
  The opener bounds retries (`--attempts`, default 4) and distinguishes
  early crash exits from modal blocking, loading stalls and updater loops.
- Stale empty `.require_update` files trigger force-repair mode which
  drops `-devserver`; the opener clears them before each attempt (see its
  README).
- Audio verification remains a manual listening check; devices are
  detected by doctor and the gameplay suite reports audio NOT TESTED.
- Experiment startup stops any leftover managed client before restarting
  Nagoya so stale persisted sessions cannot restore presence and
  interfere with fresh join/leave broadcast assertions.
- Generated artifacts stay outside tracked source directories
  (`tools/client-lab/work/`).
