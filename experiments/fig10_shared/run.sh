#!/bin/bash
# External dependency: ITA-CBS2 (see fig4_optimality); point ITA_BIN at the binary.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
BIN=./target/release/tact
ITA_BIN=${ITA_BIN:-../ITA-CBS2/build/ITA_ECBS}
OUT_DIR="$here/results"
INSTANCE_DIR="$here/instances"
mkdir -p "$OUT_DIR" "$INSTANCE_DIR"

MAP=random-32-32-10
AGENTS=${AGENTS:-"50 100 150"}
SHARED=${SHARED:-"0 30 60 100"}
INSTANCE_SEEDS=${INSTANCE_SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
K=5
TIME_LIMIT=${TIME_LIMIT:-10}
REVISE_SEC=${REVISE_SEC:-6}
ITA_W=1.10
ITA_TIMEOUT=${ITA_TIMEOUT:-10}

run_ita() {
  local yaml=$1 out_yaml=$2
  rm -f "$out_yaml"
  "$ITA_BIN" -i "$yaml" -o "$out_yaml" -w "$ITA_W" >/dev/null 2>&1 &
  local pid=$!
  ( sleep "$ITA_TIMEOUT" && kill -9 "$pid" 2>/dev/null ) & local killer=$!
  wait "$pid" 2>/dev/null || true
  kill -9 "$killer" 2>/dev/null || true
  wait "$killer" 2>/dev/null || true
}

for sh in $SHARED; do
  for n in $AGENTS; do
    for is in $INSTANCE_SEEDS; do
      inst="$INSTANCE_DIR/shared${sh}_${MAP}_n${n}_is${is}.matrix"
      [ -f "$inst" ] || python3 experiments/scripts/gen_shared_ta.py \
        --map "map/$MAP.map" --num-agents "$n" --k $K \
        --shared-percent "$sh" --seed "$is" --out "$inst" >/dev/null

      tact_out="$OUT_DIR/shared${sh}_${MAP}_n${n}_is${is}_tact-lacam3.json"
      if [ ! -f "$tact_out" ]; then
        echo "[shared $sh%] $MAP n=$n is=$is tact-lacam3"
        "$BIN" solve --map "map/$MAP.map" --ta "$inst" \
          --solver tact-lacam3 --time-limit-sec "$TIME_LIMIT" --seed 0 \
          --revise-sec "$REVISE_SEC" \
          --result-out "$tact_out" \
          --label "scenario=shared-target" --label "shared=$sh" \
          --label "instance_seed=$is" >/dev/null \
          || { echo "FAILED: $tact_out" >&2; continue; }
      fi

      if [ ! -x "$ITA_BIN" ]; then continue; fi
      ita_out="$OUT_DIR/shared${sh}_${MAP}_n${n}_is${is}_ita-ecbs.json"
      [ -f "$ita_out" ] && continue
      yaml="${inst%.matrix}.yaml"
      [ -f "$yaml" ] || bash experiments/convert_to_yaml.sh "$inst" >/dev/null

      echo "[shared $sh%] $MAP n=$n is=$is ita-ecbs w=$ITA_W"
      start_ms=$(python3 -c 'import time;print(int(time.time()*1000))')
      run_ita "$yaml" "$yaml.out"
      end_ms=$(python3 -c 'import time;print(int(time.time()*1000))')
      cost=""
      [ -s "$yaml.out" ] && cost=$(grep -E '^[[:space:]]*cost:' "$yaml.out" | head -1 | awk '{print $2}')
      rm -f "$yaml.out"
      SH=$sh N=$n IS=$is W=$ITA_W COST=$cost TA=$inst MAPFILE="map/$MAP.map" \
      TACT_JSON=$tact_out TIMEOUT=$ITA_TIMEOUT ELAPSED=$((end_ms - start_ms)) OUTP=$ita_out \
      python3 - <<'PY'
import json, os
cost = os.environ["COST"]
lb = json.load(open(os.environ["TACT_JSON"]))["result"]["lower_bound"]
rec = {
    "format_version": 1,
    "instance": {
        "map": os.environ["MAPFILE"],
        "ta": os.environ["TA"],
        "num_agents": int(os.environ["N"]),
    },
    "labels": {
        "scenario": "shared-target",
        "shared": os.environ["SH"],
        "instance_seed": os.environ["IS"],
    },
    "config": {
        "solver": "ita-ecbs",
        "weight": float(os.environ["W"]),
        "time_limit_sec": float(os.environ["TIMEOUT"]),
    },
    "result": {
        "solved": bool(cost),
        "flowtime": int(cost) if cost else None,
        "lower_bound": lb,
        "elapsed_ms": int(os.environ["ELAPSED"]),
    },
}
with open(os.environ["OUTP"], "w") as f:
    json.dump(rec, f, indent=2)
PY
    done
  done
done
[ -x "$ITA_BIN" ] || { echo "ITA_ECBS not found at $ITA_BIN; the ITA-ECBS arm was skipped" >&2; }
echo "done -> $OUT_DIR"
