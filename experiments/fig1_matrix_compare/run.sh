#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
BIN=./target/release/tact
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }

OUT_DIR="$here/results"
INSTANCE_DIR="$here/instances"
mkdir -p "$OUT_DIR" "$INSTANCE_DIR"

INSTANCE_SEEDS=${INSTANCE_SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
REVISE_SEC=${REVISE_SEC:-10}
LACAM_SEC=${LACAM_SEC:-5}
K=10

CONFIGS="
  maze-32-32-4|50|corner|8
  maze-32-32-4|100|corner|14
  maze-32-32-4|150|corner|18
  maze-32-32-4|200|corner|22
  random-64-64-20|200|random|16
  random-64-64-20|400|random|25
  random-64-64-20|600|random|33
  random-64-64-20|800|random|41
  lak303d|200|random|23
  lak303d|400|random|34
  lak303d|600|random|42
  lak303d|800|random|47
  den520d|200|random|19
  den520d|400|random|22
  den520d|600|random|32
  den520d|800|random|43
"

for cfg in $CONFIGS; do
  IFS='|' read -r mapbase n center r <<<"$cfg"
  if [ -n "${MAPS:-}" ]; then
    case " $MAPS " in *" $mapbase "*) ;; *) continue ;; esac
  fi
  map="map/$mapbase.map"

  for is in $INSTANCE_SEEDS; do
    inst="$INSTANCE_DIR/hotspot-${center}_${mapbase}_n${n}_is${is}.matrix"
    if [ ! -f "$inst" ]; then
      "$BIN" gen-ta --map "$map" --num-agents "$n" --k $K --seed "$is" \
        --hotspot --num-clusters 1 --cluster-radius "$r" \
        --targets-per-cluster $K --avoid-distance 0 --hotspot-center "$center" \
        --out "$inst" >/dev/null
    fi

    out="$OUT_DIR/${mapbase}_n${n}_is${is}.json"
    [ -f "$out" ] && continue
    echo "$mapbase n=$n is=$is"
    "$BIN" matrix-lacam3-compare --map "$map" --ta "$inst" --seed 0 \
      --revise-sec "$REVISE_SEC" --lacam-sec "$LACAM_SEC" --lacam-initial \
      --objective soc --alpha 0.2 --sigma 5 --sigma-end=-1 --num-parallel 8 \
      --result-out "$out" \
      --label "scenario=hotspot" --label "hotspot_center=$center" \
      --label "r=$r" --label "instance_seed=$is" >/dev/null \
      || echo "FAILED: $out" >&2
  done
done
echo "done -> $OUT_DIR"
