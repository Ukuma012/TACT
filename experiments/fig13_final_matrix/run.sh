#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="
  ost003d|200|20
  ost003d|400|30
  ost003d|600|45
  ost003d|800|60
  lak303d|200|30
  lak303d|400|45
  lak303d|600|55
  lak303d|800|60
"
export SOLVERS="tact final-cost-matrix"

bash "$here/../run.sh"
echo "done -> $OUT_DIR"
