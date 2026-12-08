#!/bin/bash
# Required environment:
#   SCENARIO   hotspot | eq-dist | random
#   CONFIGS    "map|num_agents|param"
#              param is the hotspot radius r, the EQ-DIST distance d, or empty for random (e.g. "maze-32-32-4|200|")
#              
#   OUT_DIR    directory for the JSON records
# Optional (defaults in parentheses):
#   SOLVERS (tact-lacam3)   
#   INSTANCE_SEEDS (1..10)
#   SOLVER_SEEDS (0 1 2)
#   TIME_LIMIT (10)
#   REVISE_SEC (6)
#   K (10)
#   ALPHA (0.2)
#   SIGMA (5)
#   SIGMA_END (-1)
#   P (8)
#   OBJECTIVE (sol)
#   EVAL_BUDGET_SEC (0)
#   MAX_ITERATIONS (0)
#   SEQUENTIAL (0)
#   MAPS ("")     
#   RUN_TAG ("")  appended to result file names;
set -eu
cd "$(dirname "$0")/.."
BIN=./target/release/tact
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }

SCENARIO=${SCENARIO:?set SCENARIO (hotspot | eq-dist | random)}
CONFIGS=${CONFIGS:?set CONFIGS ("map|num_agents|param" entries)}
OUT_DIR=${OUT_DIR:?set OUT_DIR}
INSTANCE_DIR=${INSTANCE_DIR:-$OUT_DIR/../instances}

SOLVERS=${SOLVERS:-tact-lacam3}
INSTANCE_SEEDS=${INSTANCE_SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
SOLVER_SEEDS=${SOLVER_SEEDS:-"0 1 2"}
TIME_LIMIT=${TIME_LIMIT:-10}
REVISE_SEC=${REVISE_SEC:-6}
K=${K:-10}
ALPHA=${ALPHA:-0.2}
SIGMA=${SIGMA:-5}
SIGMA_END=${SIGMA_END:--1}
P=${P:-8}
OBJECTIVE=${OBJECTIVE:-sol}
EVAL_BUDGET_SEC=${EVAL_BUDGET_SEC:-0}
MAX_ITERATIONS=${MAX_ITERATIONS:-0}
SEQUENTIAL=${SEQUENTIAL:-0}
MAPS=${MAPS:-}
RUN_TAG=${RUN_TAG:-}
HOTSPOT_CENTER=${HOTSPOT_CENTER:-random}

mkdir -p "$OUT_DIR" "$INSTANCE_DIR"
tag=${RUN_TAG:+_$RUN_TAG}

for cfg in $CONFIGS; do
  IFS='|' read -r mapbase n param <<<"$cfg"
  if [ -n "$MAPS" ]; then
    case " $MAPS " in *" $mapbase "*) ;; *) continue ;; esac
  fi
  map="map/$mapbase.map"

  for is in $INSTANCE_SEEDS; do
    inst="$INSTANCE_DIR/${SCENARIO}_${mapbase}_n${n}_is${is}.matrix"
    if [ ! -f "$inst" ]; then
      case "$SCENARIO" in
        hotspot)
          "$BIN" gen-ta --map "$map" --num-agents "$n" --k "$K" --seed "$is" \
            --hotspot --num-clusters 1 --cluster-radius "$param" \
            --targets-per-cluster "$K" --avoid-distance 0 --hotspot-center "$HOTSPOT_CENTER" \
            --out "$inst" >/dev/null ;;
        eq-dist)
          "$BIN" gen-ta --map "$map" --num-agents "$n" --k "$K" --seed "$is" \
            --eq-dist --eq-dist-d "$param" --out "$inst" >/dev/null ;;
        random)
          "$BIN" gen-ta --map "$map" --num-agents "$n" --k "$K" --seed "$is" \
            --out "$inst" >/dev/null ;;
        *) echo "unknown SCENARIO: $SCENARIO" >&2; exit 1 ;;
      esac
    fi

    param_labels=()
    case "$SCENARIO" in
      hotspot) param_labels=(--label "r=$param") ;;
      eq-dist) param_labels=(--label "d=$param") ;;
    esac

    for solver in $SOLVERS; do
      solver_args=()
      case "$solver" in
        tact-lacam3|dbs-hungarian-lacam3) solver_args+=(--revise-sec "$REVISE_SEC") ;;
      esac
      [ "$SEQUENTIAL" = 1 ] && solver_args+=(--sequential)

      for ss in $SOLVER_SEEDS; do
        out="$OUT_DIR/${SCENARIO}_${mapbase}_n${n}_is${is}_ss${ss}_${solver}${tag}.json"
        [ -f "$out" ] && continue
        echo "[$SCENARIO] $mapbase n=$n is=$is ss=$ss $solver${tag}"
        "$BIN" solve --map "$map" --ta "$inst" \
          --solver "$solver" --time-limit-sec "$TIME_LIMIT" --seed "$ss" \
          --alpha "$ALPHA" --sigma "$SIGMA" "--sigma-end=$SIGMA_END" \
          --num-parallel "$P" --objective "$OBJECTIVE" \
          --eval-budget-sec "$EVAL_BUDGET_SEC" --max-iterations "$MAX_ITERATIONS" \
          ${solver_args[@]+"${solver_args[@]}"} \
          --result-out "$out" \
          --label "scenario=$SCENARIO" --label "instance_seed=$is" \
          ${param_labels[@]+"${param_labels[@]}"} >/dev/null \
          || echo "FAILED: $out" >&2
      done
    done
  done
done
