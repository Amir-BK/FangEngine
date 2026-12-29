#!/bin/bash
# The island's power grid (worldgen's power.rs) on the six seeds of the game and three more: stands off water, roads, lots and approaches, wires high enough and over no town, every
# line from the station. Plans go to build/power/. Linux (from Git Bash: bash tools/wsl.sh tools/check-power.sh), about 30 s.
#   tools/check-power.sh [SEED ...]          the check (default: all nine)
#   tools/check-power.sh --spots SEED        places worth a picture, as NAME X Y ALT HEADING PITCH for tools/shot.sh (with FANG_ISLAND=1)
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
. tools/crates.sh
D=build/power
mkdir -p $D
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o $D/libworldgen.rlib "$(crate_dir worldgen)/src/lib.rs"
rustc --edition 2021 -O -D warnings --extern worldgen=$D/libworldgen.rlib -o $D/powercheck "$(crate_dir powercheck)/src/main.rs"
if [ "$1" = "--spots" ]; then
  exec $D/powercheck spots "$2"
fi
[ $# -gt 0 ] || set -- dead-signal ashfall mirelands cinder-fork salt-flats greenwater hollow-creek northwind salt-and-iron
pids=()
for s in "$@"; do
  $D/powercheck plan "$s" "$D/$s.png" > "$D/$s.txt" 2>&1 &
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
