#!/usr/bin/env bash
# Create isolated lab test accounts (v0.3.1). Test credentials only;
# never production osu! accounts. Idempotent-ish: skips existing names.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OSS_DIR="$(cd "$LAB_DIR/../.." && pwd)"
WORK="$LAB_DIR/work"
cd "$OSS_DIR"

export NAGOYA_DATABASE_URL="${NAGOYA_DATABASE_URL:-postgres://postgres:nagoya@127.0.0.1:55433/nagoya_lab}"

# Stable-format account: credential is the MD5 hex the stable client
# sends. Lab password: "labstable" (MD5 below, computed at runtime).
STABLE_MD5="$(printf 'labstable' | md5sum | cut -d' ' -f1)"
# Lazer-format account: raw password (OAuth password grant).
LAZER_PASSWORD="lablazer"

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
create "lablazer" "raw-password" "$LAZER_PASSWORD"
create "labpeer" "stable-md5-hex" "$STABLE_MD5"

echo
echo "lab accounts (test credentials, not for production):"
echo "  stable:  labstable / labstable   (also labpeer / labstable)"
echo "  lazer:   lablazer  / lablazer"
echo "  stable MD5 credential: $STABLE_MD5"
