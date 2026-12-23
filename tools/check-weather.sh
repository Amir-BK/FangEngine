#!/bin/bash
# Checks the weather rules (worldgen::weather, ZombieGame's spells, wind, wetness, gusts, lightning) on their own and writes their golden output.
# It builds weathercheck with rustc and runs its self-check; the comparison with the ORIGINAL JavaScript is node tools/golden/weather.mjs (see below).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/wsl.sh tools/check-weather.sh     about 30 s
#   Compare the golden with the original (node is on Windows, the original is read from D:/Repositories/ZombieGame), from Git Bash in this checkout:
#     node tools/golden/weather.mjs --file build/weather-golden.txt
#   The file is written here on the Linux side (writing it to /mnt line by line is slow), then copied into build/, so the Windows path reads it.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/weathercheck-rustc build/weather-golden.txt   # a failed build must not check the old binary
EXAMPLES=weathercheck bash tools/build-rustc.sh > build/weather-build.txt 2>&1 || { tail -20 build/weather-build.txt; echo "FAIL build"; exit 1; }
rc=0
./build/weathercheck-rustc > build/weather-check.txt 2>&1 || rc=1
grep -E "^(PASS|FAIL|ALL PASS|[0-9]+ of)" build/weather-check.txt
if grep -q "^ALL PASS" build/weather-check.txt; then echo "PASS weathercheck self-check ($(grep -c '^PASS' build/weather-check.txt) checks)"; else echo "FAIL weathercheck self-check"; rc=1; fi
tmp=$(mktemp)
./build/weathercheck-rustc golden > "$tmp" || rc=1
cp "$tmp" build/weather-golden.txt && rm -f "$tmp"
echo "golden written: build/weather-golden.txt ($(grep -c '^G ' build/weather-golden.txt) lines)"
if command -v node > /dev/null; then
  node tools/golden/weather.mjs --file build/weather-golden.txt || rc=1
else
  echo "golden not compared here (no node in WSL): from Git Bash run: node tools/golden/weather.mjs --file build/weather-golden.txt"
fi
exit $rc
