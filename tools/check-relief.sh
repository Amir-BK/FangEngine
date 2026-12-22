#!/bin/bash
# The settlement check of the mountain layer (FANG_RELIEF=1), by direct sampling: builds examples/reliefcheck with rustc (-D warnings), and for each of
# three seeds runs `reliefcheck settle SEED HALF_KM`, which generates the same square of the world with the layer off and on and requires that no
# kept town, connector road, lake, airfield pad or lot lies where the layer's height is above 0 or closer than the safety distance (600 units, 18 m)
# to such ground (the distance is found by sampling height_at along 24 rays, not by the estimate the layer itself uses). It prints the share of towns,
# lots, airfields, roads and lakes the layer drops, and how far from lifted ground the dropped and the kept ones are. Exit status 0 if all three
# seeds pass. Then the same for two squares of dead-signal centred on airfields E and A (half side 10 km). Results: build/relief/settle-SEED.txt and
# settle-dead-signal-E.txt, -A.txt. `reliefcheck settle SEED HALF_KM [CX_KM CY_KM]` takes the centre of the square (km; default (12, 9)).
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
rm -f build/reliefcheck-rustc   # a failed build must fail below, not check the old binary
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
# the squares round airfields E and A of dead-signal (centres in km: 1595953,-212432 and 665747,438175 units), half side 10 km (25 s each)
for run in "E 47.87859 -6.37296" "A 19.97241 13.14525"; do
  set -- $run
  if ./build/reliefcheck-rustc settle dead-signal 10 "$2" "$3" > "$O/settle-dead-signal-$1.txt" 2>&1; then
    echo "airfield $1: $(tail -1 "$O/settle-dead-signal-$1.txt")"
  else
    tail -3 "$O/settle-dead-signal-$1.txt"
    fail=1
  fi
done
if [ $fail = 0 ]; then echo "OK"; else echo "FAILED"; exit 1; fi
