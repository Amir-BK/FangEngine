#!/bin/bash
# Checks survival's inventory window: scripted mouse and keys through build/worldvk-rustc (offscreen, no window), and the program's
# own log (FANG_SURVHUD_LOG) must say that clicks, drags and keys took, moved, used, wore, bound and dropped the right things.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-survhud.sh     logs and pictures in build/survhud/
#   It aims at cells by the layout of a 1280 x 720 frame (worldlib invwin.rs; the log's "layout" line): a cell is 38 pixels.
#   The gamepad is in survivalcheck (inventory.rs): a script plays alone, without a pad.
#   JOBS=n (environment): runs at a time, default 5.   DRAW=wsl|exe: who draws, see tools/drawn.sh
[ "$1" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
. tools/drawn.sh
rm -rf build/survhud   # a run that fails must not pass on the last log
mkdir -p build/survhud
export MSYS_NO_PATHCONV=1
failed=0

# run NAME DEMO SCRIPT [SIZE]: in the background, JOBS at a time. What is expected of the logs is kept in ASKED, and looked at when all have run
ASKED=()
run() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-5}" ]; do wait -n; done; play "$@" & }
play() {
  echo "$3" > build/survhud/$1.json
  node bridge/snapshot.mjs --script build/survhud/$1.json --out build/survhud/$1.png -- "${DRAWN[@]}" \
    FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_SIZE=${4:-1280x720} FANG_SURVHUD_LOG=1 FANG_SURVHUD_DEMO=$2 "$DRAWN_GAME" > build/survhud/$1.log 2>&1
  # the snapshot tool puts "[game] " before every chunk of the program's stderr, also inside a line: taken out before looking
  sed 's/\[game\] //g' build/survhud/$1.log | grep "survhud:" > build/survhud/$1.txt
}
# expect NAME PATTERN WHAT: some line of the log matches
expect() { ASKED+=("$(printf '%q ' look_expect "$@")"); }
refuse() { ASKED+=("$(printf '%q ' look_refuse "$@")"); }
last() { ASKED+=("$(printf '%q ' look_last "$@")"); }
look_expect() {
  if grep -qE -- "$2" build/survhud/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (no line matches: $2)"; failed=1; fi
}
# refuse NAME PATTERN WHAT: none does
look_refuse() {
  if [ -s build/survhud/$1.txt ] && ! grep -qE -- "$2" build/survhud/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (a line matches, or no log: $2)"; failed=1; fi
}
# last NAME PATTERN WHAT: the last line about the bag matches
look_last() {
  if grep "survhud: bag " build/survhud/$1.txt | tail -1 | grep -qE -- "$2"; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (the last is: $(grep 'survhud: bag ' build/survhud/$1.txt | tail -1))"; failed=1; fi
}

I=8589934592; E=1024; X=128; M=549755813888; ENTER=64; LEFT=1; RIGHT=2; UP=4; DOWN=8; R=262144; CTRL=1073741824

# The script being written (S) and where its pointer is (CX, CY). A segment is [frames, keys, dx, dy, buttons, wheel].
# A container is open from the start: no I to open the window.
found() { S="[[10,0]"; CX=62; CY=119; }                              # on the first thing found
begin() { S="[[10,0],[1,$I],[3,0]"; CX=505; CY=444; }                # the window opens with the pointer on the hands
press() { S+=",[1,$1],[3,0]"; }                                      # a key
go()    { S+=",[1,0,$(($1 - CX)),$(($2 - CY))],[2,0]"; CX=$1; CY=$2; }
click() { S+=",[2,0,0,0,1],[2,0]"; }
twice() { click; click; }
drag()  { local k=${3:-0}; S+=",[2,$k,0,0,1],[1,$k,$(($1 - CX)),$(($2 - CY)),1],[2,$k,0,0,1],[3,$k]"; CX=$1; CY=$2; }
hold()  { S+=",[2,0,0,0,1],[1,0,$(($1 - CX)),$(($2 - CY)),1],[4,0,0,0,1]"; CX=$1; CY=$2; }   # and does not let go
wheel() { S+=",[1,0,0,0,0,$1],[3,0]"; }
shut()  { S+=",[1,$I],[5,0]]"; }

