#!/bin/bash
# Counts the work of the game's processor side in fixed replays, in instructions, and compares it with master's baseline: the same on a busy machine.
# Usage (Git Bash): bash tools/count.sh [--save FILE]     about 1 min
#   First build: bash tools/wsl.sh tools/build-vk-rustc.sh; then bash tools/wsl.sh EXAMPLES=world tools/build-rustc.sh, and the same with EXAMPLES=survivalcheck
#   soft: the software renderer, plain world; vk: the Vulkan build, plain world;
#   life, island, rivers, fight: those parts of the survival check, which play the real game without a picture.
#   "game" is the program's main thread: the rules, the world's building and what is handed to the driver. "drawing" is the software Vulkan driver's threads,
#   a stand-in for what the pictures cost a graphics card, not its time. The same build gives the same number to 0.01 %, so MORE or LESS means over 1 %.
#   What a count does not see: waiting for memory, the real graphics card, uneven frames. For those: tools/after-merge.sh --time.
#   --save writes the numbers to FILE as well. The baseline is build/after-merge/base.txt of the main checkout (tools/after-merge.sh keeps it).
[ "$1" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
SAVE=
case "${1:-}" in "") ;; --save) SAVE=${2:?FILE} ;; *) echo "usage: count.sh [--save FILE]" >&2; exit 2 ;; esac
cd "$(dirname "$0")/.."
MAIN=$(cd "$(git rev-parse --git-common-dir)/.." && pwd)
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/count; rm -f build/count/{soft,vk,life,island,rivers,fight}.txt; export MSYS_NO_PATHCONV=1
one() {  # NAME BINARY SCRIPT NAME=value...
  local n=$1 b=$2 s=$3; shift 3
  timeout "${LIMIT:-300}" node bridge/snapshot.mjs --script "tools/fixtures/$s.json" --out "build/count/$n.png" -- \
    wsl -d rattle -u root -- env "$@" python3 "$W/tools/count-work.py" "$W/build/count/$n.txt" "$W/build/$b" > "build/count/$n.log" 2>&1
}
one soft world-rustc final FANG_PLAIN=1 &
one vk worldvk-rustc final FANG_PLAIN=1 &
for p in life island rivers fight; do
  wsl -d rattle -u root -- python3 "$W/tools/count-work.py" "$W/build/count/$p.txt" "$W/build/survivalcheck-rustc" $p > "build/count/$p.log" 2>&1 < /dev/null &
done
wait
rc=0
for n in soft vk life island rivers fight; do
  if [ -s build/count/$n.txt ]; then awk -v n=$n '{print n, "game", $2; if (n=="vk") print n, "drawing", $4-$2}' build/count/$n.txt
  else echo "count.sh: $n gave no count (build/count/$n.log)" >&2; rc=1; fi
done > build/count/all
[ -z "$SAVE" ] || cp build/count/all "$SAVE"
BASE=$MAIN/build/after-merge/base.txt; [ -f "$BASE" ] || BASE=/dev/null
awk 'FILENAME==ARGV[1] && ARGV[1]!=ARGV[2] {b[$1" "$2]=$3; next}
  { k=$1" "$2; printf "%-6s %-8s %9.2f G", $1, $2, $3/1e9
    if (b[k]) { c=100*($3/b[k]-1); printf "  %+6.2f %%  %s", c, (c>1 ? "MORE" : (c<-1 ? "LESS" : "same")) }
    print "" }' "$BASE" build/count/all
[ "$BASE" != /dev/null ] || echo "no baseline yet: tools/after-merge.sh makes it on master"
exit $rc
