#!/bin/bash
# Pictures of a shared world's boats with no server (world/worldvk/src/seascene.rs), by day and by night, offscreen through tools/shot.sh,
# after tools/build-vk-rustc.sh.
# Usage (Git Bash): bash tools/sea-shots.sh [SCENE ...]     writes build/shots/sea-SCENE-day.png and -night.png; no SCENE: all of them
#   SCENE rowing motor ferry shore oars helm bench rail; and by name only: fence (a car through a fence in a town: FRAMES=602 has the planks, 640 the gap)
#   TIMES=day or night (environment): only that one; FRAMES as shot.sh takes it, default 600; FANG_SHORE_PLACE=1..7 the passenger's place
[ "$1" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
scenes=${*:-rowing motor ferry shore oars helm bench rail}
for s in $scenes; do
  for t in ${TIMES:-day night}; do
    case $t in day) clock=13:00 ;; night) clock=23:30 ;; *) echo "TIMES: day or night" >&2; exit 2 ;; esac
    FRAMES=${FRAMES:-600} bash tools/shot.sh "sea-$s-$t" 1627130 -262805 12000 297 -8 FANG_SHORE=$s FANG_TIME=$clock FANG_SHORE_PLACE=${FANG_SHORE_PLACE:-1}
  done
done
