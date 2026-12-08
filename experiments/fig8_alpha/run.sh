#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="
  random-64-64-20|400|35
  random-64-64-20|800|55
  ost003d|400|30
  ost003d|800|60
"
export SOLVERS=tact

for alpha in 0.0 0.2 0.4 0.6 0.8 1.0; do
  ALPHA=$alpha RUN_TAG="a$alpha" bash "$here/../run.sh"
done
echo "done -> $OUT_DIR"
