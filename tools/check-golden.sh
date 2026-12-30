#!/bin/bash
# Checks the world generator (world/worldgen) against the original JavaScript game: builds world/worldcheck with rustc and compares its
# samples (noise, towns, roads, lots, lakes, colours; the lots beside our streets, which are not the original's) with the original's own functions (tools/golden/golden.mjs; needs the original's sources).
# Lakes are compared as the original rolls them (Seed::rolled); that the game's keep off the roads is check-lakes.sh's to check.
#   bash tools/check-golden.sh          from Git Bash on Windows (node here, the compiler in WSL); about 10 s
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build/golden
rm -f build/worldcheck-rustc   # a failed build must not check the old binary
bash tools/wsl.sh EXAMPLES=worldcheck tools/build-rustc.sh > build/golden/build.txt 2>&1
[ -f build/worldcheck-rustc ] || { tail -20 build/golden/build.txt; echo "FAIL build"; exit 1; }
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
MSYS_NO_PATHCONV=1 wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- "$W/build/worldcheck-rustc" > build/golden/samples.bin || { echo "FAIL worldcheck"; exit 1; }
MSYS_NO_PATHCONV=1 wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- "$W/build/worldcheck-rustc" streets 6 dead-signal ashfall mirelands cinder-fork x "Zombie Seed 42" > build/golden/streets.txt || { echo "FAIL worldcheck streets"; exit 1; }
node tools/golden/golden.mjs --streets build/golden/streets.txt --file build/golden/samples.bin > build/golden/report.txt
rc=$?
grep -E "^(FAIL|lakes of regions|all exact|[0-9]+ section)" build/golden/report.txt
exit $rc
