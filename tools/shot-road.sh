#!/bin/bash
# A still picture of a place on the island's roads (FANG_ROADS=1), offscreen, through tools/shot.sh: from BACK units behind it and UP above its ground.
# Usage (Git Bash): bash tools/shot-road.sh NAME X Y GROUND HEADING BACK UP PITCH [NAME=value ...]     writes build/shots/NAME.png
#   X, Y, GROUND and HEADING as `roadcheck spots SEED` prints them (tools/check-roads.sh --spots SEED). BACK 1300, UP 450, PITCH -16 is a good start.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
[ $# -ge 8 ] || { sed -n '2,4p' "$0"; exit 1; }
cd "$(dirname "$0")/.."
n=$1; h=$5; p=$8
at=$(awk -v x="$2" -v y="$3" -v g="$4" -v h="$5" -v b="$6" -v u="$7" 'BEGIN { r = h * 3.14159265 / 180; printf "%.0f %.0f %.0f", x - sin(r) * b, y + cos(r) * b, g + u }')
shift 8
exec bash tools/shot.sh "$n" $at "$h" "$p" FANG_ISLAND=1 FANG_ROADS=1 FANG_VK_LOOK=1 FANG_CARS=1 FANG_HOUSES=1 "$@"
