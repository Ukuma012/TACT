#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="
  Paris_1_256|200|19
  Paris_1_256|400|30
  Paris_1_256|600|39
  Paris_1_256|800|48
  warehouse-10-20-10-2-1|200|16
  warehouse-10-20-10-2-1|400|26
  warehouse-10-20-10-2-1|600|36
  warehouse-10-20-10-2-1|800|45
  warehouse-20-40-10-2-1|200|21
  warehouse-20-40-10-2-1|400|32
  warehouse-20-40-10-2-1|600|41
  warehouse-20-40-10-2-1|800|48
"
export SOLVERS=tact-lacam3

for objective in sol soc; do
  OBJECTIVE=$objective RUN_TAG="$objective" bash "$here/../run.sh"
done
echo "done -> $OUT_DIR"
