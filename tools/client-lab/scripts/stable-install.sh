#!/usr/bin/env bash
# Install the ACTUAL osu!stable client into the isolated Wine prefix
# (v0.3.1) using the official installer downloaded from ppy.sh
# (https://m1.ppy.sh/r/osu!install.exe, linked from
# https://osu.ppy.sh/home/download). The installer is silent (/S).
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"
PREFIX="$WORK/wineprefix"
INSTALLER="$WORK/osu-install.exe"

export WINEPREFIX="$PREFIX"
export WINEARCH=win32
export DISPLAY="${DISPLAY:-:99}"

if [[ ! -f "$INSTALLER" ]]; then
  echo "downloading official installer from ppy.sh..."
  curl -sL "https://m1.ppy.sh/r/osu!install.exe" -o "$INSTALLER"
  sha256sum "$INSTALLER"
fi

if [[ -f "$PREFIX/drive_c/osu!/osu!.exe" ]]; then
  echo "osu!stable already installed at $PREFIX/drive_c/osu!"
  exit 0
fi

echo "running the official installer silently inside the prefix..."
wine "$INSTALLER" /S > "$WORK/logs/stable-install.log" 2>&1 || true
sleep 5
# The installer may spawn a child; wait for wineserver to settle.
wineserver -w || true

if [[ -f "$PREFIX/drive_c/osu!/osu!.exe" ]]; then
  echo "installed: $(ls -la "$PREFIX/drive_c/osu!/osu!.exe")"
else
  echo "installer finished but osu!.exe not found; inspect work/logs/stable-install.log" >&2
  find "$PREFIX/drive_c" -maxdepth 3 -iname "osu*" 2>/dev/null | head -10 >&2
  exit 1
fi
