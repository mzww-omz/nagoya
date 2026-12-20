# macOS Stable laboratory environment (v0.4.2 investigation)

Date: 2026-12-20 (UTC). Scope: Phase 1 environment investigation for
running, debugging and verifying the actual **osu!stable** client on
macOS/Apple Silicon against Nagoya. Findings are recorded; existing
user installations and prefixes were inspected read-only and were not
modified.

## Host

| Item | Observed value |
|---|---|
| Model / SoC | MacBook Air, Apple M5 (arm64, 10 logical CPUs) |
| Memory | 16 GiB unified (`hw.memsize` 17179869184) |
| OS | macOS 27.2.1 (build 26B131), Darwin 27.2.0 arm64 |
| Display | Built-in Liquid Retina 2560×1664; Metal 4 (GPU report: Apple M5, 10 cores) |
| Audio | Default output: JBL Go 5 (Bluetooth, 44.1 kHz); built-in speakers and microphone present |
| Rosetta 2 | Installed: package `com.apple.pkg.RosettaUpdateAuto` 1.0.0.0.1793943009; `arch -x86_64 /usr/bin/true` succeeds |
| Session | Local Aqua GUI session; Accessibility and Screen Recording available to the lab helper |
| Developer tools | Xcode 27.3 (swiftc/clang/lldb), Rust 1.96.0, Cargo, Python 3.13.15, Homebrew 7.0.19, PostgreSQL 16.15 + 18 tools, Docker 29.4.0 (OrbStack), OpenSSL 3.6.3 (Homebrew) and LibreSSL 3.3.6 (`/usr/bin/openssl`) |
| Network | Loopback + internet reachable; `dscacheutil`/`getaddrinfo` resolve `c.localhost`, `osu.localhost`, `a.localhost`, `*.localhost` to `::1`/`127.0.0.1` |

## Existing installations (inspected only)

- `/Applications/osu-kegworks.app` — community Kegworks wrapper containing
  **Wine 9.0 (KegworksCX 24.0.7)** (x86_64 under Rosetta 2) and a
  pre-existing osu!stable prefix (`Stable40`, .NET 4.8, GDI+). Read-only
  inspection only: its prefix, configs and binaries were not modified.
  A Wine 9.0 probe prefix created from this runtime crashed the current
  `osu!auth.dll` path at startup with `System.AccessViolationException`.
- `/Applications/osu!.app` — native macOS **osu!lazer** bundle (not
  osu!stable).
- No `~/.wine` prefix existed before this work; the lab creates all
  state under the git-ignored root `tools/client-lab/work/macos`.

## Wine distributions investigated

| Distribution | Version / provenance | Outcome on macOS 27 / Apple M5 |
|---|---|---|
| Kegworks bundled Wine | 9.0 (`KegworksCX 24.0.7`), existing app, x86_64 | Discoverable/read-only; old runtime crashed current stable startup in isolated probe |
| Homebrew `wine-stable` / `wine@staging` / `wine@devel` casks | disabled upstream due Gatekeeper check (verified via `brew info`) | Not installed system-wide; Gatekeeper/trust not bypassed |
| Gcenx macOS Wine builds (GitHub releases) | Wine Staging 11.23 (x86_64, bundled GStreamer), tested in isolated lab directory | rx64 under Rosetta; stable startup hit the direct-syscall/nested-exception issue (`nested exception on signal stack`, CLR access violation) |
| Whisky 4.8.11 engine (`Libraries.tar.gz`) | Wine **11.19 built from CrossOver's sources with macOS patches**; pinned SHA-256 `3eaf9e3679942b614ad7360ee99edbdb4fd4e053653d1adefa680b3d4307b852`; x86_64 | **Selected verified runtime**: actual client reaches main menu, renders, accepts GUI input and logs in to Nagoya |

Rationale: the stable client's 2026 `osu!auth.dll` uses mixed-mode
syscall paths that need Wine's macOS/CrossOver patches present in the
Whisky engine line (the same patch family referenced by the CrossOver
26.3/Whisky 3.10 compatibility reports). Stock Wine builds tested failed
before the main menu. The engine is downloaded at setup from the
maintainers' official GitHub release and verified against the pinned
SHA-256; nothing is committed.

## Client runtime provisioning

- Prefix: isolated WoW64 Windows 10 prefix under `<root>/prefix`
  (`wineboot -u`), never shared with the Kegworks prefix.
- Dependencies: native `gdiplus` and Microsoft `.NET Framework 4.8`
  installed via `winetricks` (`gdiplus`, `dotnet48`; winetricks/cabextract/
  7za found from Homebrew or the installed Kegworks bundle read-only as
  fallback).
