#!/bin/bash
# How fast and how even the game's prototypes run on this machine: each plays by itself for 20 s in a hidden window, one after another, without vertical sync.
# Usage (Git Bash, after tools/build-vk-win.sh): bash tools/bench.sh [NAME ...]     squad airlift onslaught royale survival; without a name all, about 2.5 min
#   prints for each the usual frame in ms, the slowest of 100 and of 1000, the worst, and the step from one frame to the next, which is what one sees as jitter
#   SIZE=2560x1440  the picture     SECS=20  measured, after 8 s to load     NAME=value pairs go to the program. Every frame's ms: build/bench/NAME.txt
# Times, so only as good as the machine is idle: run it with nothing else going on. To compare two versions of the code use tools/count.sh.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
[ -f build/worldvk.exe ] || { echo "bench: no build/worldvk.exe: bash tools/wsl.sh tools/build-vk-win.sh" >&2; exit 2; }
size=${SIZE:-2560x1440} secs=${SECS:-20}
names=() more=()
for a in "$@"; do case "$a" in *=*) more+=("$a") ;; *) names+=("$a") ;; esac; done
[ ${#names[@]} = 0 ] && names=(squad airlift onslaught royale survival)
mkdir -p build/bench
printf '%s, hidden window, no vertical sync, %s s each\n%-10s %8s %8s %8s %8s %8s %10s %10s\n' "$size" "$secs" "" fps "usual ms" "1 in 100" "1/1000" worst "step usual" "1 in 100"
bad=0
for n in "${names[@]}"; do
  set -- FANG_SURVIVAL=1
  case "$n" in
    squad) set -- "$@" "FANG_CMD=squad auto" ;;
    airlift) set -- "$@" "FANG_CMD=airlift auto" ;;
    onslaught) set -- "$@" "FANG_CMD=onslaught auto 240" ;;
    royale) set -- "$@" FANG_ROYALE=1 ;;
    survival) ;;
    *) echo "bench: no $n" >&2; exit 2 ;;
  esac
  env FANG_VK_HEADLESS=1 FANG_VK_VSYNC=0 FANG_VK_SIZE="$size" FANG_VK_SECONDS=$((secs + 8)) FANG_VK_HIST_AFTER=8 FANG_VK_TIMES="build/bench/$n.txt" "$@" "${more[@]}" \
    timeout $((secs + 60)) ./build/worldvk.exe --window > "build/bench/$n.log" 2>&1
  line=$(grep -a "^worldvk: even:" "build/bench/$n.log" | tr -d '\r')
  if [ -z "$line" ]; then echo "$n: no frames, see build/bench/$n.log"; bad=1; continue; fi
  echo "$line" | sed 's/[^0-9. ]//g' | awk -v n="$n" '{printf "%-10s %8.0f %8.2f %8.2f %8.2f %8.2f %10.2f %10.2f\n", n, 1000/$1, $1, $4, $7, $8, $9, $12}'
done
exit $bad
