# osu-stable-opener-macos

Isolated **macOS** runtime manager and safe launcher for the actual
osu!stable client in the Nagoya interoperability laboratory.

It is the macOS counterpart to `tools/osu-stable-opener/` (the Linux
opener is preserved unchanged). Everything it manages lives under one
explicit laboratory root (default `tools/client-lab/work/macos`,
git-ignored). It never modifies an existing Wine prefix, the system
trust store, `/etc/hosts`, or the user's applications.

## Verified runtime

- Host class: Apple Silicon (arm64) macOS with Rosetta 2 (x86_64 Wine
  executes via Rosetta 2). Intel x86_64 hosts are accepted too.
- Runtime: **Whisky 4.8.11 engine** (`Libraries.tar.gz`, pinned SHA-256
  `3eaf9e3679942b614ad7360ee99edbdb4fd4e053653d1adefa680b3d4307b852`),
  containing **Wine 11.19 built from CrossOver's sources with macOS
  patches**. `setup` downloads it from the maintainers' GitHub release
  (or accepts `--runtime-archive <path>` after verifying the same hash)
  and extracts it into `<root>/runtime/whisky-4.8.11/`.
- Prefix drivers: isolated WoW64 prefix (`wineboot -u`), native GDI+ and
  Microsoft .NET Framework 4.8 via `winetricks` (`gdiplus`, `dotnet48`).
- Client: a legitimately obtained osu!stable installation staged as
  binaries only (`--client-dir <existing-osu-dir>`); user configs
  (`osu!.<user>.cfg`), saved credentials, beatmaps, skins and logs are
  never copied. No game binaries or assets are committed.

Stock macOS Wine builds tested on this host (Wine 9.0 Kegworks wrapper,
Gcenx Wine Staging 11.23) crashed in the client's mixed-mode
initializer (`System.AccessViolationException` / CLR 80004005-style
startup failure); the Whisky engine was selected because it reaches the
main menu and logs in reliably. See
`docs/verification/macos-stable-environment.md` and ADR-0012.

## Commands

```sh
# Prepare runtime, isolated prefix, dependencies, lab certificates,
# per-prefix CA trust, and stage client binaries from an authorized
# local installation. Idempotent; resumable after interruption.
cargo run -p osu-stable-opener-macos -- setup \
    --client-dir "/path/to/existing/osu!" \
    [--runtime-archive /path/to/Libraries.tar.gz]

# Read-only diagnostics: host, Rosetta, runtime selection/arch,
# prefix, .NET/GDI+, client files, TLS trust, fonts, graphics, audio,
# network, permissions, tools, processes, updater state.
cargo run -p osu-stable-opener-macos -- doctor [--json]

# Start the actual client with bounded retries, config backup/restore,
# stale force-repair marker cleanup, updater monitoring, explicit
# main-menu readiness and modal-blocked awareness.
cargo run -p osu-stable-opener-macos -- launch \
    [--attempts 4] [--timeout-secs 150] [--dry-run] [--detach]

# Inspect runtime/process tree/multi-instance/window/modal/updater/
# config/backup/event state.
cargo run -p osu-stable-opener-macos -- status [--json]

# Gracefully stop only processes belonging to this isolated prefix
# (prefix wineserver -k + explicit managed PIDs; never pattern kills).
cargo run -p osu-stable-opener-macos -- stop

# Recover certificates/CA trust, prefix hosts entries, Apple Braille
# font registry entries, corrupt configs from latest intact backup,
# stale repair marker and stale session state.
cargo run -p osu-stable-opener-macos -- repair [--dry-run]

# Inspect structured JSON-lines event log and launch/Wine logs
# (credential/token redaction is applied by default).
cargo run -p osu-stable-opener-macos -- logs [--last 50] [--json] \
    [--launch latest|<dir>] [--wine]

# Delete the dedicated laboratory root (requires --yes or interactive
# typing of RESET; refuses unmarked/protected roots and live processes).
cargo run -p osu-stable-opener-macos -- reset --yes
```

Global options: `--root <dir>` (or `NAGOYA_MACOS_LAB_ROOT`),
`--profile <nagoya-local|stock>` (custom JSON profiles may be placed at
`<root>/profiles/<name>.json`).

## Profiles and server endpoint configuration

- `nagoya-local` (default): launches with the client's own documented
  `-devserver localhost` flag, generates a laboratory CA and
  `*.localhost` server certificate with OpenSSL 3 (Subject/Authority
  Key Identifier extensions), trusts the CA **only** inside the isolated
  prefix root store, writes the isolated prefix's own Windows `hosts`
  file mapping lab names to IPv4 loopback, and expects the TLS lab proxy
  on `127.0.0.1:443` forwarding to Nagoya on `127.0.0.1:8080`.
- `stock`: no endpoint override and no lab CA trust.

### Important startup-state handling

An empty `.require_update` file (left behind by an interrupted updater
run) puts osu!stable into force-repair mode, which **discards
`-devserver` and reconnects to official Bancho endpoints**. `launch`
clears this transient marker in the isolated prefix before every
attempt (logged as `stale_repair_marker_removed`); `repair` and `doctor`
also detect it. This is configuration recovery, not a client binary
modification or an online-restriction bypass.

The `Unsupported operating system` warning dialog is never disabled or
suppressed by this tool. `window.rs` classifies it as a blocking modal
(`phase=modal_blocked`) so it is not mistaken for a crash or hang; the
macOS laboratory dismisses it with normal GUI interaction and records
the warning (see `tools/client-lab/macos/README.md`).

## Safety properties

- All state is under the explicit lab root; reset refuses unmarked or
  protected paths and live processes.
- No system-wide trust, DNS, hosts, or Gatekeeper/SIP changes.
- No credentials or config contents in logs/events/manifests; redaction
  is tested. Event logs record paths, versions, hashes, counts and
  outcomes only.
- Process matching uses exact `WINEPREFIX` environment attribution and
  resolved working directories for envless Wine child processes (macOS
  `ps eww` does not expose the child environment); termination uses
  explicit PIDs and the prefix's `wineserver`.
- Readiness requires the `osu!` main window and no loading/updater/modal
  windows; a stale updater window is never considered ready.

## Development

```sh
cargo test -p osu-stable-opener-macos
cargo clippy -p osu-stable-opener-macos --all-targets -- -D warnings
```

Unit tests cover platform parsing, redaction, manifest round-trip,
backup/integrity, updater loop detection (with duplicate-read
deduplication), process attribution (env + cwd), multi-instance and
debugger detection, window/modal/readiness classification, stale
repair-marker cleanup, certificate registry/marker logic, client
staging exclusion rules, prefix hosts mapping, profile loading, reset
safety and bounded command execution. Live runtime verification is
recorded in `docs/verification/actual-client-report.md`.