# Middles at 1280 x 720. The places: head 432,94; top 432,176; hands 505,444; sidearm 660,340; melee 660,444. A cell (x, y) of the jeans' grid:
# 745+38x, 100+38y; of the daypack's: 745+38x, 210+38y; of what lies at one's feet first ("lying0"): 43+38x, 100+38y. A key k of the hotbar (1 to 9): 460+36k, 677.
# The start (demo "carry"): a pistol in hand, a bat in the place for blades; beans (two cans), bandages (3) and rounds (45) in the jeans, two
# water bottles in a daypack. Keys: 1 pistol, 2 beans, 3 water, 4 bandages. The player is hungry, thirsty and hurt ("low").

begin; go 745 100; twice; go 745 248; drag 859 324; press $X; shut
run mouse low,carry "$S"
expect mouse "layout cell 38 panel 24,24,968,629 .* in-legs@0,0=726,81 in-back@0,0=726,191" "the layout is the one this check aims at"
expect mouse "event used: Canned beans" "a double click eats the beans"
expect mouse "bag .*in-back@3,2:waterx1 .*mark in-back@3,2" "a drag moves the water, held by its middle"
expect mouse "event dropped: Water bottle" "X drops the marked thing"
last mouse "open 0 \| ground" "I closes, and it lies on the ground"

# keys only: up to the legs, right to the sidearm's place and into the daypack, up to the water, up again to the beans in the jeans, E eats; down to the water,
# M picks it up, right twice, M puts it down; X drops it
begin; press $UP; press $RIGHT; press $RIGHT; press $UP; press $UP; press $UP; press $E; press $DOWN; press $M; press $RIGHT; press $RIGHT; press $M; press $X; shut
run keys low,carry "$S"
expect keys "event used: Canned beans" "E eats the beans"
expect keys "bag .*in-back@2,[0-9]:waterx1 .*mark in-back@2" "M, right, right, M moves the water"
expect keys "event dropped: Water bottle" "X drops it"
last keys "open 0 \| ground" "I closes"

# the mark goes with the pointer: resting on the beans E eats them, without a click
begin; go 745 100; press $E; shut
run hover low,carry "$S"
expect hover "mark in-legs@0,0 open 1" "the mark goes with the pointer"
expect hover "event used: Canned beans" "E uses what the pointer is on"

# a double click on the bat takes it in hand, and the pistol goes into the sidearm's place
begin; go 660 444; twice; shut
run hold carry "$S"
expect hold "bag .*hands:batx1.*mark melee open 1" "a double click takes the bat in hand"
expect hold "bag .*sidearm:pistolx1.*hands:batx1|bag .*hands:batx1.*sidearm:pistolx1" "the pistol goes into its own place"

# every weapon in a place of its own: two long guns, a sidearm, an axe, and one in the hands; a double click changes the hands' with the sidearm
begin; go 660 340; twice; shut
run armed armed "$S"
expect armed "bag .*hands:pistolx1.*sidearm:revolverx1.*shoulder:akx1.*shoulder 2:smgx1.*melee:fire_axex1" "two long guns, a sidearm and an axe are outside the grids"
last armed "bag .*(hands:revolverx1.*sidearm:pistolx1|sidearm:pistolx1.*hands:revolverx1)" "a double click changes the two sidearms"

# R turns what is dragged; Ctrl takes half a stack; a drag onto a key of the hotbar binds it
begin
go 745 210; S+=",[2,0,0,0,1],[1,$R,0,0,1],[2,0,0,0,1],[1,0,38,114,1],[2,0,0,0,1],[3,0]"; CX=783; CY=324
go 897 138; drag 745 362 $CTRL
go 783 248; drag 640 677
shut
run turn carry "$S"
expect turn "bag .*in-back@1,3:waterx1 turned" "R turns what is dragged"
expect turn "bag .*in-legs@4,1:ammo9x22 .*in-back@0,4:ammo9x23" "Ctrl takes half a stack"
expect turn "keys 1:pistol 2:beans 4:bandage 5:water" "a drag onto a key of the hotbar binds it"

