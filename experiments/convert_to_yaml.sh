#!/usr/bin/env bash
#   ./experiments/convert_to_yaml.sh [PATH ...]

set -u

declare -a MATRIX_FILES=()
if [[ $# -eq 0 ]]; then
  set -- matrix
fi
for arg in "$@"; do
  if [[ -f "$arg" ]]; then
    MATRIX_FILES+=("$arg")
  elif [[ -d "$arg" ]]; then
    while IFS= read -r f; do
      MATRIX_FILES+=("$f")
    done < <(find "$arg" -type f -name '*.matrix' | sort)
  else
    echo "Warning: '$arg' is not a file or directory, skipping" >&2
  fi
done

if [[ ${#MATRIX_FILES[@]} -eq 0 ]]; then
  echo "No .matrix files found." >&2
  exit 1
fi

echo "=== Matrix to YAML Converter (ITA-ECBS) ==="
echo "Found ${#MATRIX_FILES[@]} matrix files"
echo

success=0
errors=0
total=${#MATRIX_FILES[@]}
i=0

for matrix_file in "${MATRIX_FILES[@]}"; do
  i=$((i + 1))
  printf '[%d/%d] %s ... ' "$i" "$total" "$(basename "$matrix_file")"

  map_path=$(grep -m1 '^# *map:' "$matrix_file" | sed 's/^# *map:[[:space:]]*//' | tr -d '\r')
  if [[ -z "$map_path" ]]; then
    echo "FAIL (no '# map:' header)"
    errors=$((errors + 1))
    continue
  fi
  if [[ ! -f "$map_path" ]]; then
    echo "FAIL (map not found: $map_path)"
    errors=$((errors + 1))
    continue
  fi
  map_base=$(basename "$map_path")

  yaml_file="${matrix_file%.matrix}.yaml"
  out_dir=$(dirname "$yaml_file")
  mkdir -p "$out_dir"

  if awk -v mapfile="$map_path" -v mapbase="$map_base" '
    BEGIN {
      width = 0
      inmap = 0
      vid = 0
      y = 0
      while ((getline line < mapfile) > 0) {
        sub(/\r$/, "", line)
        if (line ~ /^width[ \t]/)  { split(line, a, /[ \t]+/); width = a[2] + 0; continue }
        if (line ~ /^height[ \t]/) { continue }
        if (line ~ /^type[ \t]/)   { continue }
        if (inmap == 0) {
          if (line ~ /^map[ \t]*$/) { inmap = 1 }
          continue
        }
        # grid row at height index y
        n = (width > 0 ? width : length(line))
        for (x = 0; x < n; x++) {
          c = substr(line, x + 1, 1)
          if (c == "@" || c == "T") continue
          vx[vid] = x
          vy[vid] = y
          vid++
        }
        y++
      }
      close(mapfile)
      nverts = vid
    }
    {
      sub(/\r$/, "", $0)
    }
    /^#/ {
      if ($0 ~ /^#[ \t]*n:/) { tmp = $0; sub(/^#[ \t]*n:[ \t]*/, "", tmp); n = tmp + 0 }
      next
    }
    /^Start positions:/ {
      s = $0
      sub(/^Start positions:[ \t]*/, "", s)
      nstart = split(s, starts, /[ \t]+/)
      next
    }
    {
      if (NF == 0) next
      agent_lines[++na] = $0
    }
    END {
      if (na == 0) { print "ERR: no agent rows" > "/dev/stderr"; exit 2 }
      print "agents:"
      for (i = 1; i <= na; i++) {
        print "- name: agent" (i - 1)
        print "  potentialGoals:"
        m = split(agent_lines[i], g, /[ \t]+/)
        for (j = 1; j <= m; j++) {
          v = g[j] + 0
          if (v < 0 || v >= nverts) { printf "ERR: goal vertex %d out of range (nverts=%d)\n", v, nverts > "/dev/stderr"; exit 3 }
          printf "  - [%d, %d]\n", vy[v], vx[v]
        }
        sv = starts[i] + 0
        if (sv < 0 || sv >= nverts) { printf "ERR: start vertex %d out of range (nverts=%d)\n", sv, nverts > "/dev/stderr"; exit 4 }
        printf "  start: [%d, %d]\n", vy[sv], vx[sv]
      }
      printf "map: %s\n", mapbase
    }
  ' "$matrix_file" > "$yaml_file"; then
    cp -n "$map_path" "$out_dir/$map_base" 2>/dev/null || true
    echo "OK -> $yaml_file"
    success=$((success + 1))
  else
    echo "FAIL (conversion error)"
    rm -f "$yaml_file"
    errors=$((errors + 1))
  fi
done

echo
echo "=== Done: $success ok, $errors errors (of $total) ==="
[[ $errors -eq 0 ]]
