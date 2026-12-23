#!/bin/bash
# The island's road signs (worldgen's signs.rs): off every road, lot and water, none over another, one for every junction and gate, every arrow followed
# to the place it names. The game's six seeds (worldlib's game.rs) and three more. Linux (from Git Bash: bash tools/wsl.sh tools/check-signs.sh), about 30 s.
#   tools/check-signs.sh [SEED ...]          the check
#   tools/check-signs.sh --spots SEED        places worth a picture, for tools/shot-road.sh
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
. tools/crates.sh
D=build/signs
mkdir -p $D
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o $D/libworldgen.rlib "$(crate_dir worldgen)/src/lib.rs"
rustc --edition 2021 -O -D warnings --extern worldgen=$D/libworldgen.rlib -o $D/signcheck "$(crate_dir signcheck)/src/main.rs"
if [ "$1" = "--spots" ]; then
  exec $D/signcheck spots "$2"
fi
[ $# -gt 0 ] || set -- dead-signal ashfall mirelands cinder-fork salt-flats greenwater hollow-creek northwind salt-and-iron
pids=()
for s in "$@"; do
  $D/signcheck check "$s" > "$D/$s.txt" 2>&1 &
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
