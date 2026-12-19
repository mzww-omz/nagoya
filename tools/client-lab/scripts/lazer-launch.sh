#!/usr/bin/env bash
# Launch the ACTUAL osu!lazer client (debug build from the pinned
# ppy/osu @ 88a1332 source, with the recorded LAB TEST-ONLY endpoint
# change pointing DevelopmentEndpointConfiguration at the local
# Nagoya server) against Nagoya (v0.3.1).
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"
LAZER_BIN="$WORK/lazer-src/osu.Desktop/bin/Debug/net10.0/osu!"
DOTNET="$WORK/dotnet/dotnet"

export DISPLAY="${DISPLAY:-:99}"
# Isolate lazer's config/data inside the lab work dir.
export XDG_DATA_HOME="$WORK/lazer-data"
export XDG_CONFIG_HOME="$WORK/lazer-config"
export DOTNET_CLI_HOME="$WORK"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$WORK/logs"

if [[ ! -f "$LAZER_BIN" ]]; then
  echo "lazer build not found at $LAZER_BIN" >&2
  echo "build with: scripts/lazer-build.sh" >&2
  exit 1
fi

# Software GL for the headless Xvfb display.
export LIBGL_ALWAYS_SOFTWARE=1

# Trust the lab CA process-locally (system CA store + lab CA bundle);
# no system trust-store changes.
export SSL_CERT_FILE="$WORK/certs/lab-bundle.crt"

echo "launching actual osu!lazer (debug build, pinned @ 88a1332 + lab endpoint patch)"
cd "$(dirname "$LAZER_BIN")"
# The apphost is a native executable: run it directly with DOTNET_ROOT
# pointing at the lab .NET install (running it via `dotnet <path>`
# fails). setsid detaches it from the launching shell.
export DOTNET_ROOT="$WORK/dotnet"
setsid nohup "$LAZER_BIN" > "$WORK/logs/lazer-stdout.log" 2> "$WORK/logs/lazer-stderr.log" < /dev/null &
echo $! > "$WORK/lazer.pid"
echo "lazer launched (pid $(cat "$WORK/lazer.pid")); logs in work/logs/"
echo "screenshot: DISPLAY=$DISPLAY import -window root work/logs/lazer-screen.png"
