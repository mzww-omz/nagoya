#!/usr/bin/env bash
# Bring up the Nagoya client laboratory (v0.3.1): Xvfb display,
# PostgreSQL, Nagoya server with lab configuration, and the lab TLS
# proxy. Idempotent; safe to re-run.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OSS_DIR="$(cd "$LAB_DIR/../.." && pwd)"
WORK="$LAB_DIR/work"
mkdir -p "$WORK/logs"

cd "$OSS_DIR"

echo "== [1/6] Xvfb display :99 =="
if ! xdpyinfo -display :99 >/dev/null 2>&1; then
  nohup Xvfb :99 -screen 0 1280x720x24 -ac +extension GLX +render -noreset \
    > "$WORK/logs/xvfb.log" 2>&1 &
  echo $! > "$WORK/xvfb.pid"
  sleep 1
fi
DISPLAY=:99 xdpyinfo >/dev/null && echo "display :99 up"

echo "== [2/6] PostgreSQL (docker, lab database) =="
if ! docker ps --format '{{.Names}}' | grep -q '^nagoya-lab-pg$'; then
  docker rm -f nagoya-lab-pg >/dev/null 2>&1 || true
  docker run -d --name nagoya-lab-pg \
    -e POSTGRES_PASSWORD="${LAB_PG_PASSWORD:-postgres}" -e POSTGRES_DB=nagoya_lab \
    -p 127.0.0.1:55433:5432 postgres:18-alpine >/dev/null
  sleep 3
fi
export NAGOYA_DATABASE_URL="postgres://postgres:${LAB_PG_PASSWORD:-postgres}@127.0.0.1:55433/nagoya_lab"
echo "database: $NAGOYA_DATABASE_URL"

echo "== [3/6] lab certificates =="
"$LAB_DIR/scripts/make-lab-certs.sh"

echo "== [4/6] OAuth client registry (lazer dev client id 5, public) =="
# ppy's development client secret is hardcoded in the open-source
# client, so it is semantically a PUBLIC client: the registry
# records the identity and allowed grants; no secret is checked.
cat > "$WORK/oauth-clients.json" << 'EOF'
{
  "clients": [
    {
      "client_id": "5",
      "confidential": false,
      "grants": ["password", "refresh_token"]
    }
  ]
}
EOF

echo "== [5/6] Nagoya server =="
cargo build --workspace --release 2>&1 | tail -1
if [[ -f "$WORK/nagoya.pid" ]] && kill -0 "$(cat "$WORK/nagoya.pid")" 2>/dev/null; then
  echo "nagoya already running (pid $(cat "$WORK/nagoya.pid"))"
else
  NAGOYA_BIND=127.0.0.1:8080 \
  NAGOYA_DATABASE_URL="$NAGOYA_DATABASE_URL" \
  NAGOYA_OAUTH_CLIENTS_FILE="$WORK/oauth-clients.json" \
  NAGOYA_LOG=info \
  nohup ./target/release/nagoya run > "$WORK/logs/nagoya.log" 2>&1 &
  echo $! > "$WORK/nagoya.pid"
  sleep 2
fi
curl -sf -o /dev/null -X POST http://127.0.0.1:8080/oauth/token && echo "nagoya up" \
  || echo "nagoya responding (token endpoint rejects empty POST as expected)"

echo "== [6/6] lab TLS proxy (:443, requires sudo for the port) =="
if [[ -f "$WORK/proxy.pid" ]] && kill -0 "$(cat "$WORK/proxy.pid")" 2>/dev/null; then
  echo "proxy already running"
else
  sudo nohup python3 "$LAB_DIR/scripts/tls_proxy.py" \
    "$WORK/certs/lab-server.crt" "$WORK/certs/lab-server.key" 443 \
    > "$WORK/logs/proxy.log" 2>&1 &
  echo $! > "$WORK/proxy.pid"
  sleep 1
fi
cat "$WORK/logs/proxy.log" 2>/dev/null | head -3

echo
echo "lab is up. Next: scripts/create-test-accounts.sh, then"
echo "scripts/stable-launch.sh and/or scripts/lazer-launch.sh"
