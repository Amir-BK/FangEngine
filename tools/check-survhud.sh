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
    FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_SIZE=${4:-1280x720} FANG_SURVHUD_LOG=1 FANG_SURVHUD_DEMO=$2 "$W/build/worldvk-rustc" > build/survhud/$1.log 2>&1
  # the snapshot tool puts "[game] " before every chunk of the program's stderr, also inside a line: taken out before looking
  sed 's/\[game\] //g' build/survhud/$1.log | grep "survhud:" > build/survhud/$1.txt
}
# expect NAME PATTERN WHAT: some line of the log matches
expect() {
  if grep -qE -- "$2" build/survhud/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (no line matches: $2)"; failed=1; fi
}

I=8589934592; E=1024; X=128; M=549755813888; ENTER=64; LEFT=1; RIGHT=2; UP=4; DOWN=8
# the start: the bag holds 0 pistol, 1 bat, 2 beans x3, 3 water x2, 4 bandage x3, 5 ammo x45; the player is hungry, thirsty and hurt
open="[10,0],[1,$I],[3,0]"
# double click on the beans (pocket 2), drag the water (pocket 3) down to pocket 8, X drops it, I closes
run mouse low,carry "[$open,[1,0,140,0],[2,0],[2,0,0,0,1],[2,0],[2,0,0,0,1],[2,0],[25,0],[1,0,70,0],[2,0],[2,0,0,0,1],[1,0,0,70,1],[2,0,0,0,1],[3,0],[1,$X],[3,0],[1,$I],[5,0]]"
expect mouse "event used: Canned beans" "a double click eats the beans"
expect mouse "bag .* 2:beansx2 " "one can fewer"
expect mouse "bag .* 8:waterx2 .*mark 8" "a drag moves the water to pocket 8"
expect mouse "event dropped: Water bottle" "X drops the marked stack"
expect mouse "open 0 \| ground" "I closes, and it lies on the ground"
# the same with keys only: right twice to the beans, E eats; right, down: pocket 8; up to 3, M picks the water up, down, M puts it down; X drops it
run keys low,carry "[$open,[1,$RIGHT],[2,0],[1,$RIGHT],[2,0],[1,$E],[3,0],[1,$RIGHT],[2,0],[1,$M],[2,0],[1,$DOWN],[2,0],[1,$M],[3,0],[1,$X],[3,0],[1,$I],[5,0]]"
expect keys "event used: Canned beans" "E eats the beans"
expect keys "bag .* 8:waterx2 .*mark 8" "M, down, M moves the water"
expect keys "event dropped: Water bottle" "X drops it"
expect keys "open 0 \| ground" "I closes"
# the mark goes with the pointer: resting on the beans (pocket 2) E eats them, without a click
run hover low,carry "[$open,[1,0,140,0],[3,0],[1,$E],[3,0],[1,$I],[5,0]]"
expect hover "mark 2 open 1" "the mark goes with the pointer"
expect hover "event used: Canned beans" "E uses what the pointer is on"
# double click on the pistol takes it in hand; on the bat likewise
run hold carry "[$open,[1,0,70,0],[2,0],[2,0,0,0,1],[2,0],[2,0,0,0,1],[3,0],[1,$I],[5,0]]"
expect hold "hand 1 mark 1 open 1" "a double click takes the bat in hand"
# a searched container: click the first thing, then what moved into its place; a click on the "take all" line (116 pixels under
# the first thing) takes the rest
run found found "[[10,0],[2,0,0,0,1],[3,0],[2,0,0,0,1],[3,0],[1,0,0,116],[2,0],[2,0,0,0,1],[5,0],[1,$I],[5,0]]"
expect found "event picked up: Canned beans" "a click takes a found thing"
expect found "found waterx1 ammo9x15 bandagex3" "... and it leaves the container"
expect found "found ammo9x15 bandagex3 " "the next click takes what moved into that place"
expect found "event picked up: Bandage" "a click on take all takes the rest"
expect found "bag 0:beansx2 1:waterx1 2:bandagex3 3:ammo9x15 .*\| found \|" "everything is in the bag"
expect found "open 0 \| ground" "I closes"
# keys: Enter takes the marked thing, right and Enter another; E takes all that is left, E again closes the empty container
run foundkeys found "[[10,0],[1,$ENTER],[3,0],[1,$RIGHT],[2,0],[1,$ENTER],[3,0],[1,$E],[5,0],[1,$E],[5,0]]"
expect foundkeys "event picked up: Canned beans" "Enter takes the marked thing"
expect foundkeys "event picked up: 9mm rounds" "right, Enter takes the second of the rest"
expect foundkeys "\| found \| ground" "E takes all"
expect foundkeys "open 0 \| ground" "E closes the empty container, and the bag with it"
# from the container an arrow goes over into the bag (pocket 4, the bandage), Enter uses it, right goes back and Enter takes;
# then left again, X drops the marked pocket
run across low,carry,found "[[10,0],[1,$LEFT],[2,0],[1,$ENTER],[3,0],[1,$RIGHT],[2,0],[1,$ENTER],[3,0],[1,$LEFT],[2,0],[1,$X],[5,0]]"
expect across "event used: Bandage" "left into the bag, Enter uses the bandage"
expect across "event picked up: Canned beans" "right into the container again, Enter takes"
expect across "event dropped" "X drops the marked pocket beside a container"
# a narrow frame has the container under the bag: up into the bag (pocket 5), Enter takes it in hand, down again, Enter takes
run stacked carry,found "[[10,0],[1,$UP],[2,0],[1,$ENTER],[3,0],[1,$DOWN],[2,0],[1,$ENTER],[5,0]]" 500x900
expect stacked "hand 5 mark 5 open 1" "up into the bag, Enter"
expect stacked "event picked up: Canned beans" "down into the container, Enter takes"
# with only the bag open E is the bag's and leaves the floor alone: drop the beans, mark the water, E drinks, the beans stay
run floor low,carry "[$open,[1,$RIGHT],[2,0],[1,$RIGHT],[2,0],[1,$X],[3,0],[1,$RIGHT],[2,0],[1,$E],[5,0]]"
expect floor "event used: Water bottle" "E drinks"
expect floor "event dropped: Canned beans" "... with the dropped beans on the floor"
if grep -q "event picked up" build/survhud/floor.txt; then echo "FAIL  floor: E picked something up"; failed=1; else echo "PASS  floor: E leaves the floor alone"; fi
exit $failed
