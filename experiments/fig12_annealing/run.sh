#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="random-64-64-20|400|35"
export SOLVERS=tact

SIGMA=5 RUN_TAG=fixed5 bash "$here/../run.sh"
for sigma0 in 5 10 20 40; do
  SIGMA=$sigma0 SIGMA_END=1 RUN_TAG="anneal$sigma0" bash "$here/../run.sh"
done
echo "done -> $OUT_DIR"
