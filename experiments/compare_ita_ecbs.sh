#!/usr/bin/env bash
set -u

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$REPO/target/release/tact"
ITA="../ITA-CBS2/build/ITA_ECBS"
MAP_NAME="random-32-32-10"
MAP_FILE="$REPO/map/$MAP_NAME.map"
SCEN="${SCENARIO:-clustered}"
case "$SCEN" in clustered|equidist) ;; *) echo "bad SCENARIO: $SCEN (use clustered|equidist)"; exit 1 ;; esac
if [ "$SCEN" = equidist ]; then
  OUT_CSV="$REPO/results/compare_ita_ecbs_${MAP_NAME}_eqdist_pow2n128_tl10.csv"
  REUSE_TAPF_CSV="${REUSE_TAPF_CSV:-$REPO/results/compare_ita_ecbs_${MAP_NAME}_eqdist_pow2_tl10.csv}"
else
  OUT_CSV="$REPO/results/compare_ita_ecbs_${MAP_NAME}_pow2n128_tl10.csv"
  REUSE_TAPF_CSV="${REUSE_TAPF_CSV:-$REPO/results/compare_ita_ecbs_${MAP_NAME}_pow2_tl10.csv}"
fi
TMP_DIR=/tmp/cmp_ita_ecbs
mkdir -p "$TMP_DIR"

AGENT_COUNTS=(16 32 64 128)
INSTANCE_SEEDS=$(seq 1 10)
K=10                          # targets per agent
TPC=10
EQ_D=22
TAPF_TL=10
ITA_TIMEOUT=10
WEIGHTS=(1.00 1.10)
TAPF_ARGS=(--alpha 0.2 --sigma 5 --num-parallel 8)

seeds_for() { if [ "$1" -le 64 ]; then echo "0 1 2"; else echo "0"; fi; }

radius_for() { case "$1" in 16) echo 5;; 32) echo 7;; 64) echo 11;; 128) echo 16;; 256) echo 23;; *) echo "no radius for N=$1" >&2; exit 1;; esac; }

[ -x "$BIN" ] || { echo "build tapf first: (cd $REPO && cargo build --release)"; exit 1; }
[ -x "$ITA" ] || { echo "ITA_ECBS not found at $ITA"; exit 1; }
[ -f "$MAP_FILE" ] || { echo "map not found: $MAP_FILE"; exit 1; }

run_ita() {
  local yaml="$1" w="$2" tag="$3"
  local out="$TMP_DIR/$tag.out.yaml"
  rm -f "$out"
  local start end elapsed cost solved=0 timed=0
  start=$(python3 -c 'import time;print(time.time())')
  "$ITA" -i "$yaml" -o "$out" -w "$w" >/dev/null 2>&1 &
  local pid=$!
  ( sleep "$ITA_TIMEOUT" && kill -9 "$pid" 2>/dev/null ) & local killer=$!
  wait "$pid" 2>/dev/null
  kill -9 "$killer" 2>/dev/null; wait "$killer" 2>/dev/null
  end=$(python3 -c 'import time;print(time.time())')
  elapsed=$(python3 -c "print(round($end-$start,3))")
  cost=""
  if [[ -s "$out" ]]; then
    cost=$(grep -E '^[[:space:]]*cost:' "$out" | head -1 | awk '{print $2}')
    [[ -n "$cost" ]] && solved=1
  fi
  if [[ $solved -eq 0 ]] && (( $(echo "$elapsed >= $ITA_TIMEOUT - 1" | bc -l) )); then timed=1; fi
  echo "$cost,$elapsed,$solved,$timed"
}

HDR="scenario,agents,seed,tapf_best_soc,tapf_mean_soc,tapf_lb"
for w in "${WEIGHTS[@]}"; do HDR="$HDR,ita_w${w}_cost,ita_w${w}_time,ita_w${w}_solved"; done
echo "$HDR" > "$OUT_CSV"

