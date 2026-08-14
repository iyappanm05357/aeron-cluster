#!/usr/bin/env bash
# Launches all 3 cluster nodes in the background (logs to nodes/nodeN.log).
# Run ./stop-cluster.sh to tear them down.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mkdir -p "$SCRIPT_DIR/nodes"

for id in 0 1 2; do
  echo "starting node $id..."
  nohup "$SCRIPT_DIR/run-node.sh" "$id" > "$SCRIPT_DIR/nodes/node${id}.log" 2>&1 &
  echo $! > "$SCRIPT_DIR/nodes/node${id}.pid"
  sleep 1
done

echo "All 3 nodes starting. Tail logs with: tail -f nodes/node0.log nodes/node1.log nodes/node2.log"
echo "Watch for '[cluster-node] role change -> LEADER' on exactly one node once election completes."
