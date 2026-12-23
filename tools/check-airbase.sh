#!/bin/bash
# The airfields' compounds (FANG_ROADS=1): fence closed but for the gate, a car gets through, surfaces clear, buildings apart, on nine seeds.
# world/airbasecheck builds the chunks and reads their obstacles. Linux (from Git Bash: bash tools/wsl.sh tools/check-airbase.sh), about 20 s.
#   tools/check-airbase.sh [SEED ...]        the check (default: nine seeds)
#   tools/check-airbase.sh --where SEED      places worth a picture, for tools/shot-road.sh
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
D=build/airbase
mkdir -p $D
EXAMPLES=airbasecheck bash tools/build-rustc.sh
if [ "$1" = "--where" ]; then
  exec build/airbasecheck-rustc where "$2"
fi
[ $# -gt 0 ] || set -- dead-signal ashfall mirelands cinder-fork salt-flats greenwater hollow-creek northwind salt-and-iron
pids=()
for s in "$@"; do
  build/airbasecheck-rustc "$s" > "$D/$s.txt" 2>&1 &
  pids+=($!)
done
bad=0
k=0
for s in "$@"; do
  wait "${pids[$k]}" || bad=1
  k=$((k + 1))
  echo "== $s: $(grep -c '^PASS' "$D/$s.txt") PASS, $(grep -c '^FAIL' "$D/$s.txt") FAIL"
  grep -v '^PASS' "$D/$s.txt" || true
done
[ $bad = 0 ] && echo "ALL PASS" || { echo "FAIL"; exit 1; }
