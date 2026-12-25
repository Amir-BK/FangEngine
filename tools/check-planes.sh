#!/bin/bash
# Checks that no two faces that look different lie in one plane, where they would flicker: all furniture, roads, rooms and the cable car (world/planecheck).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-planes.sh [--no-build] [list] [PART ...]   list: every pair in the chunks; the part "outsides" (the island's other places, which still have such faces) only by name
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
mkdir -p build
if [ "$1" = "--no-build" ]; then shift
else EXAMPLES=planecheck bash tools/build-rustc.sh > build/planecheck.txt 2>&1 || { tail -20 build/planecheck.txt; echo "FAIL build"; exit 1; }
fi
list=
if [ "$1" = "list" ]; then list=list; shift; fi
parts=("$@")
[ $# = 0 ] && parts=(furniture lift lattice organic island-gate highway-junction country-junction gravel-junction track-junction)
# the parts do not depend on each other: all at once
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
pids=()
for p in "${parts[@]}"; do build/planecheck-rustc "$p" $list > "$out/$p" 2>&1 & pids+=($!); done
bad=0
for k in "${!parts[@]}"; do
  wait "${pids[$k]}" || bad=$((bad + 1))
  grep -v "^ALL PASS\|^[0-9]* FAILED" "$out/${parts[$k]}"
done
if [ $bad = 0 ]; then echo "ALL PASS"; else echo "$bad of ${#parts[@]} parts FAILED"; exit 1; fi
