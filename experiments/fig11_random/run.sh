#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SCENARIO=random
export CONFIGS="
  random-64-64-20|200|
  random-64-64-20|400|
  random-64-64-20|600|
  random-64-64-20|800|
  den520d|200|
  den520d|400|
  den520d|600|
  den520d|800|
  ost003d|200|
  ost003d|400|
  ost003d|600|
  ost003d|800|
"
export SOLVERS="ssp-lacam3 dbs-hungarian-lacam3 tact-lacam3"

bash "$here/../run.sh"
echo "done -> $OUT_DIR"
