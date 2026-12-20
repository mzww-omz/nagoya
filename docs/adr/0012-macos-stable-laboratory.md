# ADR-0012: macOS Stable laboratory runtime and observability tooling (v0.4.2)

Status: accepted (implemented; v0.4.2 actual-client verification complete
with documented limits — see verification report).

## Context

Previous Stable verification was blocked on Linux/Wine (intermittent
AccessViolation in the 2026 `osu!auth.dll`; no XTEST mouse input under
Wine). A dedicated macOS/Apple Silicon environment was requested:
runtime establishment first, then a macOS opener, debugging laboratory,
qualification, and only then protocol investigation. The laboratory
must not modify existing user prefixes/installations, redistribute game
assets, bypass macOS security/trust protections, or disable/weaken the
client's online restrictions.

## Decisions

1. **Verified runtime engine**: use the Whisky 4.8.11 engine
   (`Libraries.tar.gz`, Wine **11.19** built from CrossOver sources with
   macOS patches, pinned SHA-256
   `3eaf9e3679942b614ad7360ee99edbdb4fd4e053653d1adefa680b3d4307b852`),
   downloaded at setup from the maintainers' release into the isolated
   lab root and hash-verified. Stock/Kegworks Wine 9.0 and Gcenx Wine
   Staging 11.23 crashed the 2026 client's mixed-mode initializer on this
   host; the Whisky/CrossOver engine reached the main menu, rendered and
   logged in. No system-wide Wine installation or Gatekeeper change.
2. **Isolated root and prefix**: all state lives under one explicit
   git-ignored root (default `tools/client-lab/work/macos`), with an
   isolated WoW64 prefix. Existing `/Applications/osu-kegworks.app` and
   its prefix are never modified. `reset` requires explicit confirmation
   and refuses unmarked/protected directories or live processes.
3. **Client binaries only**: setup stages binaries/DLLs/Localisation from
   an authorized local installation; no assets, credentials or user
   configs (`osu!.<user>.cfg`) are copied or committed. No proprietary
   game files are redistributed.
4. **Per-prefix TLS trust**: generate an isolated lab CA/server cert with
   Subject/Authority Key Identifier extensions using OpenSSL 3, trust the
   CA only in the isolated prefix's registry root store (fingerprint
   marker prevents stale-CA trust), and map lab subdomains to IPv4
   loopback only in the isolated prefix hosts file. No macOS trust-store
   or `/etc/hosts` changes.
5. **Loopback :443 without root**: run the observability TLS proxy in a
   container via Docker/OrbStack publishing both `127.0.0.1:443` and
   `[::1]:443` (OrbStack's helper binds privileged loopback ports). The
   proxy routes only allowed `*.localhost` hosts; it caps TLS at 1.2 for
   Wine 11.19 GnuTLS compatibility, forwards `Content-Length`, decodes
   Bancho packets, records correlation IDs/Host headers/TLS diagnostics,
   redacts credentials/tokens/hardware query fields by default, and never
   intercepts unrelated traffic.
6. **Explicit readiness and modal policy**: a main `osu!` window is ready
   only when no loading screen, stale updater window, or
   `Unsupported operating system` modal is present. The lab detects that
   specific modal, acknowledges it through normal native GUI interaction
   (focus + CGEvent click on OCR-located OK, Return fallback), records
   the warning as diagnostic evidence, and re-evaluates readiness after
   dismissal. It never disables the restriction or modifies the binary.
   Modal blocking is classified separately from startup crash,
   loading/updater stall and preflight failure.
7. **Transient force-repair marker recovery**: an empty `.require_update`
   (left by interrupted updater runs) causes force-repair mode whose
   child relaunch drops `-devserver` and connects to official endpoints.
   Launch clears only that marker in the isolated prefix before each
   attempt and logs the action; this is configuration recovery, not
   client modification.
8. **Structured observability and artifacts**: opener JSON-lines events
   (redacted), per-launch Wine logs, native window/modal probe/OCR/
   screenshots/image stats/permissions/AX input helper, experiment
   directories with manifests, timestamps, sanitized traces/fixtures and
   PASS/FAIL/BLOCKED/NOT TESTED classification, plus network audit
   separating Bancho lab proxy traffic from un-intercepted official
   updater/asset connections. Artifacts stay outside tracked source.
9. **Shared services, no duplicated protocol logic**: v0.4.2 added the
   missing stable web endpoints in `nagoya-bancho-gateway` on top of the
   existing `BeatmapProvider`/`BeatmapSetProvider`/`RankingService`/
   `SocialService` ports (`411538c`, `b832fb6`, `38b8b82`), restored
   persisted-session presence/chat routing after restart (`ffe2a2c`),
   and kept the Lazer gateways/services intact (workspace + PostgreSQL
   tests and Lazer fixtures regressed cleanly).

## Consequences

- macOS Stable verification is reproducible on Apple Silicon with a
  documented pinned external engine and no system state changes.
- Startup remains subject to intermittent Wine-side
  AccessViolation crashes; bounded retries are required and failures are
  classified honestly.
- Actual-client social and gameplay suites were driven end-to-end
  (client-authored public/PM chat, channel join/part, friends add/remove,
  explicit logout/re-login, peer-observed presence, server-restart
  recovery, synthetic beatmap import/metadata, lab-seeded Stable
  leaderboard retrieval, mouse + keyboard gameplay, completion/results)
  and classified PASS with the evidence above.
- Remaining gaps: audible audio needs manual confirmation (NOT TESTED);
  stable score submission remains BLOCKED by the documented
  Rijndael-256/ADR-0005 blocker (v0.4.2 re-evaluation retained it);
  non-core observed endpoints (`osu-markasread.php`, `lastfm.php`,
  `osu-rate.php`) remain honest 404s.
- v0.4.2 is released/tagged with these limitations documented; the
  laboratory remains the reproducible procedure for future clients.
