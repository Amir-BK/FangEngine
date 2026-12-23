#!/bin/bash
# The island's road network (worldgen's isleroads.rs) on six seeds: every town joined, no crossing without a junction, nothing in a lake, no road that ends in
# nothing. Pictures of the plans go to build/roads/. Linux (from Git Bash: bash tools/wsl.sh tools/check-roads.sh), about 20 s.
#   tools/check-roads.sh [SEED ...]          the check (default: six seeds)
#   tools/check-roads.sh --spots SEED        places worth a picture, for tools/shot-road.sh
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
. tools/crates.sh
D=build/roads
mkdir -p $D
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o $D/libworldgen.rlib "$(crate_dir worldgen)/src/lib.rs"
rustc --edition 2021 -O -D warnings --extern worldgen=$D/libworldgen.rlib -o $D/roadcheck "$(crate_dir roadcheck)/src/main.rs"
if [ "$1" = "--spots" ]; then
  exec $D/roadcheck spots "$2"
fi
[ $# -gt 0 ] || set -- dead-signal ashfall mirelands hollow-creek northwind salt-and-iron
pids=()
for s in "$@"; do
  $D/roadcheck plan "$s" "$D/$s.png" > "$D/$s.txt" 2>&1 &
  pids+=($!)
done
bad=0
k=0
for s in "$@"; do
  wait "${pids[$k]}" || bad=1
  k=$((k + 1))
  echo "== $s"
  cat "$D/$s.txt"
done
[ $bad = 0 ] && echo "ALL PASS" || { echo "FAIL"; exit 1; }
