#!/usr/bin/env bash
set -u

BIN=../ITA-CBS2/build/ITA_ECBS
PROJ_ROOT=.
WEIGHT="${1:-1.0}"
YAML_BASE="${2:-$PROJ_ROOT/yaml}"
OUT_CSV="$PROJ_ROOT/ita_ecbs_results.csv"
TMP_DIR=/tmp/ita_ecbs_outs
TIMEOUT_S=30

mkdir -p "$TMP_DIR"

if [[ ! -x "$BIN" ]]; then
  echo "Error: ITA_ECBS binary not found/executable at $BIN" >&2
  echo "Build it: (cd ../ITA-CBS2/build && cmake .. && cmake --build . --target ITA_ECBS)" >&2
  exit 1
fi

declare -a YAML_FILES=()
while IFS= read -r f; do
  YAML_FILES+=("$f")
done < <(find "$YAML_BASE" -type f -name '*.yaml' | sort)

if [[ ${#YAML_FILES[@]} -eq 0 ]]; then
  echo "No .yaml files found under $YAML_BASE" >&2
  echo "Run convert_to_yaml.sh first." >&2
  exit 1
fi

echo "=== ITA-ECBS batch (weight=$WEIGHT, timeout=${TIMEOUT_S}s) ==="
echo "YAML dir: $YAML_BASE   (${#YAML_FILES[@]} files)"
echo "Output  : $OUT_CSV"
echo

echo "map,agents,seed,weight,cost,runtime_s,solved,timed_out" > "$OUT_CSV"

meta_from_path() {
  local p="$1"
  MAP=$(echo "$p" | sed -nE 's#.*/yaml/([^/]+)/.*#\1#p')
  AGENTS=$(echo "$p" | sed -nE 's#.*/agents([0-9]+)/.*#\1#p')
  SEED=$(basename "$p" .yaml | sed -nE 's#.*seed([0-9]+).*#\1#p')
}

for YAML in "${YAML_FILES[@]}"; do
  meta_from_path "$YAML"
  rel=$(basename "$(dirname "$YAML")")/$(basename "$YAML")
  OUT_TMP="$TMP_DIR/$(echo "$YAML" | tr '/.' '__').out.yaml"
  rm -f "$OUT_TMP"

  START=$(python3 -c 'import time; print(time.time())')
  "$BIN" -i "$YAML" -o "$OUT_TMP" -w "$WEIGHT" > /dev/null 2>&1 &
  BIN_PID=$!
  ( sleep "$TIMEOUT_S" && kill -9 "$BIN_PID" 2>/dev/null ) &
  KILLER_PID=$!
  wait "$BIN_PID" 2>/dev/null
  kill -9 "$KILLER_PID" 2>/dev/null
  wait "$KILLER_PID" 2>/dev/null
  END=$(python3 -c 'import time; print(time.time())')
  ELAPSED=$(python3 -c "print(round($END - $START, 4))")

  SOLVED=0
  TIMED_OUT=0
  COST=""
  if [[ -s "$OUT_TMP" ]]; then
    COST=$(grep -E '^[[:space:]]*cost:' "$OUT_TMP" | head -1 | awk '{print $2}')
    if [[ -n "$COST" ]]; then SOLVED=1; fi
  fi
  if [[ $SOLVED -eq 0 ]] && (( $(echo "$ELAPSED >= $TIMEOUT_S - 1" | bc -l) )); then
    TIMED_OUT=1
  fi

  echo "$MAP,$AGENTS,$SEED,$WEIGHT,$COST,$ELAPSED,$SOLVED,$TIMED_OUT" >> "$OUT_CSV"
  echo "[$rel] solved=$SOLVED timed_out=$TIMED_OUT cost=$COST elapsed=${ELAPSED}s"
done

echo
echo "Saved: $OUT_CSV"
