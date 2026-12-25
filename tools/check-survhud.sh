#!/bin/bash
# Checks survival's inventory and container windows: scripted mouse and keys through build/worldvk-rustc (offscreen, no window), and
# the program's own log (FANG_SURVHUD_LOG) must say that clicks and keys took, moved, used, wore, bound and dropped the right things.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-survhud.sh     logs and last frames in build/survhud/
#   It aims at cells by the layout of a 1280 x 720 frame (survhud.rs, Layout): a cell is 30 pixels.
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
# refuse NAME PATTERN WHAT: none does
refuse() {
  if grep -qE -- "$2" build/survhud/$1.txt; then echo "FAIL  $1: $3 (a line matches: $2)"; failed=1; else echo "PASS  $1: $3"; fi
}

I=8589934592; E=1024; X=128; M=549755813888; ENTER=64; LEFT=1; RIGHT=2; UP=4; DOWN=8; R=262144; CTRL=1073741824

# The script being written (S) and where its pointer is (CX, CY). A segment is [frames, keys, dx, dy, buttons].
# A container is open from the start: no I to open the window.
found() { S="[[10,0]"; CX=269; CY=75; }                               # on the first thing found
begin() { S="[[10,0],[1,$I],[3,0]"; CX=$1; CY=$2; }                  # the pointer opens on the marked cell
press() { S+=",[1,$1],[3,0]"; }                                      # a key
go()    { S+=",[1,0,$(($1 - CX)),$(($2 - CY))],[2,0]"; CX=$1; CY=$2; }
click() { S+=",[2,0,0,0,1],[2,0]"; }
twice() { click; click; }
drag()  { local k=${3:-0}; S+=",[2,$k,0,0,1],[1,$k,$(($1 - CX)),$(($2 - CY)),1],[2,$k,0,0,1],[3,$k]"; CX=$1; CY=$2; }
shut()  { S+=",[1,$I],[5,0]]"; }

# The start (demo "carry"): a pistol in hand, a bat on the side; beans (two cans), bandages (3) and rounds (45) in the jeans, two
# water bottles in a daypack. Keys: 1 pistol, 2 beans, 3 water, 4 bandages. The player is hungry, thirsty and hurt ("low").
# Cells of a 1280 x 720 frame: the pistol's box (448,243), the bat's (448,327); the jeans' grid from (493,45), the daypack's from (718,45).

begin 448 243; go 523 75; twice; go 733 90; drag 823 150; press $X; shut
run mouse low,carry "$S"
expect mouse "event used: Canned beans" "a double click eats the beans"
expect mouse "bag .*in-back@3,2:waterx1 .*mark in-back@3,2" "a drag moves the water, held by its middle"
expect mouse "event dropped: Water bottle" "X drops the marked thing"
expect mouse "open 0 \| ground" "I closes, and it lies on the ground"

# keys only: up to the jeans, right into them, E eats; right to the daypack's water, M picks it up, right twice, M puts it down; X drops it
begin 448 243; press $UP; press $RIGHT; press $E; press $RIGHT; press $RIGHT; press $RIGHT; press $RIGHT; press $M; press $RIGHT; press $RIGHT; press $M; press $X; shut
run keys low,carry "$S"
expect keys "event used: Canned beans" "E eats the beans"
expect keys "bag .*in-back@2,1:waterx1 .*mark in-back@2,1" "M, right, right, M moves the water"
expect keys "event dropped: Water bottle" "X drops it"
expect keys "open 0 \| ground" "I closes"

# the mark goes with the pointer: resting on the beans E eats them, without a click
begin 448 243; go 523 75; press $E; shut
run hover low,carry "$S"
expect hover "mark in-legs@0,0 open 1" "the mark goes with the pointer"
expect hover "event used: Canned beans" "E uses what the pointer is on"

# a double click on the bat takes it in hand, and the pistol goes where there is room
begin 448 243; go 448 327; twice; shut
run hold carry "$S"
expect hold "bag .*hands:batx1.*mark side open 1" "a double click takes the bat in hand"
expect hold "bag .*in-back@[0-9],[0-9]:pistolx1.*hands:batx1|bag .*hands:batx1.*in-back@[0-9],[0-9]:pistolx1" "the pistol goes into the pack"

