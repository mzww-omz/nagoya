#!/usr/bin/env bash
# Stop the Nagoya client laboratory (v0.3.1): clients, proxy, Nagoya,
# Xvfb. Leaves the PostgreSQL container running for inspection unless
# --with-db is passed.
set -uo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$LAB_DIR/work"

stop_pidfile() {
  local name="$1" file="$WORK/$2"
  if [[ -f "$file" ]]; then
    local pid
    pid="$(cat "$file")"
    if kill -0 "$pid" 2>/dev/null; then
      kill "$pid" 2>/dev/null && echo "stopped $name (pid $pid)"
    fi
    rm -f "$file"
  fi
}

stop_pidfile "stable" stable.pid
stop_pidfile "lazer" lazer.pid
# Proxy runs under sudo; stop via its pidfile with sudo.
if [[ -f "$WORK/proxy.pid" ]]; then
  sudo kill "$(cat "$WORK/proxy.pid")" 2>/dev/null && echo "stopped proxy"
  rm -f "$WORK/proxy.pid"
fi
stop_pidfile "nagoya" nagoya.pid
stop_pidfile "Xvfb" xvfb.pid

if [[ "${1:-}" == "--with-db" ]]; then
  docker rm -f nagoya-lab-pg >/dev/null 2>&1 && echo "removed lab postgres"
fi

echo "lab stopped"
