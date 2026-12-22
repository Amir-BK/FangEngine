#!/bin/bash
# Checks editing while playing in the renderer: typed commands must end in the same picture as the saved file loaded at the start.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-edit-play.sh     about half a minute, needs the GPU, no window
#   A run fills the view, types commands and saves (FANG_CMD at frame FANG_CMD_AT) and goes on; a second one starts with that file
#   (FANG_EDITS); the last pictures are compared byte for byte. With the richer look, cars, walk-in houses and the far pass with its
#   stand-ins (out to 6 km, so that they are all built before the commands). Pictures, logs and the saved file in build/editplay/.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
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
CMD="remove lamp 1475 -163; remove bin 717 -284; remove shed 1496 -2322; place car sedan 420 -420 turn 90 paint 2; place shed 980 -860 turn 270"
CMD="$CMD; place bench 340 -360; place tree pine 600 -600 size 1.5; place rock 500 -500 size 2; undo; place table; remove tree within 900"
CMD="$CMD; remove all 8000 -8000 within 2000; place tree leafy 6000 -6000 size 2; remove all 30000 -30000 within 2000; save $W/$D/saved.txt"

# run NAME [NAME=value ...]     -e: no shell between, so that the commands arrive as they are
run() {
  local n=$1; shift
  node bridge/snapshot.mjs --script $D/script.json --every $AT --out $D/$n.png -- wsl -d rattle -u root -e env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
    FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_TREES_KM=6 FANG_VK_PREFILL=$FILL FANG_VK_LOOK=1 FANG_CARS=1 FANG_HOUSES=1 FANG_VK_SIZE=1280x720 FANG_VK_START=0,0,1500,45,-15 \
    "$@" "$W/build/worldvk-rustc" > $D/$n.log 2>&1
}
echo "[[$FRAMES,0]]" > $D/script.json
run typed "FANG_CMD=$CMD" FANG_CMD_AT=$AT &
typed=$!
# the second run starts when the first has written the file
while [ ! -f $D/saved.txt ] && kill -0 $typed 2>/dev/null; do sleep 1; done
rc=0
if [ -f $D/saved.txt ]; then
  run loaded FANG_EDITS=$W/$D/saved.txt || rc=1
fi
wait $typed || rc=1

fail() { echo "FAIL  $1"; rc=1; }
pass() { echo "PASS  $1"; }
# the snapshot tool puts "[game] " before every chunk of the program's stderr, also inside a line: taken out before looking
sed 's/\[game\] //g' $D/typed.log 2>/dev/null | grep "worldvk: console:" > $D/console.txt
said=$(grep -cE "adds 1|takes [0-9]|undone:|saved [0-9]+ edits" $D/console.txt)
if [ "$said" = 15 ] && [ "$(wc -l < $D/console.txt)" = 15 ]; then pass "every command did what it says"; else fail "the console's answers (15 expected, see $D/console.txt):"; cat $D/console.txt; fi
if [ -f $D/saved.txt ] && [ -f $D/typed.png ] && [ -f $D/loaded.png ]; then
  edits=$(grep -cE "^(place|remove) " $D/saved.txt)
  if [ "$edits" = 12 ]; then pass "the saved file has the 12 edits"; else fail "the saved file has $edits edits, not 12"; fi
  a=$(sha1sum < $D/typed.png); b=$(sha1sum < $D/loaded.png); before=$(sha1sum < $D/typed-$(printf %04d $AT).png)
  if [ "$a" != "$before" ]; then pass "the commands changed the picture"; else fail "the picture is the one from before the commands"; fi
  if [ "$a" = "$b" ]; then pass "typed while playing and loaded at the start: the same picture ${a%% *}"; else fail "the pictures differ: typed ${a%% *}, loaded ${b%% *}"; fi
else
  fail "a run did not finish (see $D/*.log)"
  tail -5 $D/typed.log
fi
exit $rc
