#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=hotspot
export CONFIGS="random-64-64-20|400|35 Paris_1_256|800|48"
export TIME_LIMIT=${TIME_LIMIT:-30}

SOLVERS="tact dbs-hungarian" bash "$here/../run.sh"
SOLVERS="tact" SEQUENTIAL=1 RUN_TAG=seq bash "$here/../run.sh"
echo "done -> $OUT_DIR"
