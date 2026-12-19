#!/usr/bin/env bash
# Create isolated lab test accounts (v0.3.1).
#
# Credentials are NOT stored in this script or the repository: they
# must be provided via environment variables for the local lab only.
# Never use production osu! accounts or credentials.
#
# Required environment:
#   LAB_STABLE_PASSWORD  password for the stable-format (MD5) accounts
#   LAB_LAZER_PASSWORD   password for the lazer-format (raw) account
# Optional environment:
#   NAGOYA_DATABASE_URL  defaults to the local lab database
set -euo pipefail

: "${LAB_STABLE_PASSWORD:?set LAB_STABLE_PASSWORD for the local lab only}"
: "${LAB_LAZER_PASSWORD:?set LAB_LAZER_PASSWORD for the local lab only}"

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OSS_DIR="$(cd "$LAB_DIR/../.." && pwd)"
WORK="$LAB_DIR/work"
cd "$OSS_DIR"

export NAGOYA_DATABASE_URL="${NAGOYA_DATABASE_URL:-postgres://postgres:postgres@127.0.0.1:55433/nagoya_lab}"

# Stable-format account: credential is the MD5 hex the stable client
# sends, computed at runtime from the provided password.
STABLE_MD5="$(printf '%s' "$LAB_STABLE_PASSWORD" | md5sum | cut -d' ' -f1)"

create() {
  local username="$1" kind="$2" credential="$3"
  if NAGOYA_CREDENTIAL="$credential" ./target/release/nagoya create-user \
      --username "$username" --kind "$kind" 2>&1 | grep -q "created user"; then
    echo "created $username ($kind)"
  else
    echo "$username already exists or failed (see output above)"
  fi
}

create "labstable" "stable-md5-hex" "$STABLE_MD5"
create "lablazer" "raw-password" "$LAB_LAZER_PASSWORD"
create "labpeer" "stable-md5-hex" "$STABLE_MD5"

echo
echo "lab accounts created (credentials provided via environment, not stored):"
echo "  stable-format: labstable, labpeer"
echo "  lazer-format:  lablazer"
