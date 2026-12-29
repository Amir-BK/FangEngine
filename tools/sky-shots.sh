#!/bin/bash
# Pictures of a shared world's aircraft and jumpers with no server (world/worldvk/src/skyscene.rs), by day and by night, offscreen through
# tools/shot.sh, after tools/build-vk-rustc.sh.
# Usage (Git Bash): bash tools/sky-shots.sh [SCENE ...]     writes build/shots/sky-SCENE-day.png and -night.png; no SCENE: all of them
#   SCENE field pilot by300 far heli divers wreck cabin ride helicabin free fall crew full animals crowd (crowd also prints what 16 divers and 4 aircraft come to in vertices)
#   TIMES=day or night (environment): only that one; FRAMES as shot.sh takes it, default 600; FANG_SKY_PLACE=1..7 the passenger's place
[ "$1" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
scenes=${*:-field pilot by300 far heli divers wreck cabin ride helicabin free fall crew full animals crowd}
for s in $scenes; do
  for t in ${TIMES:-day night}; do
    case $t in day) clock=13:00 ;; night) clock=23:30 ;; *) echo "TIMES: day or night" >&2; exit 2 ;; esac
    FRAMES=${FRAMES:-600} bash tools/shot.sh "sky-$s-$t" 1627130 -262805 12000 297 -8 FANG_SKY=$s FANG_TIME=$clock FANG_SKY_PLACE=${FANG_SKY_PLACE:-1}
  done
done