# R turns what is dragged; Ctrl takes half a stack; a drag onto a key of the hotbar binds it
begin 448 243
go 733 60; S+=",[2,0,0,0,1],[1,$R,0,0,1],[2,0,0,0,1],[1,0,30,90,1],[2,0,0,0,1],[3,0]"; CX=763; CY=150
go 628 90; drag 733 180 $CTRL
go 763 60; drag 640 655
shut
run turn carry "$S"
expect turn "bag .*in-back@1,3:waterx1 turned" "R turns what is dragged"
expect turn "bag .*in-legs@4,1:ammo9x22 .*in-back@0,4:ammo9x23" "Ctrl takes half a stack"
expect turn "keys 1:pistol 2:beans 4:bandage 5:water" "a drag onto a key of the hotbar binds it"

# a jacket with beans and two bandages lies at one's feet: I opens it beside the bag; its things are dragged and taken out; the empty
# jacket is picked up and worn, and the T-shirt goes into the hands
begin 561 243; go 269 75; drag 651 90; go 329 179; click; go 561 243; press $I; press $E; press $I; CX=448; CY=243; twice; shut
run jacket jacket "$S"
expect jacket "open 1 \| lying jacket 0,0:beansx1 2,0:bandagex2" "the jacket is open beside the bag"
expect jacket "bag .*in-legs@0,0:beansx1.*lying jacket 2,0:bandagex2" "a drag takes the beans out of it"
expect jacket "event picked up: Bandage" "a click on take all takes the rest"
expect jacket "event picked up: Jacket" "E picks the empty jacket up"
expect jacket "bag .*top:jacketx1.*hands:teex1|bag .*hands:teex1.*top:jacketx1" "a double click puts it on, and the T-shirt is in the hands"

# a searched container: click the first thing, then what moved into its place; a click on "take all" takes the rest
found; click; click; go 269 191; click; shut
run found found "$S"
expect found "event picked up: Canned beans" "a click takes a found thing"
expect found "found waterx1 ammo9x15 bandagex3" "... and it leaves the container"
expect found "found ammo9x15 bandagex3 " "the next click takes what moved into that place"
expect found "event picked up: Bandage" "a click on take all takes the rest"
expect found "bag .*hands:waterx1 in-legs@4,0:bandagex3 in-legs@4,1:ammo9x15 .*\| found \|" "everything is taken, the bottle into the hands for want of room"
expect found "open 0 \| ground" "I closes"

# keys: Enter takes the marked thing, right and Enter another; E takes all that is left, E again closes the empty container
found; press $ENTER; press $RIGHT; press $ENTER; press $E; press $E; S+="]"
run foundkeys found "$S"
expect foundkeys "event picked up: Canned beans" "Enter takes the marked thing"
expect foundkeys "event picked up: 9mm rounds" "right, Enter takes the second of the rest"
expect foundkeys "\| found \| ground" "E takes all"
expect foundkeys "open 0 \| ground" "E closes the empty container, and the bag with it"

# from the container an arrow goes over into the bag, X drops what is marked there; left again and Enter takes
S="[[10,0],[3,0]"
for k in 1 2 3 4 5 6; do press $RIGHT; done; press $X
for k in 1 2 3 4 5; do press $LEFT; done; press $ENTER; S+="]"
run across carry,found "$S"
expect across "mark in-legs@" "right, over the things found, goes into the bag"
expect across "event dropped" "X drops what is marked beside a container"
expect across "event picked up" "left goes back into the container, Enter takes"

# a narrow, high frame: the same window, smaller
S="[[10,0],[3,0]"; press $ENTER; S+="]"
run narrow carry,found "$S" 500x900
expect narrow "event picked up: Canned beans" "Enter takes in a narrow frame"

# with only the bag open E is the bag's and leaves the floor alone: drop the beans, go to the water, E drinks, the beans stay
begin 448 243; press $UP; press $RIGHT; press $X; press $RIGHT; press $RIGHT; press $RIGHT; press $RIGHT; press $E; S+=",[5,0]]"
run floor low,carry "$S"
expect floor "event used: Water bottle" "E drinks"
expect floor "event dropped: Canned beans" "... with the dropped beans on the floor"
refuse floor "event picked up" "E leaves the floor alone"

# pictures of the window, to look at: the bag, and with a jacket that lies there
S="[[10,0],[1,$I],[3,0]"; CX=448; CY=243; go 523 75; S+="]"
run look low,carry "$S"
S="[[10,0],[1,$I],[8,0]]"
run lookjacket carry,jacket "$S"
exit $failed