# a drop that cannot be, then from the ground into a cell, onto a key, and from one's own to the ground and out of the window (demo
# "litter": a jacket and a full hiking pack, each a section with its grid, and under them "within reach" with loose things: two cans of
# beans, six bandages)
begin; go 81 624; drag 745 100; shut     # the beans onto beans in the jeans: there is no room
run refused carry,litter "$S"
expect refused "event no room" "a drop that cannot be says so"
refuse refused "event picked up" "... and takes nothing"
last refused "bag .*in-legs@0,0:beansx1 in-legs@2,0:beansx1 in-back@0,0:waterx1 .*\| ground .* [0-9]+:beansx2 " "... and everything is where it was, on the body and on the ground"

begin
go 81 624; drag 859 210
go 271 624; drag 640 677
go 745 210; drag 330 640
go 859 100; drag 1200 300
shut
run ground carry,litter "$S"
expect ground "bag .*in-back@3,0:beansx1 .*\| ground .* [0-9]+:beansx1 " "one can is dragged from the ground into the cell, the other stays lying"
expect ground "keys .*5:bandage" "what is dragged from the ground onto a key is taken and bound"
expect ground "event dropped: Water bottle" "a thing dragged onto the vicinity falls"
expect ground "event dropped: Bandage" "and one dragged out of the window"

# a jacket with beans and two bandages lies at one's feet: with the window open it is a section beside the bag; its things are dragged and
# taken out; the empty
# jacket is picked up, which puts it on, and the empty T-shirt lies there in its place. The T-shirt is then dragged into the hands, and a
# double click changes the two
begin; go 43 100; drag 745 100; go 270 63; click; go 505 444; press $I; press $E; press $I; go 43 100; drag 505 444; twice; shut
run jacket jacket "$S"
expect jacket "open 1 \| lying jacket 0,0:beansx1 2,0:bandagex2" "what is in the jacket is shown beside the bag"
expect jacket "bag .*in-legs@0,0:beansx1.*lying jacket 2,0:bandagex2" "a drag takes the beans out of it"
expect jacket "event picked up: Bandage" "a click on take all takes the rest"
expect jacket "event picked up: Jacket" "E picks the empty jacket up"
expect jacket "bag .*top:jacketx1.*\| ground .*[0-9]+:teex1" "... and puts it on, and the T-shirt lies on the ground"
expect jacket "bag .*top:jacketx1.*hands:teex1|bag .*hands:teex1.*top:jacketx1" "the T-shirt is dragged into the hands"
expect jacket "bag .*top:teex1.*hands:jacketx1|bag .*hands:jacketx1.*top:teex1" "a double click puts it on, and the jacket is in the hands"

# changing a garment that is worn (demo "dressed": the largest clothes, all full): the jacket that lies there, dragged onto the top,
# takes (by the head of its section) the place of the worn one, which falls with its things, for the hands are full
begin; go 90 63; drag 432 176; shut
run wear dressed,litter "$S"
expect wear "bag .*top:jacketx1.*in-top@0,0:beansx1" "the new jacket is on, with what was in it"
expect wear "\| ground .* [0-9]+:jacketx1\+([3-9]|1[0-9])" "the old one lies there with all it held"

# the columns that are too long scroll, by the wheel and as the mark moves
begin; go 859 500; wheel -20; go 130 500; wheel -20; wheel 40; S+="]"
run scroll dressed,litter "$S"
expect scroll "scroll 0,[1-9]" "the wheel scrolls what is worn"
expect scroll "scroll [1-9][0-9]*,[1-9]" "and the vicinity, by itself"
refuse scroll "event (picked up|used)" "and takes nothing"
last scroll "\| ground 12 " "nor lets anything fall"
begin; for k in 1 2 3 4 5; do press $RIGHT; done; for k in 1 2 3 4 5 6 7 8 9 10 11 12 13 14; do press $DOWN; done; S+="]"
run scrollkeys dressed,litter "$S"
expect scrollkeys "at in-back@[0-9],[5-8] scroll 0,[1-9]" "the arrows bring the pack's lower rows into view"

