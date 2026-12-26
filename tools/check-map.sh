#!/bin/bash
# Checks the map on M: scripted keys and mouse through build/worldvk-rustc (offscreen, no window), and the program's own log (FANG_SURVHUD_LOG)
# must say that it opened, zoomed, moved and closed, and that nothing meant for it reached the weapon or the bag.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-map.sh     logs and last frames in build/map/, about 1 min
#   JOBS=n (environment): runs at a time, default 5.   DRAW=wsl|exe: who draws, see tools/drawn.sh
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
. tools/drawn.sh
rm -rf build/map
mkdir -p build/map/named
export MSYS_NO_PATHCONV=1
failed=0

# run NAME DEMO SCRIPT [NAME=value ...]: in the background, JOBS at a time
run() {
  local name=$1 demo=$2
  echo "$3" > build/map/$name.json
  shift 3
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-5}" ]; do wait -n; done
  { node bridge/snapshot.mjs --script build/map/$name.json --out build/map/$name.png -- "${DRAWN[@]}" \
      FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_SIZE=1280x720 FANG_SURVHUD_LOG=1 FANG_SURVHUD_DEMO=$demo "$@" "$DRAWN_GAME" > build/map/$name.log 2>&1
    # the snapshot tool puts "[game] " before every chunk of the program's stderr, also inside a line: taken out before looking
    sed 's/\[game\] //g' build/map/$name.log | grep -E "survhud:|worldvk: edit:|worldvk: console:" > build/map/$name.txt; } &
}
# expect NAME PATTERN WHAT: some line of the log matches; never: none does; last: the last line about the map does
expect() { if grep -qE -- "$2" build/map/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (no line matches: $2)"; failed=1; fi; }
never() { if [ -s build/map/$1.txt ] && ! grep -qE -- "$2" build/map/$1.txt; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (a line matches, or no log: $2)"; failed=1; fi; }
last() { if grep "survhud: map" build/map/$1.txt | tail -1 | grep -qE -- "$2"; then echo "PASS  $1: $3"; else echo "FAIL  $1: $3 (the last is: $(grep 'survhud: map' build/map/$1.txt | tail -1))"; failed=1; fi; }

M=549755813888; I=8589934592; R=128; LESS=2048; MORE=4096; UP=4; DOWN=8
m="[1,$M],[2,0]"; i="[1,$I],[2,0]"; less="[1,$LESS],[2,0]"; more="[1,$MORE],[2,0]"
NEAR="FANG_VK_VIEW=3" # what lies round it is not looked at: a run is up in half the time
# one life with the map: M opens it; the wheel zooms it out, a click does not fire; the left button drags it; M closes it and a click
# fires; opened anew it is back on the player; I puts the bag in its place, where M moves a water bottle two cells on in the daypack; I closes that
run keys carry "[[5,0],$m,[1,0,0,0,0,-1],[2,0],[5,0,0,0,1],[5,0],[1,0,100,40,1],[5,0],$m,[2,0],[2,0,0,0,1],[5,0],$m,[2,0],$i,[2,0],[1,$UP],[2,0],[1,2],[2,0],[1,2],[2,0],[1,$UP],[2,0],[1,$UP],[2,0],$m,[1,2],[2,0],[1,2],[2,0],$m,$i,[5,0]]" $NEAR
# what `keys` says of the wheel can fail: with the map closed the wheel does change the weapon
run wheel carry "[[5,0],[1,0,0,0,0,-1],[5,0]]" $NEAR
# without the richer look there is no map to draw: M must not take the mouse away
run plain carry "[[5,0],$m,[2,0,0,0,1],[5,0],[1,0,0,0,0,-1],[5,0],[1,0,0,0,0,1],[5,0]]" $NEAR FANG_VK_LOOK=0
# far from where the map was open last, it is there again a few frames after M
run far carry "[[5,0],$m,[60,0],$m,[12,0],$m,[4,0]]" $NEAR FANG_CMD="tp town 3" FANG_CMD_AT=75
# the dead have no map, nor has one without a map; without a GPS it stays round the start, with one it follows
run dead die "[[5,0],$m,[10,0]]" $NEAR
run nomap nomap "[[5,0],$m,[10,0]]" $NEAR
run nogps nogps "[[5,0],$m,[90,4],[5,0]]" $NEAR
# edit mode takes no clicks while the map is open: of two trees put down, one with the map open, only the other is there
run edit carry "[[5,0],[1,0,0,250],[2,0],$m,[1,1024],[2,0],[1,0,0,0,1],[5,0],$m,[2,0],[1,1024],[4,0],[1,0,0,0,1],[5,0]]" $NEAR FANG_CMD=edit
run walk carry "[[5,0],$m,[90,4],[5,0]]" $NEAR
# the pointer: the mouse moves it and not the view (a walk after it still goes north), the right button sets a marker there; with the button on
# the marker again it is gone; two are set, and the console goes to the second and says where that is
run marker carry "[[5,0],$m,[1,0,120,60],[2,0],[1,0,0,0,2],[3,0],[1,0,0,0,2],[3,0],[1,0,0,0,2],[2,0],[1,0,-60,-200],[1,0,0,0,2],[60,4],[60,0]]" $NEAR "FANG_CMD=markers; tp marker; tp marker nowhere; tp marker -2-; where" FANG_CMD_AT=110
# a marker to the north stands in the world, ahead, once the map is closed, and not while it is open
run ahead carry "[[5,0],$m,[1,0,0,-120],[2,0],[1,0,0,0,2],[5,0],$m,[10,0],$i,[5,0],$i,[5,0],$m,[5,0]]" $NEAR
# the same keys through the Windows window's own loop (never shown), if there is a build of it: M, Escape closes the map and opens no menu,
# M again, and two M with a click between them, which does not fire
WIN=build/worldvk.exe
if [ -f $WIN ]; then
  { FANG_VK_HEADLESS=1 FANG_VK_SECONDS=20 FANG_VK_FRAMES=300 FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_VIEW=3 FANG_VK_SIZE=1280x720 FANG_SURVHUD_LOG=1 FANG_SURVHUD_DEMO=carry FANG_VK_MENU=1 FANG_SETTINGS=build/map/settings.txt \
      FANG_VK_SCRIPT="[[5,0],$m,[20,0],[2,32768],[20,0],$m,[2,0,0,0,1],[5,0],[1,0,30,0,1],[5,0],$m,[2,0,0,0,1],[5,0],[1,0,0,0,0,-1],[5,0],[1,0,0,0,0,1],[5,0],$m,[20,0]]" \
      timeout 60 ./$WIN --window > build/map/window.log 2>&1; echo "survhud: exit $?" >> build/map/window.log
    tr -d '\r' < build/map/window.log | grep "survhud:" > build/map/window.txt; } &
fi
# in the window: a marker is set, a click on it and what is typed name it (the letters before are typed at nothing), M among them does not close the map,
# and the console goes there. The session is taped (at the usual view: with FANG_VK_VIEW a tape has other chunks), and plays the same without the file the marker is kept in
if [ -f $WIN ]; then
  { FANG_VK_HEADLESS=1 FANG_VK_SECONDS=40 FANG_VK_FRAMES=200 FANG_PLAIN=1 FANG_VK_LOOK=1 FANG_VK_SIZE=1280x720 FANG_SURVHUD_LOG=1 FANG_VK_MENU=1 FANG_SETTINGS=build/map/named/settings.txt \
      FANG_TAPE=build/map/named/tape FANG_VK_SCRIPT="[[5,0],$m,[1,0,120,60],[1,0,0,0,2],[2,0],[1,0,0,0,1],[187,0]]" FANG_VK_TYPE='                    home farm|`markers|tp marker home|' \
      timeout 60 ./$WIN --window > build/map/named.log 2>&1
    grep -v "^#" build/map/named/fang-markers.txt > build/map/named.kept
    mv build/map/named/fang-markers.txt build/map/named/was.txt
    bash tools/tape.sh play build/map/named/tape > build/map/named.play 2>&1
    { tr -d '\r' < build/map/named.log; sed 's/^/kept: /' build/map/named.kept; sed 's/^/play: /' build/map/named.play; tail -1 build/map/named/tape | sed 's/^/tape: /'; } > build/map/named.txt; } &
fi
# with the setting off it does not
if [ -f $WIN ]; then
  mkdir -p build/map/off; echo markers=off > build/map/off/settings.txt
  { FANG_VK_HEADLESS=1 FANG_VK_SECONDS=20 FANG_VK_FRAMES=60 FANG_PLAIN=1 FANG_VK_LOOK=1 FANG_VK_VIEW=3 FANG_VK_SIZE=1280x720 FANG_SURVHUD_LOG=1 FANG_VK_MENU=1 FANG_SETTINGS=build/map/off/settings.txt \
      FANG_VK_SCRIPT="[[5,0],$m,[1,0,0,-120],[2,0],[1,0,0,0,2],[5,0],$m,[40,0]]" timeout 60 ./$WIN --window 2>&1 | tr -d '\r' | grep "survhud:" > build/map/off.txt; } &
fi
# the five zooms, each with everything on it but the runways (the nearest: those too); the three widest on the
# endless continent, where there is most to draw; the island whole, and its shore from near
S="FANG_RELIEF=1 $NEAR"
run zoom0 carry "[[5,0],$m,$more,[60,0]]" $S
# (the island: its lakes are shaped one a frame, and it has more of them since it has no desert; the continent: it has many towns, whose plans are made first)
run zoom1 carry "[[5,0],$m,[320,0]]" $S
run zoom2 carry "[[5,0],$m,$less,[320,0]]" $S FANG_ISLAND=0
run zoom3 low,carry "[[5,0],$m,$less,$less,[140,0]]" $S FANG_ISLAND=0
run zoom4 carry "[[5,0],$m,$less,$less,$less,[140,0]]" $S FANG_ISLAND=0
run island carry "[[5,0],$m,$less,$less,[140,0]]" $S
run coast carry "[[5,0],$m,$more,[60,0]]" $S "FANG_CMD=tp coast"
wait

expect keys "map open true zoom 1" "M opens it"
expect keys "map open true zoom 2" "the wheel zooms it out"
expect keys "map open true zoom 2 .* dragged true" "the left button drags it"
expect keys "map open false zoom 2 .* dragged false" "M closes it"
expect keys "map open true zoom 2 at 0 0 dragged false" "opened anew it is on the player"
never keys "weapon (bat|fists)" "the wheel changed no weapon"
expect wheel "weapon (bat|fists)" "with the map closed it does"
expect keys "rounds 11.45" "a click with the map closed fires"
never keys "rounds 10.45" "... and one with the map open did not"
expect keys "bag .*in-back@2,1:waterx1" "M in the bag moves a water bottle"
last keys "map open false" "... and does not open the map"
never plain "map open true" "no map without the richer look"
expect plain "rounds 11.45" "... and after M a click still fires"
expect plain "weapon (bat|fists)" "... and the wheel changes the weapon"
last far "map open true zoom 1 at (-?[1-9][0-9]+ -?[0-9]+|-?[0-9]+ -?[1-9][0-9]+) " "opened again elsewhere"
never dead "map open true" "none for the dead"
never nomap "map open true" "none without a map"
expect nogps "map open true" "without a GPS it opens"
never nogps "map open true .*at (-?[0-9]+ -?[1-9]|-?[1-9])" "... and does not follow"
expect walk "map open true zoom 1 at [0-9-]+ -[1-9]" "with one it follows a walk to the north"
expect marker "marker set 1 at" "the right button sets a marker"
expect marker "marker gone 1 at" "... and takes it away"
expect marker "marker set 2 at" "a second one is set"
expect marker "map open true zoom 1 at -?[0-9]{1,2} -[1-9]" "the mouse moves the pointer, not the view"
expect marker "console: which one" "tp marker asks which, if there are two"
expect marker "console: no marker nowhere" "... and says when there is none of that name"
set -- $(sed -n 's/.*marker set 2 at //p' build/map/marker.txt) $(sed -nE 's/.*console: (-?[0-9]+ -?[0-9]+)$/\1/p' build/map/marker.txt | tail -1)
if [ $# = 4 ] && [ $(($1 - $3)) -ge -400 ] && [ $(($1 - $3)) -le 400 ] && [ $(($2 - $4)) -ge -400 ] && [ $(($2 - $4)) -le 400 ]; then echo "PASS  marker: tp marker NAME goes there"; else echo "FAIL  marker: tp marker went elsewhere: $*"; failed=1; fi
expect ahead "in the world: 1 \([0-9]+ m\)" "a marker stands in the world"
if [ "$(grep -c "in the world: 1 " build/map/ahead.txt)" = 1 ] && [ "$(grep -n "map open false" build/map/ahead.txt | sed -n 2p | cut -d: -f1)" -lt "$(grep -n "in the world: 1 " build/map/ahead.txt | cut -d: -f1)" ]; then echo "PASS  ahead: ... from when the map is closed"; else echo "FAIL  ahead: $(grep -E "in the world|map open" build/map/ahead.txt | tr '\n' ';')"; failed=1; fi
for z in 0 1 2 3 4; do last zoom$z "map open true zoom $z .* on show true" "zoom $z is all there"; never zoom$z "full true" "... and leaves room for the rest of the screen"; done
for z in island coast; do last $z "on show true" "the $z is all there"; never $z "full true" "... and leaves room for the rest of the screen"; done
if [ "$(grep -c "edit: .*adds 1" build/map/edit.txt)" = 1 ]; then echo "PASS  edit: a click with the map open puts nothing down"; else echo "FAIL  edit: not one thing put down: $(grep "edit:" build/map/edit.txt | tr "\n" ";")"; failed=1; fi
last zoom0 "finished true" "... with its runways"
if [ -f $WIN ]; then
  # open, closed by Escape, open, closed by M, open: each a line of its own, once the numbers that change in between are left out
  seen=$(grep "survhud: map" build/map/window.txt | sed 's/.*map open \([a-z]*\) .*/\1/' | uniq | tr '\n' ' ')
  if [ "$seen" = "false true false true false true " ]; then echo "PASS  window: M opens, Escape closes the map and opens no menu, M opens and closes"; else echo "FAIL  window: open went $seen"; failed=1; fi
  expect window "rounds 11.45" "a click with the map closed fires"
  never window "rounds 10.45" "... and one with the map open did not"
  expect window "dragged true" "the left button drags the map"
  expect window "exit 0" "the program ends well"
  expect off "marker set 1 at" "a marker is set with the setting Markers in World off"
  never off "in the world: 1" "... and does not stand in the world"
  expect named "marker named home farm at" "a click on a marker and what is typed name it"
  last named "map open true" "... with an m in it, which closes nothing"
  expect named "kept: dead-signal .* home farm$" "the marker is kept in its file"
  expect named "play: same frames=200 " "a tape with it plays the same, without the file"
else
  echo "SKIP  window: no $WIN (bash tools/wsl.sh tools/build-vk-win.sh)"
fi
exit $failed
