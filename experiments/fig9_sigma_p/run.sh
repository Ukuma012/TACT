#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="random-64-64-20|800|55 maze-32-32-4|200|22"
export SOLVERS=tact

for sigma in 0 5 10 20; do
  SIGMA=$sigma RUN_TAG="s$sigma" bash "$here/../run.sh"
done

for p in 1 8 32 128; do
  P=$p TIME_LIMIT=100000 MAX_ITERATIONS=100 SEQUENTIAL=1 EVAL_BUDGET_SEC=0.3 \
    RUN_TAG="p$p" bash "$here/../run.sh"
done
echo "done -> $OUT_DIR"