for SCENARIO in "$SCEN"; do
  for N in "${AGENT_COUNTS[@]}"; do
    if [[ "$SCENARIO" == clustered ]]; then
      R=$(radius_for "$N")
      DIR="$REPO/matrix/$MAP_NAME/agents$N/clustered_corners_c1_r${R}_tpa${TPC}_dist0"
    elif [[ "$SCENARIO" == equidist ]]; then
      DIR="$REPO/matrix/$MAP_NAME/agents$N/equidist_k${K}_d${EQ_D}"
    else
      DIR="$REPO/matrix/$MAP_NAME/agents$N/uniform_k${K}"
    fi
    mkdir -p "$DIR"
    echo
    echo "######## scenario=$SCENARIO  N=$N ########"
    for s in $INSTANCE_SEEDS; do
      MTX="$DIR/seed$s.matrix"
      if [[ ! -f "$MTX" ]]; then
        if [[ "$SCENARIO" == clustered ]]; then
          "$BIN" gen-ta --map "$MAP_FILE" --num-agents "$N" --k "$K" --seed "$s" \
            --hotspot --num-clusters 1 --cluster-radius "$R" --targets-per-cluster "$TPC" --avoid-distance 0 \
            --out "$MTX" >/dev/null || { echo "gen-ta failed (N=$N s=$s)"; continue; }
        elif [[ "$SCENARIO" == equidist ]]; then
          "$BIN" gen-ta --map "$MAP_FILE" --num-agents "$N" --k "$K" --seed "$s" \
            --eq-dist --eq-dist-d "$EQ_D" \
            --out "$MTX" >/dev/null || { echo "gen-ta failed (N=$N s=$s)"; continue; }
        else
          "$BIN" gen-ta --map "$MAP_FILE" --num-agents "$N" --k "$K" --seed "$s" \
            --out "$MTX" >/dev/null || { echo "gen-ta failed (N=$N s=$s)"; continue; }
        fi
      fi
      "$REPO/experiments/convert_to_yaml.sh" "$MTX" >/dev/null 2>&1
      YAML="${MTX/matrix\//yaml/}"; YAML="${YAML%.matrix}.yaml"

      reuse_line=""
      if [[ -n "$REUSE_TAPF_CSV" && -f "$REUSE_TAPF_CSV" ]]; then
        reuse_line=$(awk -F, -v sc="$SCENARIO" -v n="$N" -v s="$s" \
          'NR>1 && $1==sc && $2==n && $3==s {print $4","$5","$6; exit}' "$REUSE_TAPF_CSV")
      fi
      if [[ -n "$reuse_line" ]]; then
        IFS=',' read -r tapf_best tapf_mean lb <<<"$reuse_line"
      else
        socs=(); lb=""
        for rs in $(seeds_for "$N"); do
          line=$("$BIN" solve --map "$MAP_FILE" --ta "$MTX" --seed "$rs" --time-limit-sec "$TAPF_TL" "${TAPF_ARGS[@]}" 2>/dev/null | grep '^best:')
          soc=$(echo "$line" | sed -n 's/.*soc=\([0-9]*\).*/\1/p')
          lb=$(echo "$line" | sed -n 's/.*lb=\([0-9]*\).*/\1/p')
          [[ -n "$soc" ]] && socs+=("$soc")
        done
        if [[ ${#socs[@]} -eq 0 ]]; then
          tapf_best=""; tapf_mean=""
        else
          tapf_best=$(printf '%s\n' "${socs[@]}" | sort -n | head -1)
          tapf_mean=$(printf '%s\n' "${socs[@]}" | awk '{s+=$1;n++} END{printf "%.1f", s/n}')
        fi
      fi

      row="$SCENARIO,$N,$s,$tapf_best,$tapf_mean,$lb"
      note=""
      for w in "${WEIGHTS[@]}"; do
        IFS=',' read -r c t sv _ <<<"$(run_ita "$YAML" "$w" "n${N}_${SCENARIO}_s${s}_w${w//./}")"
        row="$row,$c,$t,$sv"
        note="$note | w$w=${c:--}(${t}s,solved=$sv)"
      done
      echo "$row" >> "$OUT_CSV"
      printf "  seed=%-2s tapf_best=%-5s mean=%-6s lb=%-5s%s\n" \
        "$s" "$tapf_best" "$tapf_mean" "$lb" "$note"
    done
  done
done

echo
echo "Saved per-instance CSV: $OUT_CSV"
wi=0
for w in "${WEIGHTS[@]}"; do
  cost_col=$((7 + wi * 3)); solved_col=$((cost_col + 2)); wi=$((wi + 1))
  echo
  echo "=== Summary w=$w (mean over solved instances; fail = timeout count) ==="
  awk -F',' -v C="$cost_col" -v S="$solved_col" -v W="$w" 'NR>1 {
      key=$1" N="$2; tot[key]++;
      if($S==1){ n[key]++; tb[key]+=$4; ic[key]+=$C;
        if($C>0){ gap[key]+=($4-$C)/$C*100; gn[key]++ } }
    }
    END{
      printf "%-20s %7s %6s %12s %12s %9s\n","scenario","solved","fail","tapf_soc","ITA_w"W,"gap%";
      for(k in tot){
        printf "%-20s %7d %6d %12s %12s %9s\n", k, n[k]+0, tot[k]-n[k],
          (n[k]?sprintf("%.1f",tb[k]/n[k]):"-"), (n[k]?sprintf("%.1f",ic[k]/n[k]):"-"),
          (gn[k]?sprintf("%.2f%%",gap[k]/gn[k]):"-");
      }
    }' "$OUT_CSV" | sort
done
