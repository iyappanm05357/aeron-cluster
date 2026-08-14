#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
for id in 0 1 2; do
  pidfile="$SCRIPT_DIR/nodes/node${id}.pid"
  if [ -f "$pidfile" ]; then
    pid="$(cat "$pidfile")"
    echo "stopping node $id (pid $pid)"
    kill "$pid" 2>/dev/null || true
    rm -f "$pidfile"
  fi
done
