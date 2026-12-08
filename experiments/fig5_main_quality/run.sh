#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
export OUT_DIR="$here/results"
export SOLVERS=${SOLVERS:-"ssp-lacam3 dbs-hungarian dbs-hungarian-lacam3 tact tact-lacam3"}
SCENARIOS=${SCENARIOS:-"hotspot eq-dist"}

# map|num_agents|r
HOTSPOT_CONFIGS="
  maze-32-32-4|50|8
  maze-32-32-4|100|14
  maze-32-32-4|150|18
  maze-32-32-4|200|22
  random-64-64-20|200|20
  random-64-64-20|400|35
  random-64-64-20|600|45
  random-64-64-20|800|55
  warehouse-10-20-10-2-1|200|16
  warehouse-10-20-10-2-1|400|26
  warehouse-10-20-10-2-1|600|36
  warehouse-10-20-10-2-1|800|45
  ost003d|200|20
  ost003d|400|30
  ost003d|600|45
  ost003d|800|60
  lak303d|200|30
  lak303d|400|45
  lak303d|600|55
  lak303d|800|60
  warehouse-20-40-10-2-1|200|21
  warehouse-20-40-10-2-1|400|32
  warehouse-20-40-10-2-1|600|41
  warehouse-20-40-10-2-1|800|48
  den520d|200|50
  den520d|400|55
  den520d|600|70
  den520d|800|85
  Paris_1_256|200|19
  Paris_1_256|400|30
  Paris_1_256|600|39
  Paris_1_256|800|48
"

# map|num_agents|d
EQDIST_CONFIGS="
  maze-32-32-4|50|40
  maze-32-32-4|100|40
  maze-32-32-4|150|40
  maze-32-32-4|200|40
  random-64-64-20|200|43
  random-64-64-20|400|43
  random-64-64-20|600|43
  random-64-64-20|800|43
  warehouse-10-20-10-2-1|200|76
  warehouse-10-20-10-2-1|400|76
  warehouse-10-20-10-2-1|600|76
  warehouse-10-20-10-2-1|800|76
  ost003d|200|143
  ost003d|400|143
  ost003d|600|143
  ost003d|800|143
  lak303d|200|173
  lak303d|400|173
  lak303d|600|173
  lak303d|800|173
  warehouse-20-40-10-2-1|200|154
  warehouse-20-40-10-2-1|400|154
  warehouse-20-40-10-2-1|600|154
  warehouse-20-40-10-2-1|800|154
  den520d|200|187
  den520d|400|187
  den520d|600|187
  den520d|800|187
  Paris_1_256|200|183
  Paris_1_256|400|183
  Paris_1_256|600|183
  Paris_1_256|800|183
"

for scenario in $SCENARIOS; do
  if [ "$scenario" = hotspot ]; then
    SCENARIO=hotspot CONFIGS="$HOTSPOT_CONFIGS" bash "$here/../run.sh"
  else
    SCENARIO=eq-dist CONFIGS="$EQDIST_CONFIGS" bash "$here/../run.sh"
  fi
done
echo "done -> $OUT_DIR"
