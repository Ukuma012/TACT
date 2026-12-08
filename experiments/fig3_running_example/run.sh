#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
BIN=./target/release/tact
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }

mkdir -p "$here/instances"
inst="$here/instances/eq-dist_random-10-10-10_n10_is6.matrix"
[ -f "$inst" ] || "$BIN" gen-ta --map map/random-10-10-10.map \
  --num-agents 10 --k 10 --seed 6 --eq-dist --eq-dist-d 9 --out "$inst"

"$BIN" trace-matrix --map map/random-10-10-10.map --ta "$inst" --seed 0 \
  --time-limit-sec 10 --alpha 1 --sigma 3 --num-parallel 1 \
  --out "$here/trace"
echo "done -> $here/trace"
