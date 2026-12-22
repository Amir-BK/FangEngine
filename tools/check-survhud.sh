#!/bin/bash
# Checks survival's bag and container windows: scripted mouse and keys through build/worldvk-rustc (offscreen, no window), and the
# program's own log (FANG_SURVHUD_LOG) must say that clicks and keys took, moved, used and dropped the right things.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-survhud.sh     logs and last frames in build/survhud/
#   It aims at pockets by the layout of a 1280 x 720 frame (survhud.rs, Layout): a pocket is 70 pixels from the next.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/survhud
export MSYS_NO_PATHCONV=1
failed=0

# run NAME DEMO SCRIPT [SIZE]
run() {
  echo "$3" > build/survhud/$1.json
  node bridge/snapshot.mjs --script build/survhud/$1.json --out build/survhud/$1.png -- wsl -d rattle -u root -- env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
    FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_SIZE=${4:-1280x720} FANG_SURVHUD_LOG=1 FANG_SURVHUD_DEMO=$2 "$W/build/worldvk-rustc" > build/survhud/$1.log 2>&1
  grep "survhud:" build/survhud/$1.log > build/survhud/$1.txt
}
# expect NAME PATTERN WHAT: some line of the log matches
expect() {
  if grep -qE -- "$2" build/survhud/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (no line matches: $2)"; failed=1; fi
}

I=8589934592; E=1024; X=128; M=549755813888; T=16384; LEFT=1; RIGHT=2; UP=4; DOWN=8
# the start: the bag holds 0 pistol, 1 bat, 2 beans x3, 3 water x2, 4 bandage x3, 5 ammo x45; the player is hungry, thirsty and hurt
open="[10,0],[1,$I],[3,0]"
# double click on the beans (pocket 2), drag the water (pocket 3) down to pocket 8, X drops it, I closes
run mouse low,carry "[$open,[1,0,140,0],[2,0],[2,0,0,0,1],[2,0],[2,0,0,0,1],[2,0],[25,0],[1,0,70,0],[2,0],[2,0,0,0,1],[1,0,0,70,1],[2,0,0,0,1],[3,0],[1,$X],[3,0],[1,$I],[5,0]]"
expect mouse "event used: Canned beans" "a double click eats the beans"
expect mouse "bag .* 2:beansx2 " "one can fewer"
expect mouse "bag .* 8:waterx2 .*mark 8" "a drag moves the water to pocket 8"
expect mouse "event dropped: Water bottle" "X drops the marked stack"
expect mouse "open 0 \| ground 1" "I closes, and it lies on the ground"
# the same with keys only: right twice to the beans, E eats; right, down: pocket 8; up to 3, M picks the water up, down, M puts it down; X drops it
run keys low,carry "[$open,[1,$RIGHT],[2,0],[1,$RIGHT],[2,0],[1,$E],[3,0],[1,$RIGHT],[2,0],[1,$M],[2,0],[1,$DOWN],[2,0],[1,$M],[3,0],[1,$X],[3,0],[1,$I],[5,0]]"
expect keys "event used: Canned beans" "E eats the beans"
expect keys "bag .* 8:waterx2 .*mark 8" "M, down, M moves the water"
expect keys "event dropped: Water bottle" "X drops it"
expect keys "open 0 \| ground 1" "I closes"
# double click on the pistol takes it in hand; on the bat likewise
run hold carry "[$open,[1,0,70,0],[2,0],[2,0,0,0,1],[2,0],[2,0,0,0,1],[3,0],[1,$I],[5,0]]"
expect hold "hand 1 mark 1 open 1" "a double click takes the bat in hand"
# a searched container: click the first thing, click the next one, T takes the rest
run found found "[[10,0],[2,0,0,0,1],[3,0],[2,0,0,0,1],[3,0],[1,$T],[5,0],[1,$I],[5,0]]"
expect found "event picked up: Canned beans" "a click takes a found thing"
expect found "found waterx1 ammo9x15 bandagex3" "... and it leaves the container"
expect found "open 1 \| found ammo9x15 bandagex3 " "the next click takes what moved into that place"
expect found "event picked up: Bandage" "T takes all"
expect found "bag 0:beansx2 1:waterx1 2:bandagex3 3:ammo9x15 .*\| found \|" "everything is in the bag"
expect found "open 0 \| ground 0" "I closes the container and the bag"
# the same with keys: E takes the marked thing, right and E another
run foundkeys found "[[10,0],[1,$E],[3,0],[1,$RIGHT],[2,0],[1,$E],[3,0],[1,$I],[5,0]]"
expect foundkeys "event picked up: Canned beans" "E takes the marked thing"
expect foundkeys "event picked up: Ammo|event picked up: 9mm rounds" "right, E takes the second of the rest"
# the "take all" line by a click (it is 116 pixels under the first thing)
run takeall found "[[10,0],[1,0,0,116],[2,0],[2,0,0,0,1],[5,0],[1,$I],[5,0]]"
expect takeall "found \| ground 0" "a click on take all empties the container"
# from the container an arrow goes over into the bag (pocket 4, the bandage), E uses it, right goes back and E takes
run across low,carry,found "[[10,0],[1,$LEFT],[2,0],[1,$E],[3,0],[1,$RIGHT],[2,0],[1,$E],[5,0]]"
expect across "event used: Bandage" "left into the bag, E uses the bandage"
expect across "event picked up: Canned beans" "right into the container again, E takes"
# a narrow frame has the container under the bag: up into the bag (pocket 5), E takes it in hand, down again, E takes
run stacked carry,found "[[10,0],[1,$UP],[2,0],[1,$E],[3,0],[1,$DOWN],[2,0],[1,$E],[5,0]]" 500x900
expect stacked "hand 5 mark 5 open 1" "up into the bag, E"
expect stacked "event picked up: Canned beans" "down into the container, E takes"
exit $failed
