#!/usr/bin/env bash
# Launch the ACTUAL osu!stable client under Wine against Nagoya (v0.3.1),
# retrying past the intermittent startup crash observed in this environment.
#
# Observed (2026-12-19, Wine 11.0 stable + 12.0-rc2 staging, MS .NET 4.8):
# roughly every second launch dies during early load with
# System.AccessViolationException inside osu!'s obfuscated module
# initializer (native osu!auth.dll anti-tamper path) followed by CLR
# fatal error 80131506. Surviving launches reach the main menu and make
# HTTPS requests to the lab server with full certificate verification.
# This script retries until a launch survives the danger window, then
# stays in the foreground for as long as the client runs.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"
PREFIX="$WORK/wineprefix"
OSU_DIR="$PREFIX/drive_c/users/coder/AppData/Local/osu!"
LOG="$WORK/logs/stable-retry.log"
ATTEMPTS="${ATTEMPTS:-8}"
DANGER_WINDOW="${DANGER_WINDOW:-45}"

export WINEPREFIX="$PREFIX"
export WINEARCH=win32
export DISPLAY="${DISPLAY:-:99}"
# wine-staging preferred (community recommendation); override with WINE_BIN.
WINE_BIN="${WINE_BIN:-/opt/wine-staging/bin/wine}"
export PATH="$(dirname "$WINE_BIN"):$PATH"

if [[ ! -f "$OSU_DIR/osu!.exe" ]]; then
  echo "osu!stable is not installed at $OSU_DIR" >&2
  exit 1
fi

mkdir -p "$WORK/logs"
cd "$OSU_DIR"

# No stale instances: a leftover client keeps DLLs mapped, which makes the
# next launch's updater fail with sharing violations and re-update forever.
pkill -9 -x 'osu!.exe' 2>/dev/null || true
pkill -9 -x wineserver 2>/dev/null || true
sleep 1

for i in $(seq 1 "$ATTEMPTS"); do
  echo "=== attempt $i ($(date -u +%H:%M:%S)Z) ===" >> "$LOG"
  "$WINE_BIN" osu!.exe -devserver localhost >> "$LOG" 2>&1 &
  WPID=$!
  sleep "$DANGER_WINDOW"
  # Survival means the MAIN client window ("osu!") is up — the updater
  # phase ("osu! updater") keeps the loader alive even when the main
  # client crashes right after, so checking the process alone gives
  # false positives.
  if kill -0 "$WPID" 2>/dev/null && \
     DISPLAY="$DISPLAY" xdotool search --name '^osu!$' 2>/dev/null | head -1 | grep -q .; then
    echo "attempt $i SURVIVED danger window (pid $WPID); main window up" >> "$LOG"
    wait "$WPID" || true
    echo "client exited" >> "$LOG"
    exit 0
  fi
  echo "attempt $i crashed during load; retrying" >> "$LOG"
  pkill -9 -x 'osu!.exe' 2>/dev/null || true
  pkill -9 -x wineserver 2>/dev/null || true
  pkill -9 -x winedevice.exe 2>/dev/null || true
  sleep 2
done

echo "all $ATTEMPTS attempts crashed during load" >> "$LOG"
exit 1
