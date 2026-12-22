#!/bin/bash
# Checks that no road and no house stands in a lake: samples every road and lot in the lakes of three seeds, with grid and organic towns.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-lakes.sh [HALF_KM]     default 12 (a square of 24 km), about 40 s
#   Runs `reliefcheck wet SEED HALF_KM` (examples/reliefcheck), the three seeds at once. Results: build/lakes/wet-SEED.txt.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
O=build/lakes; mkdir -p $O
rm -f build/reliefcheck-rustc   # a failed build must not check the old binary
EXAMPLES=reliefcheck bash tools/build-rustc.sh > $O/build.txt 2>&1 || { tail -20 $O/build.txt; echo "FAIL build"; exit 1; }
seeds="dead-signal ashfall mirelands"
for s in $seeds; do ./build/reliefcheck-rustc wet $s "${1:-12}" > $O/wet-$s.txt 2>&1 & done
wait
rc=0
for s in $seeds; do
  if grep -q "^RESULT $s: no road or house stands in a lake" $O/wet-$s.txt; then echo "PASS $s ($(grep -o '[0-9]* lakes' $O/wet-$s.txt | head -1))"; else echo "FAIL $s"; tail -4 $O/wet-$s.txt; rc=1; fi
done
exit $rc