# a searched container: click the first thing, then what moved into its place; a click on "take all" takes the rest
found; click; go 43 100; click; go 60 169; click; shut   # ("take all" stands under what is left)
run found found "$S"
expect found "event picked up: Canned beans" "a click takes a found thing"
expect found "found waterx1 ammo9x15 bandagex3" "... and it leaves the container"
expect found "found ammo9x15 bandagex3 " "the next click takes what moved into that place"
expect found "event picked up: Bandage" "a click on take all takes the rest"
last found "open 0 \| ground" "I closes"

# keys: Enter takes the marked thing, right and Enter another; E takes all that is left, E again closes the empty container
found; press $ENTER; press $RIGHT; press $ENTER; press $E; press $E; S+="]"
run foundkeys found "$S"
expect foundkeys "event picked up: Canned beans" "Enter takes the marked thing"
expect foundkeys "event picked up: 9mm rounds" "right, Enter takes the second of the rest"
expect foundkeys "\| found \| ground" "E takes all"
last foundkeys "open 0 \| ground" "E closes the empty container, and the bag with it"

# from the container an arrow goes over into the bag, X drops what is marked there; left again and Enter takes
S="[[10,0],[3,0]"
for k in 1 2 3 4 5 6; do press $RIGHT; done; press $X
for k in 1 2 3 4 5; do press $LEFT; done; press $ENTER; S+="]"
run across carry,found "$S"
expect across "mark in-legs@" "right, over the things found, goes into the bag"
expect across "event dropped" "X drops what is marked beside a container"
expect across "event picked up" "left goes back into the container, Enter takes"

# a narrow, high frame: the same window, the places above the columns
S="[[10,0],[3,0]"; press $ENTER; S+="]"
run narrow carry,found "$S" 500x900
expect narrow "event picked up: Canned beans" "Enter takes in a narrow frame"

# with only the bag open E is the bag's and leaves the floor alone: drop the beans, go to the water, E drinks, the beans stay
begin; go 745 100; press $X; go 745 210; press $E; S+=",[5,0]]"
run floor low,carry "$S"
expect floor "event used: Water bottle" "E drinks"
expect floor "event dropped: Canned beans" "... with the dropped beans on the floor"
refuse floor "event picked up" "E leaves the floor alone"

# pictures of the window, to look at, in three frames: the bag; a container; a full pack that lies there, the largest clothes worn; and a
# thing on its way over a cell that takes it (white) and one that does not (red)
for size in 1280x720 1920x1080 500x900; do
  begin; S+=",[5,0]]"
  run look-armed-$size armed "$S" $size
  run look-bag-$size low,carry "$S" $size
  S="[[10,0],[8,0]]"
  run look-found-$size found,dressed "$S" $size
  S="[[10,0],[1,$I],[8,0]]"
  run look-pack-$size dressed,litter "$S" $size
done
# (a filled hiking pack, a filled jacket, an empty daypack and loose things at one's feet)
for size in 1280 1920; do
  S="[[10,0],[1,$I],[8,0]]"
  run packs-$size carry,packs "$S" ${size}x$((size * 9 / 16))
done
# (the pointer's way in each frame, from the hands to the daypack's bottle, and on to a free cell of the pack or onto the jeans)
drags() { # SIZE HX HY BX BY FX FY RX RY
  begin; CX=$2; CY=$3; go $4 $5; hold $6 $7; S+="]"; run white-$1 low,carry "$S" $1
  begin; CX=$2; CY=$3; go $4 $5; hold $8 $9; S+="]"; run red-$1 low,carry "$S" $1
}
drags 1280x720 505 444 745 210 859 210 745 100
drags 1920x1080 770 677 1137 320 1311 320 1137 152
drags 500x900 356 72 300 419 387 419 300 334
for size in 1280x720 1920x1080 500x900; do
  last white-$size "bag .*in-back@0,0:waterx1.*at in-back@0,0" "a bottle is on its way and not yet put down ($size)"
done
wait
for a in "${ASKED[@]}"; do eval "$a"; done
echo "pictures: build/survhud/{look-armed,look-bag,look-found,look-pack,white,red}-{1280x720,1920x1080,500x900}.png, packs-{1280,1920}.png"
exit $failed
