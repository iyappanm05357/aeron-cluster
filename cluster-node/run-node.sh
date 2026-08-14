#!/usr/bin/env bash
# Starts ONE Aeron Cluster node (media driver + archive + consensus module +
# our pass-through ClusteredService) as a single JVM process. Run this
# three times (node-id 0, 1, 2), each in its own terminal, to get a real
# 3-node local cluster on one Ubuntu machine.
#
# Must be run on a machine with normal internet access (Maven Central
# reachable for `aeron-all`) -- NOT inside the restricted sandbox this
# project was scaffolded in.
#
# Usage: ./run-node.sh <node-id 0|1|2> [cluster-dir]
set -euo pipefail

NODE_ID="${1:?usage: run-node.sh <node-id> [cluster-dir]}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CLUSTER_DIR="${2:-$SCRIPT_DIR/nodes/node${NODE_ID}}"
mkdir -p "$CLUSTER_DIR"

# member-id,client-facing-port,member-port,log-port,transfer-port,archive-control-port
# 3 nodes on localhost, one port block each (90N0-series + 80N0 for archive).
CLUSTER_MEMBERS="0,localhost:9010,localhost:9011,localhost:9012,localhost:9013,localhost:8010|1,localhost:9020,localhost:9021,localhost:9022,localhost:9023,localhost:8020|2,localhost:9030,localhost:9031,localhost:9032,localhost:9033,localhost:8030"

JAR="$SCRIPT_DIR/target/cluster-node.jar"
if [ ! -f "$JAR" ]; then
  echo "Build it first: (cd $SCRIPT_DIR && mvn -q package)" >&2
  exit 1
fi

# Agrona/Aeron reach into JDK internals (Unsafe, direct-buffer address
# tricks) that are module-access-restricted by default on JDK 17+.
# Without these --add-opens flags you'll hit IllegalAccessError on
# org.agrona.UnsafeApi at startup.
JDK_OPENS=(
  --add-opens java.base/jdk.internal.misc=ALL-UNNAMED
  --add-opens java.base/sun.nio.ch=ALL-UNNAMED
  --add-opens java.base/java.util.zip=ALL-UNNAMED
)

exec java \
  "${JDK_OPENS[@]}" \
  -Daeron.cluster.member.id="$NODE_ID" \
  -Daeron.cluster.members="$CLUSTER_MEMBERS" \
  -Daeron.cluster.dir="$CLUSTER_DIR/cluster" \
  -Daeron.archive.dir="$CLUSTER_DIR/archive" \
  -Daeron.dir="$CLUSTER_DIR/aeron" \
  -Daeron.cluster.service.name="orders.cluster.PassThroughClusteredService" \
  -Daeron.print.configuration=true \
  -cp "$JAR" \
  orders.cluster.NodeMain