#!/bin/bash
# Checks editing while playing in the renderer: typed commands, and clicks in edit mode, must end in the same picture as the saved file loaded.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-edit-play.sh     about 2 minutes, needs the GPU, no window
#   A run fills the view, types commands and saves (FANG_CMD at frame FANG_CMD_AT) and goes on; a second one starts with that file
#   (FANG_EDITS); the last pictures are compared byte for byte. Beside them another pair: in edit mode (FANG_CMD=edit) a script of mouse
#   and keys places, turns, moves and removes things and takes one back, leaves the mode and saves; its second run has the same mouse
#   motion and no click or key. With the richer look, cars, walk-in houses and the far pass with its stand-ins (out to 6 km, so that
#   they are all built before the commands). Then the same for houses: placed, moved and one of the seed's removed, typed (near and
#   2 km off, where the stand-ins show it) and by clicks; and undone, the far view is the first one again. And furniture, typed in a
#   room of a house with the eye in it (placed, by its place and by the look, removed, a floor emptied) and undone, and by clicks
#   there (a plant put down turned, in another size and look, the dining table moved, a chair removed and brought back). All in the
#   original's grid towns (FANG_ORGANIC=0), whose places the commands and clicks are; editcheck has the organic ones. Pictures,
#   logs and the saved files in build/editplay/.
[ "$1" = "--help" ] && { sed -n '2,12p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
D=build/editplay
rm -rf $D
mkdir -p $D
export MSYS_NO_PATHCONV=1
FILL=60    # frames that build what is in view and every stand-in (a picture must not depend on how far the streaming has got)
AT=200     # the cars and plants round the camera are there by then
FRAMES=450 # and what was touched is made again well before this

# Near (removals and placings in the start town, sheds and a bench beside its houses), where the eye looks, and far off (chunks of the far
# variant, and stand-ins kilometres away); one undo, one save.
CMD="remove lamp 1475 -198; remove bin 717 -319; remove shed 1496 -2322; place car sedan 420 -420 turn 90 paint 2; place shed 980 -860 turn 270"
CMD="$CMD; place bench 340 -360; place tree pine 600 -600 size 1.5; place rock 500 -500 size 2; undo; place table; remove tree within 900"
CMD="$CMD; remove all 8000 -8000 within 2000; place tree leafy 6000 -6000 size 2; remove all 30000 -30000 within 2000; save $W/$D/saved.txt"

# The clicks: [frames, keys, dx, dy, buttons, wheel]. From 200 on: a pine; a car, turned and in the next colour; the right button empties
# the hand and then removes the seed's lamp; a lamp, picked up and moved; a pine taken back with Z; F2 leaves; the view goes back.
CLICKS="[[200,0],[1,0,273,145],[8,0],[1,1024],[2,0],[1,0,0,0,1],[4,0],[1,0,97,-84],[8,0],[1,1024],[2,0],[1,1024],[2,0],[1,1024],[2,0],[1,1024],[2,0],[1,1024],[2,0],[1,1024],[2,0],[1,0,0,0,0,1],[2,0],[1,262144],[2,0],[1,0,0,0,1],[4,0],[1,0,0,0,2],[4,0],[1,0,-365,42],[8,0],[1,0,0,0,2],[4,0],[1,0,137,129],[8,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,0,0,0,1],[4,0],[1,0,0,0,2],[4,0],[1,0,0,0,1],[4,0],[1,0,172,-36],[8,0],[1,0,0,0,1],[4,0],[1,0,-123,-68],[8,0],[1,1024],[2,0],[1,0,0,0,1],[4,0],[1,2199023255552],[2,0],[1,0,0,0,2],[4,0],[1,1099511627776],[2,0],[1,0,-191,-128],[8,0],[74,0]]"
SAVED=380  # the frame after which the clicked edits are saved

# Houses: a large one in the hand (the last of the list), its walls, roof, storeys and turn changed, put down, picked up and put
# further right; a house of the seed's removed by the right button; F2 leaves and the view goes back.
HOUSES="[[200,0],[1,512],[2,0],[1,262144],[2,0],[1,131072],[2,0],[1,268435456],[2,0],[1,0,0,0,0,1],[2,0],[1,0,0,0,1],[4,0],[1,0,0,0,2],[4,0],[1,0,0,0,1],[4,0],[1,0,220,0],[8,0],[1,0,0,0,1],[4,0],[1,0,248,-160],[8,0],[1,0,0,0,2],[4,0],[1,1099511627776],[2,0],[1,0,-468,160],[8,0],[162,0]]"
# typed: placed, moved (taken out and placed elsewhere) and a house of the seed's removed
HCMD="place house large 750 -1800 storeys 3 walls 2; remove house 750 -1800; place house large 1300 -1700 storeys 3 roof 2; remove house 2340 -1894"
FAR=900,64000,12000,0,-10
# furniture, seen from inside the house it stands in: the dining table, a chair and its rug taken, an armchair placed and a plant put
# where one looks, a sofa placed and taken back, the upper floor emptied
ROOM=1110,-748,62,180,-22
RCMD="remove dining-table 1139.3 -561.4 floor 1; remove chair 1139.3 -521.9 floor 1 within 1; remove rug 1139.3 -561.4 floor 1 within 1"
RCMD="$RCMD; place armchair 1150 -520; place plant; place sofa 1110 -620; undo; remove furniture 955 -552.3 floor 2"

# Furniture by clicks, in that room: Q to a plant, a notch of the wheel, its next size and look, put down; the hand emptied; the
# dining table picked up and put down further right, turned; a chair removed by the right button and brought back with Z; F2 leaves.
RCLICKS='[[200,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,512],[2,0],[1,0,0,0,0,1],[2,0],[1,268435456],[2,0],[1,262144],[2,0],[1,0,0,0,1],[6,0],[1,0,0,0,2],[4,0],[1,0,-54,-76],[8,0],[1,0,0,0,1],[6,0],[1,0,150,70],[8,0],[1,0,0,0,0,1],[2,0],[1,0,0,0,1],[6,0],[1,0,-190,-60],[8,0],[1,0,0,0,2],[6,0],[1,2199023255552],[6,0],[1,1099511627776],[2,0],[1,0,94,66],[8,0],[144,0]]'

# run NAME SCRIPT CAMERA [NAME=value ...]     -e: no shell between, so that the commands arrive as they are
run() {
  local n=$1 script=$2 camera=$3; shift 3
  node bridge/snapshot.mjs --script $D/$script.json --every $AT --out $D/$n.png -- wsl -d rattle -u root -e env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
    FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_TREES_KM=6 FANG_VK_PREFILL=$FILL FANG_VK_LOOK=1 FANG_CARS=1 FANG_HOUSES=1 FANG_ORGANIC=0 FANG_VK_SIZE=1280x720 FANG_VK_START=$camera \
    "$@" "$W/build/worldvk-rustc" > $D/$n.log 2>&1
}
echo "[[$FRAMES,0]]" > $D/script.json
echo "$CLICKS" > $D/clicks.json
echo "$HOUSES" > $D/houses.json
# the same motion, no click or key
looks() { node -e 'const fs = require("fs"); const s = JSON.parse(fs.readFileSync(process.argv[1])); console.log(JSON.stringify(s.map(g => [g[0], 0, g[2] || 0, g[3] || 0])))' $1; }
looks $D/clicks.json > $D/looks.json
looks $D/houses.json > $D/hlooks.json
echo "$RCLICKS" > $D/rclicks.json
looks $D/rclicks.json > $D/rlooks.json

# pair FIRST SCRIPT SECOND SCRIPT CAMERA FILE [NAME=value ...]     the second run starts when the first has written FILE
pair() {
  local a=$1 as=$2 b=$3 bs=$4 camera=$5 file=$6; shift 6
  run $a $as $camera "$@" &
  local first=$!
  while [ ! -f $file ] && kill -0 $first 2>/dev/null; do sleep 1; done
  local bad=0
  if [ -f $file ]; then run $b $bs $camera FANG_EDITS=$W/$file || bad=1; fi
  wait $first || bad=1
  return $bad
}
rc=0
pair typed script loaded script 0,0,1500,45,-15 $D/saved.txt "FANG_CMD=$CMD" FANG_CMD_AT=$AT &
typing=$!
pair clicked clicks reloaded looks 700,600,700,45,-22 $D/clicked.txt "FANG_CMD=edit; at $SAVED; save $W/$D/clicked.txt" || rc=1
wait $typing || rc=1
pair hnear script hnearload script 0,0,1500,45,-15 $D/hnear.txt "FANG_CMD=$HCMD; save $W/$D/hnear.txt" FANG_CMD_AT=$AT &
a=$!
pair hfar script hfarload script $FAR $D/hfar.txt "FANG_CMD=$HCMD; save $W/$D/hfar.txt" FANG_CMD_AT=$AT &
b=$!
wait $a || rc=1
wait $b || rc=1
pair hclicked houses hreloaded hlooks 750,-300,1500,0,-45 $D/hclicked.txt "FANG_CMD=edit; at $SAVED; save $W/$D/hclicked.txt" &
a=$!
run hundone script $FAR "FANG_CMD=$HCMD; undo; undo; undo; undo" FANG_CMD_AT=$AT &
b=$!
# (far off the chunks below the eye are still coming at frame 200, so the last pictures are compared with those of a run without edits)
run hplain script $FAR &
c=$!
pair room script roomload script $ROOM $D/room.txt "FANG_CMD=$RCMD; save $W/$D/room.txt" FANG_CMD_AT=$AT &
e=$!
run rundone script $ROOM "FANG_CMD=$RCMD; undo; undo; undo; undo; undo; undo" FANG_CMD_AT=$AT &
f=$!
run rplain script $ROOM &
g=$!
pair rclicked rclicks rreloaded rlooks $ROOM $D/rclicked.txt "FANG_CMD=edit; at $SAVED; save $W/$D/rclicked.txt" &
h=$!
wait $a || rc=1
wait $b || rc=1
wait $c || rc=1
wait $e || rc=1
wait $f || rc=1
wait $g || rc=1
wait $h || rc=1

fail() { echo "FAIL  $1"; rc=1; }
pass() { echo "PASS  $1"; }
# the snapshot tool puts "[game] " before every chunk of the program's stderr, also inside a line: taken out before looking
said() { sed 's/\[game\] //g' $D/$1.log 2>/dev/null | grep -E "worldvk: $2:"; }
# same FIRST SECOND FILE COUNT WHAT: the file has COUNT edits, the edits changed the picture, and both runs end in the same one
same() {
  if [ -f $3 ] && [ -f $D/$1.png ] && [ -f $D/$2.png ]; then
    local edits=$(grep -cE "^(place|remove) " $3)
    if [ "$edits" = $4 ]; then pass "$5: the saved file has the $4 edits"; else fail "$5: the saved file has $edits edits, not $4"; fi
    local a=$(sha1sum < $D/$1.png) b=$(sha1sum < $D/$2.png) before=$(sha1sum < $D/$1-$(printf %04d $AT).png)
    if [ "$a" != "$before" ]; then pass "$5: the picture changed"; else fail "$5: the picture is the one from before"; fi
    if [ "$a" = "$b" ]; then pass "$5 while playing and loaded at the start: the same picture ${a%% *}"; else fail "$5: the pictures differ: ${a%% *} and loaded ${b%% *}"; fi
  else
    fail "$5: a run did not finish (see $D/*.log)"
    tail -5 $D/$1.log
  fi
}
said typed console > $D/console.txt
n=$(grep -cE "adds 1|takes [0-9]|undone:|saved [0-9]+ edits" $D/console.txt)
if [ "$n" = 15 ] && [ "$(wc -l < $D/console.txt)" = 15 ]; then pass "every command did what it says"; else fail "the console's answers (15 expected, see $D/console.txt):"; cat $D/console.txt; fi
said clicked edit > $D/edit.txt
n=$(grep -cE "adds 1|takes [0-9]|line taken out|moved from|undone:" $D/edit.txt)
if [ "$n" = 7 ] && [ "$(wc -l < $D/edit.txt)" = 7 ]; then pass "every click did what it says"; else fail "the answers to the clicks (7 expected, see $D/edit.txt):"; cat $D/edit.txt; fi
same typed loaded $D/saved.txt 12 "typed"
same clicked reloaded $D/clicked.txt 4 "clicked"
# answers NAME WHAT COUNT: as many changes and savings were answered as that (a long answer takes two lines), and none was refused
answers() {
  said $1 $2 > $D/$1.said
  local n=$(grep -cE "worldvk: $2: (place house|remove house|undone:|saved [0-9]+ edits)" $D/$1.said)
  if [ "$n" = $3 ] && ! grep -qE "takes nothing|no room|step back|nothing to undo|cannot" $D/$1.said; then pass "$1: every change did what it says"; else fail "$1: the answers ($3 expected, see $D/$1.said):"; cat $D/$1.said; fi
}
answers hnear console 5
answers hfar console 5
answers hclicked edit 3
answers hundone console 8
# furn NAME WHAT COUNT: as many furniture commands were answered, and none was refused
furn() {
  said $1 console > $D/$1.said
  local n=$(grep -cE "worldvk: console: (place |remove |undone:|saved [0-9]+ edits)" $D/$1.said)
  if [ "$n" = $2 ] && ! grep -qE "takes nothing|adds nothing|no rooms|no house|step back|nothing to undo|cannot|you are|look at a floor" $D/$1.said; then pass "$1: every change did what it says"; else fail "$1: the answers ($2 expected, see $D/$1.said):"; cat $D/$1.said; fi
}
furn room 9
furn rundone 14
same room roomload $D/room.txt 6 "furniture typed in a room"
if [ "$(sha1sum < $D/rundone.png)" = "$(sha1sum < $D/rplain.png)" ]; then pass "furniture undone: the picture of the world without edits"; else fail "furniture undone: the picture differs from that of the world without edits"; fi
said rclicked edit > $D/redit.txt
n=$(grep -cE "adds 1|takes [0-9]|moved from|undone:" $D/redit.txt)
if [ "$n" = 4 ] && [ "$(wc -l < $D/redit.txt)" = 4 ] && grep -q "wide 15 deep 15 high 34 look 0" $D/redit.txt; then pass "furniture: every click did what it says"; else fail "the answers to the clicks in the room (4 expected, see $D/redit.txt):"; cat $D/redit.txt; fi
same rclicked rreloaded $D/rclicked.txt 3 "furniture clicked in a room"
same hnear hnearload $D/hnear.txt 2 "houses typed, near"
same hfar hfarload $D/hfar.txt 2 "houses typed, 2 km off"
same hclicked hreloaded $D/hclicked.txt 2 "houses clicked"
plain=$(sha1sum < $D/hplain.png) far=$(sha1sum < $D/hfar.png) undone=$(sha1sum < $D/hundone.png)
if [ "$far" != "$plain" ]; then pass "houses 2 km off: the stand-ins show them"; else fail "houses 2 km off: the picture is that of the world without edits"; fi
if [ "$undone" = "$plain" ]; then pass "houses undone, 2 km off: the picture of the world without edits"; else fail "houses undone, 2 km off: the picture differs from that of the world without edits"; fi
exit $rc