- Client binaries: staged from an authorized existing local installation
  (binaries/DLLs + `Localisation` only; no credentials, configs, songs,
  skins or other assets). The updater later verified the staged
  `Stable40` files against official `ppy.sh` servers and reported no
  changes. Current client build observed in traffic: `b20261118.1`;
  `osu!.exe` SHA-256 `512b7f90b4d8a43e7895a029b36b4d18b34b35c0f66b4c463f8c2a9da37f37e6`,
  `osu!auth.dll` SHA-256 `dca53d7ee1e1369a5d02063b8cc73811de6dfd2f7aca217bb1bbc1a9595150ba`.
- Fonts safety: prefix registry host `Apple Braille` entries are removed
  during setup/repair (community evidence EZPPLauncher commit
  `e52399911c` links them to cold-start GDI+ access violations).
- Lab CA: generated with Homebrew OpenSSL 3 (needed for Subject/Authority
  Key Identifier extensions accepted by Python/OpenSSL 3), trusted only
  in the isolated prefix registry root store, node/system trust modified.
  Server certificate covers `*.localhost` labs; lab subdomains map to
  IPv4 loopback in the isolated prefix's Windows hosts file.
- TLS lab proxy: `tools/client-lab/macos/proxy.py` in a `python:3.13-alpine`
  container under Docker/OrbStack publishing `127.0.0.1:443` and
  `[::1]:443` → container `8443` (OrbStack's privileged port-forward
  helper allows loopback :443 without root). Proxy caps TLS at 1.2
  (Wine 11.19 GnuTLS fails TLS 1.3 decryption; osu!stable uses TLS 1.2),
  redacts credentials/tokens, and forwards request Content-Length.

## Authoritative / consulted sources

- osu! wiki, Installation on macOS (online play unsupported statement):
  https://osu.ppy.sh/wiki/en/Client/Installation/macOS
- osu! forum “osu! on mac again because Whisky died” (osu-kegworks) and
  “[question] What's the future of osu!stable on macOS?” (CrossOver 26.3
  + .NET 4.8 runtime observations, 2026): osu.ppy.sh forums topics 2061846
  and 2271173.
- Kegworks / Sikarugir project documentation and releases:
  https://github.com/Kegworks-App/Kegworks/ , https://sikarugir.com/
- Whisky active community fork (engine releases 4.8.11, Wine 11.19 from
  CrossOver sources, Provenance section):
  https://github.com/frankea/Whisky/releases/tag/v4.8.11 ; engine PRs /
  issues frankea/Whisky#371, frankea/Whisky#305 (macOS direct syscall
  TSD fix in CrossOver patches).
- WineHQ macOS wiki / forums (Rosetta 2 and macOS 27 support notes):
  https://wiki.winehq.org/MacOS , WineHQ forum topics 42367, 42835.
- Gcenx macOS Wine builds / Homebrew cask definitions (wine-stable 11.0_1,
  wine@staging 11.23, Gatekeeper disable notice): GitHub
  Gcenx/macOS_Wine_builds, Homebrew cask `wine-stable.rb`.
- NelloKudo/WineBuilder & osu-winello releases/patches (2026-08-31
  osu!auth.dll crash fix on Linux; `-devserver` usage): GitHub.
- osu-switcher README (`.require_update` force-repair mode discards
  `-devserver` and reconnects to official Bancho): GitHub
  rushiiMachine/osu-switcher.
- EZPPLauncher commit `e52399911c` (macOS wine compatibility: remove
  host Apple Braille font entries to prevent cold-start GDI+ AV; purge
  `.require_update` etc.).

## Evidence-driven runtime observations

1. On an isolated prefix the actual client (`b20261118.1`) periodically
   exits during early startup with status 5 / `System.AccessViolationException`
   in its obfuscated module initializer under Wine; bounded retries reach
   the main menu (qualification 3/3 cold launches PASS on 2026-12-20).
2. It displays an `Unsupported operating system` modal warning at startup.
   The lab acknowledges it with normal GUI click on OK and logs it; no
   restriction is disabled.
3. A leftover empty `.require_update` marker forces repair/updater mode,
   whose child relaunch drops `-devserver` (observed via Wine `+process`:
   `cmdline "\"C:\\osu!\\osu!.exe\""`). Clearing that transient marker in
   the isolated prefix before each launch restores the configured lab
   endpoint. After the fix, launch arguments, proxy Host headers and
   Nagoya login traffic were all audited and verified.
4. The client still makes un-intercepted official update/asset HTTPS
   connections (Cloudflare IPs) alongside lab Bancho traffic; the lab
   audit records these separately from the lab proxy's `c.localhost`
   Bancho login POSTs.
