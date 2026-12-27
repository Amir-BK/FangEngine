#!/bin/bash
# How hard the survival game's nights are: a simple simulated player plays nights 1, 2, 3 and 5 at eight places in seven ways.
# Usage (Git Bash or Linux, after `EXAMPLES=survivalcheck tools/build-rustc.sh`): bash tools/survival-balance.sh     about 30 s
#   Prints per way and night: how many of the 8 lived, their mean lowest health, mean kills. Every run is in build/balance/.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}"; run="wsl -d rattle -u root --" ;; *) run="" ;; esac
export MSYS_NO_PATHCONV=1
mkdir -p build/balance
for p in 0 1 2 3 4 5 6 7; do $run "$W/build/survivalcheck-rustc" balance $p > build/balance/$p.txt 2>&1 & done
wait
cat build/balance/[0-7].txt | awk '
  /^way /{ sub(/^way /, ""); k = $1 + 0; sub(/^[0-9]+: /, ""); name[k] = $0 }
  /^BALANCE/ && $5 != "nohouse" { i = $3 " " $4; runs[i]++; if ($5 == "lived") lived[i]++; low[i] += $7; kills[i] += $11 }
  END { split("1 2 3 5", nights, " "); printf "%-16s", "way"; for (n = 1; n <= 4; n++) printf " | night %-15s", nights[n]; print "";
    for (k = 0; k < 7; k++) { printf "%-16s", name[k]; for (n = 1; n <= 4; n++) { i = k " " nights[n]; r = runs[i] ? runs[i] : 1; printf " | %d/%d low %3d kills %2d", lived[i], runs[i], low[i] / r, kills[i] / r } print "" } }'
