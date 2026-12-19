#!/usr/bin/env bash
# Launch the ACTUAL osu!stable client under Wine against Nagoya (v0.3.1).
#
# Uses the client's own documented development mechanism:
#   osu!.exe -devserver localhost
# which points the client at https://c.localhost/ (bancho) and
# https://osu.localhost/... served by the lab TLS proxy -> Nagoya.
# systemd-resolved resolves *.localhost to loopback (RFC 6761); no
# DNS/hosts changes. The prefix trusts the lab CA; verification is
# never disabled.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"
PREFIX="$WORK/wineprefix"
OSU_DIR="$PREFIX/drive_c/osu!"

export WINEPREFIX="$PREFIX"
export WINEARCH=win32
export DISPLAY="${DISPLAY:-:99}"

if [[ ! -f "$OSU_DIR/osu!.exe" ]]; then
  echo "osu!stable is not installed in the prefix yet."
  echo "Run: scripts/stable-install.sh   (installs the official installer)"
  exit 1
fi

# Isolate client config/logs inside the lab work dir where possible.
mkdir -p "$WORK/logs"
cd "$OSU_DIR"

echo "launching actual osu!stable (Wine $(wine --version)) on display $DISPLAY"
echo "command: osu!.exe -devserver localhost"
wine "$OSU_DIR/osu!.exe" -devserver localhost \
  > "$WORK/logs/stable-stdout.log" 2> "$WORK/logs/stable-stderr.log" &
echo $! > "$WORK/stable.pid"
echo "stable launched (pid $(cat "$WORK/stable.pid")); logs in work/logs/"
echo "screenshot: DISPLAY=$DISPLAY import -window root work/logs/stable-screen.png"
