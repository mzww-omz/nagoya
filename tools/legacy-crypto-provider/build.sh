#!/bin/sh
# Reproducible build for the isolated legacy cipher provider (v0.4.3).
#
# Pins BouncyCastle.Cryptography 2.6.2 (see LegacyCryptoProvider.csproj).
# Prefers a NativeAOT single binary (no runtime dependency); falls back to
# a self-contained single-file publish for the current host RID.
#
# Usage: tools/legacy-crypto-provider/build.sh [output-dir]
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
OUT_DIR=${1:-"$SCRIPT_DIR/bin"}
RID=${NAGOYA_PROVIDER_RID:-$(dotnet --info | awk '/ RID:/ {print $2; exit}')}

if [ -z "$RID" ]; then
    echo "unable to determine host RID; set NAGOYA_PROVIDER_RID" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"

if dotnet publish "$SCRIPT_DIR/LegacyCryptoProvider.csproj" \
    -c Release -r "$RID" --self-contained true \
    -p:PublishAot=true -p:PublishSingleFile=true -p:DebugType=none \
    -o "$OUT_DIR" >/dev/null 2>&1; then
    :
else
    rm -rf "$OUT_DIR"
    mkdir -p "$OUT_DIR"
    dotnet publish "$SCRIPT_DIR/LegacyCryptoProvider.csproj" \
        -c Release -r "$RID" --self-contained true \
        -p:PublishSingleFile=true -p:PublishTrimmed=true -p:DebugType=none \
        -o "$OUT_DIR"
fi

BINARY="$OUT_DIR/nagoya-legacy-crypto-provider"
if [ ! -x "$BINARY" ]; then
    echo "build did not produce $BINARY" >&2
    exit 1
fi
if [ "$(uname -s)" = "Darwin" ]; then
    codesign --force --sign - "$BINARY" >/dev/null 2>&1 || true
fi
echo "$BINARY"
