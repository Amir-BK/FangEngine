#!/bin/bash
# Records what the world sounds like (FANG_VK_SOUND=1, worldvk's sound.rs) in scripted runs, offscreen and without a sound device, and
# measures the recordings: loudness of each side for every second, holes, clicks. Nothing is played and no window opens.
# Usage (Git Bash): bash tools/hear-world.sh [drive|flight|flyby]     first: tools/build-vk-rustc.sh, tools/hear.sh (its binary measures)
#   drive    beside a parked car, in, off, a corner, the handbrake, standing, out      flight   the autopilot's circuit in the cockpit
#   flyby    the autopilot's take-off seen by a camera that stands on the ground, with other aeroplanes about
#   writes build/hear/world-NAME.wav, .png (a spectrogram), .txt (the measures) and .log (what was heard, second by second)
[ "$1" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/hear
export MSYS_NO_PATHCONV=1
record() { # NAME SCRIPT NAME=value...
  local n=$1; echo "$2" > build/hear/world-$n.json; shift 2
  node bridge/snapshot.mjs --script build/hear/world-$n.json --out build/hear/world-$n-end.png -- wsl -d rattle -u root --cd "$W" -- env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib FANG_VK_SIZE=640x360 FANG_VK_VIEW=4 \
    FANG_VK_SOUND=1 FANG_VK_SOUND_LOG=1 FANG_VK_SOUND_WAV=build/hear/world-$n.wav "$@" build/worldvk-rustc > build/hear/world-$n.log 2>&1
  wsl -d rattle -u root --cd "$W" -- build/hear-rustc look build/hear/world-$n.wav > build/hear/world-$n.txt 2>&1
  echo $? > build/hear/world-$n.exit
}
ran=${*:-drive flight flyby}
for r in $ran; do
  case $r in
    # keys: 65536 F, 4 forwards, 1 and 2 steer, 32 the handbrake, 8 backwards; a frame is 16 ms
    drive) record drive "[[60,0],[10,65536],[120,0],[110,4],[70,32],[100,0],[250,4],[60,5],[120,4],[120,0],[60,8],[120,0],[10,65536],[120,0]]" FANG_CARS=1 "FANG_CMD=tp car" & ;;
    flight) record flight "[[4000,0]]" FANG_AUTOPILOT=circuit FANG_FLIGHT_CAM=cockpit & ;;
    flyby) record flyby "[[3000,0]]" FANG_AUTOPILOT=takeoff FANG_FLIGHT_CAM=flyby FANG_TRAFFIC=12 & ;;
    *) echo "unknown run $r" >&2; exit 2 ;;
  esac
done
wait
status=0
for r in $ran; do
  [ "$(cat build/hear/world-$r.exit)" = 0 ] || status=1
  echo "$r: $(grep '^whole' build/hear/world-$r.txt)"; grep '^FAIL\|cannot' build/hear/world-$r.txt build/hear/world-$r.log
done
exit $status
