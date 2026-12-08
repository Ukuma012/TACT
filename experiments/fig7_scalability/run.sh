#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="
  warehouse-20-40-10-2-2|2000|87
  warehouse-20-40-10-2-2|4000|125
  warehouse-20-40-10-2-2|6000|162
  warehouse-20-40-10-2-2|8000|200
  warehouse-20-40-10-2-2|10000|248
"
export SOLVERS="tact dbs-hungarian"
export TIME_LIMIT=${TIME_LIMIT:-300}
export SOLVER_SEEDS=${SOLVER_SEEDS:-0}

bash "$here/../run.sh"
echo "done -> $OUT_DIR"
