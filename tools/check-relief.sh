#!/bin/bash
# The settlement check of the mountain layer (FANG_RELIEF=1), by direct sampling: builds examples/reliefcheck with rustc (-D warnings), and for each of
# three seeds runs `reliefcheck settle SEED HALF_KM`, which generates the same square of the world with the layer off and on and requires that no
# kept town, connector road, lake, airfield pad or lot lies where the layer's height is above 0 or closer than the safety distance (600 units, 18 m)
# to such ground (the distance is found by sampling height_at along 24 rays, not by the estimate the layer itself uses). It prints the share of towns,
# lots, airfields, roads and lakes the layer drops, and how far from lifted ground the dropped and the kept ones are. Exit status 0 if all three
# seeds pass. Results: build/relief/settle-SEED.txt.
#   bash tools/check-relief.sh [HALF_KM]     (default 15: a square of 30 x 30 km round (12 km, 9 km) east of the spawn)
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-relief.sh $*"
  exit $?
fi
cd "$P"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
HALF=${1:-15}
O=build/relief
mkdir -p "$O"
EXAMPLES=reliefcheck bash tools/build-rustc.sh 2>&1 | grep -E '^(error|warning)' -A9 | head -40 || true
fail=0
for seed in dead-signal ashfall mirelands; do
  if ./build/reliefcheck-rustc settle "$seed" "$HALF" > "$O/settle-$seed.txt" 2>&1; then
    tail -1 "$O/settle-$seed.txt"
  else
    tail -3 "$O/settle-$seed.txt"
    fail=1
  fi
done
if [ $fail = 0 ]; then echo "OK"; else echo "FAILED"; exit 1; fi
