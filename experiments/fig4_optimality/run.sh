#!/bin/bash
# External dependency: ITA-CBS2 (the ITA-ECBS implementation of Tang et al.),
# built separately; point ITA_BIN at the binary (default ../ITA-CBS2/build/ITA_ECBS).
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
BIN=./target/release/tact
ITA_BIN=${ITA_BIN:-../ITA-CBS2/build/ITA_ECBS}
OUT_DIR="$here/results"
INSTANCE_DIR="$here/instances"
mkdir -p "$OUT_DIR" "$INSTANCE_DIR"

MAP=random-32-32-10
AGENT_COUNTS="16 32 64 128"
INSTANCE_SEEDS=${INSTANCE_SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
WEIGHTS="1.00 1.10"
ITA_TIMEOUT=${ITA_TIMEOUT:-10}
EQ_D=22

radius_for() { case "$1" in 16) echo 5;; 32) echo 7;; 64) echo 11;; 128) echo 16;; esac; }

hotspot_configs=""
eqdist_configs=""
for n in $AGENT_COUNTS; do
  hotspot_configs="$hotspot_configs $MAP|$n|$(radius_for "$n")"
  eqdist_configs="$eqdist_configs $MAP|$n|$EQ_D"
done

export OUT_DIR INSTANCE_DIR INSTANCE_SEEDS
export SOLVERS="tact dbs-hungarian"
SCENARIO=hotspot HOTSPOT_CENTER=corner CONFIGS="$hotspot_configs" bash experiments/run.sh
SCENARIO=eq-dist CONFIGS="$eqdist_configs" bash experiments/run.sh

if [ ! -x "$ITA_BIN" ]; then
  echo "ITA_ECBS not found at $ITA_BIN; skipped the ITA-ECBS arm" >&2
  echo "(build ITA-CBS2 and set ITA_BIN to rerun this part)" >&2
  exit 0
fi

run_ita() {
  local yaml=$1 w=$2 out_yaml=$3
  rm -f "$out_yaml"
  "$ITA_BIN" -i "$yaml" -o "$out_yaml" -w "$w" >/dev/null 2>&1 &
  local pid=$!
  ( sleep "$ITA_TIMEOUT" && kill -9 "$pid" 2>/dev/null ) & local killer=$!
  wait "$pid" 2>/dev/null || true
  kill -9 "$killer" 2>/dev/null || true
  wait "$killer" 2>/dev/null || true
}

for scenario in hotspot eq-dist; do
  for n in $AGENT_COUNTS; do
    if [ "$scenario" = hotspot ]; then param_label="r=$(radius_for "$n")"; else param_label="d=$EQ_D"; fi
    for is in $INSTANCE_SEEDS; do
      inst="$INSTANCE_DIR/${scenario}_${MAP}_n${n}_is${is}.matrix"
      [ -f "$inst" ] || { echo "missing instance: $inst" >&2; continue; }
      yaml="${inst%.matrix}.yaml"
      [ -f "$yaml" ] || bash "$here/../convert_to_yaml.sh" "$inst" >/dev/null

      for w in $WEIGHTS; do
        out="$OUT_DIR/${scenario}_${MAP}_n${n}_is${is}_ita-w${w}.json"
        [ -f "$out" ] && continue
        echo "[$scenario] $MAP n=$n is=$is ita-ecbs w=$w"
        start_ms=$(python3 -c 'import time;print(int(time.time()*1000))')
        run_ita "$yaml" "$w" "$yaml.out"
        end_ms=$(python3 -c 'import time;print(int(time.time()*1000))')
        cost=""
        if [ -s "$yaml.out" ]; then
          cost=$(grep -E '^[[:space:]]*cost:' "$yaml.out" | head -1 | awk '{print $2}')
        fi
        rm -f "$yaml.out"
        SCENARIO_L=$scenario N=$n IS=$is W=$w COST=$cost TA=$inst MAPFILE="map/$MAP.map" \
        PARAM="$param_label" TIMEOUT=$ITA_TIMEOUT ELAPSED=$((end_ms - start_ms)) OUTP=$out \
        python3 - <<'PY'
import json, os
cost = os.environ["COST"]
pk, pv = os.environ["PARAM"].split("=")
rec = {
    "format_version": 1,
    "instance": {
        "map": os.environ["MAPFILE"],
        "ta": os.environ["TA"],
        "num_agents": int(os.environ["N"]),
    },
    "labels": {
        "scenario": os.environ["SCENARIO_L"],
        "instance_seed": os.environ["IS"],
        pk: pv,
    },
    "config": {
        "solver": "ita-ecbs",
        "weight": float(os.environ["W"]),
        "time_limit_sec": float(os.environ["TIMEOUT"]),
    },
    "result": {
        "solved": bool(cost),
        "flowtime": int(cost) if cost else None,
        "elapsed_ms": int(os.environ["ELAPSED"]),
    },
}
with open(os.environ["OUTP"], "w") as f:
    json.dump(rec, f, indent=2)
PY
      done
    done
  done
done
echo "done -> $OUT_DIR"
