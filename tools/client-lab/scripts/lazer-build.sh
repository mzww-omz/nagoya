#!/usr/bin/env bash
# Build the actual osu!lazer client from the pinned ppy/osu @ 88a1332
# reference (v0.3.1). The build happens in work/lazer-src, a git-tracked
# COPY of the pinned reference, so every test-only change is recorded
# in that copy's history. The pinned reference itself is never modified.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"
SRC="$WORK/lazer-src"
DOTNET_DIR="$WORK/dotnet"

if [[ ! -x "$DOTNET_DIR/dotnet" ]]; then
  echo "installing .NET SDK 10.0.100 (required by global.json)..."
  curl -sSL https://dot.net/v1/dotnet-install.sh -o "$WORK/dotnet-install.sh"
  bash "$WORK/dotnet-install.sh" --version 10.0.100 --install-dir "$DOTNET_DIR"
fi

if [[ ! -d "$SRC" ]]; then
  echo "copying pinned reference ppy/osu @ 88a1332..."
  cp -r "$LAB_DIR/../../references/osu" "$SRC"
  rm -rf "$SRC/.git"
  git -C "$SRC" init -q
  git -C "$SRC" add -A
  git -C "$SRC" -c user.email=lab@nagoya.local -c user.name="client-lab" \
    commit -qm "Pinned ppy/osu @ 88a1332 (pristine reference copy)"
fi

export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
export DOTNET_CLI_HOME="$WORK"
export NUGET_PACKAGES="$WORK/nuget"
export PATH="$DOTNET_DIR:$PATH"

cd "$SRC"
echo "restoring..."
dotnet restore osu.Desktop/osu.Desktop.csproj 2>&1 | tail -2
echo "building (Debug; debug builds use DevelopmentEndpointConfiguration)..."
# -m:1 limits MSBuild nodes: the lab machine has 4 GiB RAM.
dotnet build osu.Desktop/osu.Desktop.csproj -c Debug -m:1 --no-restore 2>&1 | tail -5
echo "built: $SRC/osu.Desktop/bin/Debug/net10.0/osu!"
echo
echo "NOTE: to point the client at Nagoya, apply the recorded LAB"
echo "TEST-ONLY endpoint patch (see git -C $SRC log) and rebuild."
