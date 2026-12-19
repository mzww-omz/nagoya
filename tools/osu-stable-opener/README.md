# osu-stable-opener

Safe, reproducible launcher for the **actual osu!stable client** under
Wine, built from the operational lessons of the Nagoya client
laboratory (see `docs/verification/actual-client-report.md`).

It manages one **isolated Wine prefix** end to end and never touches
global system state (no DNS, hosts-file, trust-store or security
changes). It is a developer/interoperability tool, not a game
component; osu!stable itself must be obtained legitimately from
official sources.

## What it does

| Capability | Implementation |
|---|---|
| Wine prefix & runtime management | Detects the Wine binary (`--wine`, `WINE_BIN`, known paths, `PATH`), validates the prefix (`drive_c`), locates the osu! directory, canonicalizes paths (Wine rejects a relative `WINEPREFIX`) |
| Stale process detection & cleanup | Scans `/proc` for **exact** process names (`osu!.exe`, `wineserver`) and kills by PID — never pattern kills, which match the invoking shell |
| Configuration backup & recovery | Snapshots `osu!.cfg` / `osu!.*.cfg` before every launch with bounded retention; detects truncated configs (killed instances corrupt `h_*.dll` checksum lines, causing updater re-update loops) and auto-restores the latest intact backup |
| Updater monitoring | Tails `Logs/update.log` / `Logs/update_success.log`, classifies events, and detects re-update loops (≥3 update threads within 600 s — the stale-DLL-mapping symptom) |
| Launch diagnostics & structured logging | JSON-lines event log (`events.jsonl`) plus a stderr mirror; **never logs file contents or credentials** — paths, sizes, counts and exit codes only |
| Safe, reproducible startup | Preflight checks, danger-window retry (launches crash ~50% of the time inside the first ~45 s under Wine; retrying past the window is the standard recovery), `--dry-run`, optional watch mode |

## Usage

```sh
# Diagnostics (read-only)
osu-stable-opener status --prefix /path/to/wineprefix

# Safe launch with retry past the crash window
osu-stable-opener launch --prefix /path/to/wineprefix \
    --devserver localhost --attempts 8 --danger-window-secs 45

# Plan only, no side effects
osu-stable-opener launch --prefix /path/to/wineprefix --dry-run

# Manual maintenance
osu-stable-opener clean --prefix /path/to/wineprefix [--dry-run]
osu-stable-opener backup --prefix /path/to/wineprefix --keep 10
osu-stable-opener restore --prefix /path/to/wineprefix --backup latest
```

All paths stay inside the prefix: the event log, Wine output capture
and config backups live in `<osu-dir>/../osu-stable-opener/`.

## Safety properties

- **Exact-name process matching only.** `pkill -f` patterns were
  observed killing the invoking shell during lab work; this tool reads
  `/proc/<pid>/comm` and kills by PID.
- **No credentials in logs.** osu! user configs store password MD5s;
  the tool copies config files wholesale for backup but logs only
  sizes, line counts and integrity verdicts.
- **No global changes.** Everything is confined to the given prefix;
  prefix *creation* is deliberately not implicit (it can deadlock on
  some kernels — create prefixes with your distribution's tooling).
- **Dry run** prints the plan and executes nothing.

## Development

```sh
cargo test -p osu-stable-opener     # unit tests (no Wine required)
cargo clippy -p osu-stable-opener --all-targets -- -D warnings
```

Unit tests cover the pure logic (log parsing, loop detection, cfg
integrity heuristics, backup rotation, exact-name matching, event
serialization). Real Wine launches are verified manually against a
lab prefix; CI does not require Wine.
