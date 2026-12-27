#!/bin/bash
# Takes one still picture of the world with this checkout's build/worldvk-rustc: offscreen on the real GPU, no window, deterministic.
# Usage (Git Bash): bash tools/shot.sh NAME X Y ALT HEADING PITCH [NAME=value ...]     writes build/shots/NAME.png and prints its sha1
#   X, Y, ALT in game units (3 cm; ALT above zero), HEADING in compass degrees (0 north, 90 east), PITCH in degrees above the horizon.
#   BIN=NAME (environment) another program of build/, e.g. a copy of worldvk-rustc from before a change.
#   FRAMES=n (environment) frames to run before the picture, default 900 (the view of 24 chunks is full after about 720).
#   EVERY=n (environment) a picture every n frames too: build/shots/NAME-FRAME.png (room-sheet.sh, with FANG_VK_TOUR: many places in one run).
#   It has all that the game has (0 turns a part off, e.g. FANG_VK_CLOUDS=0; fangvk/README.md, "The full game"); extra NAME=value pairs go to the program, e.g. FANG_VK_VIEW=44.
#   Viewpoints on the default seed: 1627130 -262805 12000 297 -8 (town, airfield, roads to the horizon); 1595953 -112432 9000 180 -4.
[ "$1" = "--help" ] && { sed -n '2,9p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
[ $# -ge 6 ] || { sed -n '2,9p' "$0"; exit 1; }
n=$1; x=$2; y=$3; a=$4; h=$5; p=$6; shift 6
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/shots
echo "[[${FRAMES:-900},0]]" > build/shots/$n.json
export MSYS_NO_PATHCONV=1
node bridge/snapshot.mjs --script build/shots/$n.json --out build/shots/$n.png ${EVERY:+--every $EVERY} -- wsl -d rattle -u root -- env \
  VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  FANG_VK_SIZE=${SIZE:-1280x720} FANG_VK_START=$x,$y,$a,$h,$p "$@" "$W/build/${BIN:-worldvk-rustc}" 2>&1 | grep -E "^wrote|skyscene:|error" || true
sha1sum build/shots/$n.png
