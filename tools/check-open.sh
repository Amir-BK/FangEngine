#!/bin/bash
# How open the island is: places to land an An-2 away from the airfields, and that there is wood left (world/opencheck), on three seeds at once.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-open.sh [--no-build] [KM]   KM: a place every so many km (default 2)
# It prints some of the strips it finds: x, y of the middle and the heading, for `tp X Y` in the console (F1) or tools/shot.sh.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
mkdir -p build
if [ "$1" = "--no-build" ]; then shift
else EXAMPLES=opencheck bash tools/build-rustc.sh > build/opencheck.txt 2>&1 || { tail -20 build/opencheck.txt; echo "FAIL build"; exit 1; }
fi
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
pids=()
for s in 0 1 2; do build/opencheck-rustc "${1:-2}" $s > "$out/$s" 2>&1 & pids+=($!); done
bad=0
for s in 0 1 2; do
  wait "${pids[$s]}" || bad=$((bad + 1))
  cat "$out/$s"
done
if [ $bad = 0 ]; then echo "ALL PASS"; else echo "$bad of 3 seeds FAILED"; exit 1; fi
