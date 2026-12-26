#!/bin/bash
# Checks that a session in the window can be recorded and played again exactly (docs/design/feedback.md): records scripted survival sessions
# with build/worldvk.exe in hidden windows, plays them, and plays copies with one thing changed, which must be found out.
# Usage (Git Bash): bash tools/check-tape.sh     first: bash tools/wsl.sh tools/build-vk-win.sh; tapes and logs in build/tape-check/. About two minutes, three beside other work.
#   With build/worldvk-rustc there too, a tape recorded on Windows is also played on Linux.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
[ -f build/worldvk.exe ] || { echo "FAIL tape: build/worldvk.exe not found: bash tools/wsl.sh tools/build-vk-win.sh"; exit 1; }
D=build/tape-check; rm -rf $D; mkdir -p $D
for v in $(compgen -e FANG_); do unset "$v"; done
failed=0
verdict() { if [ "$1" = 0 ]; then echo "PASS tape: $2"; else echo "FAIL tape: $2"; failed=1; fi; }

# record NAME FRAMES SCRIPT [NAME=value ...]: the clock is the real one, so no two recordings are alike
record() {
  local n=$1 frames=$2 script=$3; shift 3
  env FANG_VK_HEADLESS=1 FANG_VK_VSYNC=0 FANG_VK_FPS=75 FANG_SURVIVAL=1 \
    FANG_VK_FRAMES=$frames FANG_VK_SCRIPT="$script" FANG_TAPE=$D/$n.tape "$@" ./build/worldvk.exe ${WAY:---window} > $D/$n.record.log 2>&1
}
I=8589934592; E=1024; F=65536; ESC=32768; R=262144
# on foot in a town at night: typed commands, the bag opened with I and closed with Escape (early: a machine under load gives the zombies time), shots, running, a door, a new window size
# (before the bag: the map with M, dragged, zoomed, closed with Escape, and opened and closed with M)
MAP=549755813888
FOOT="[[60,0],[2,$MAP],[6,0],[6,0,9,4,1],[4,0],[1,0,0,0,0,-1],[4,0],[2,$ESC],[8,0],[2,$MAP],[9,0],[2,$MAP],[4,0],[4,$I],[30,0,3,2],[4,0,0,0,1],[20,0],[4,$ESC],[30,0],[4,$R],[150,0],[20,0,0,0,2],[4,0,4,0,3],[30,0,4,0,2],[4,0,4,0,3],[30,0,4,0,2],[4,0,0,0,3],[100,36,3,0],[4,$E],[60,4],[6,0,0,0,1,0],[100,37,-2,0],[60,36]]"
# to a car, in, off with it, out again
CAR="[[30,0],[4,$F],[60,0],[150,4],[80,5],[100,4],[60,6],[60,128],[4,$F],[60,36,3,0]]"
# into a boat at the shore, astern, round, ahead, out of it into the water and some strokes
BOAT="[[40,0],[4,$F],[30,0],[330,8],[120,5],[90,4],[150,0],[4,$F],[40,0],[80,4,2,0],[30,36]]"
printf 'world dead-signal organic\nplace rock 60 60 size 1.5\n' > $D/edits.txt
record foot 820 "$FOOT" "FANG_CMD=tp town; time 22:30" FANG_VK_TYPE='`give pistol|give ammo9 30|`' FANG_VK_RESIZE=300:1000x700 &
record car 640 "$CAR" "FANG_CMD=tp car" FANG_VK_SIZE=1280x720 FANG_VK_CAPTURE=$D/car.ppm FANG_EDITS=$D/edits.txt FANG_VK_TYPE="\`save $D/saved.txt|\`" &
# in a storm that a typed command turns into snow
record storm 300 "[[120,4],[60,0,3,2],[60,4]]" "FANG_CMD=tp town; time 14:00" FANG_WEATHER=storm FANG_REDUCE_FLASHES=1 FANG_VK_SIZE=1280x720 FANG_VK_CAPTURE=$D/storm.ppm FANG_VK_TYPE='`weather snow|`' &
wait
# (after those, so that the three above are as loaded as they were; two at a time)
# houses while playing: typed, then by clicks in edit mode (a large one put down, picked up, moved; what is aimed at removed; both taken back);
# and typed before them, a room of a house near the player: its ground floor emptied and a sofa placed there
HOUSES="[[200,0],[1,0,0,20],[10,0],[1,512],[2,0],[1,0,0,0,1],[8,0],[1,0,0,0,2],[6,0],[1,0,0,0,1],[6,0],[1,0,240,0],[8,0],[1,0,0,0,1],[8,0],[1,0,240,0],[8,0],[1,0,0,0,2],[8,0],[1,2199023255552],[6,0],[1,2199023255552],[6,0],[1,1099511627776],[4,0],[100,4],[60,0]]"
record boat 920 "$BOAT" "FANG_CMD=tp boat; time 11:00" FANG_VK_SIZE=1280x720 &
# (both on the land without rivers and in the original's grid towns: the clicks and the typed places are houses of that world)
record houses 470 "$HOUSES" FANG_RIVERS=0 FANG_ORGANIC=0 "FANG_CMD=tp town; time 13:00; edit; at 440; save $D/houses.txt" FANG_VK_SIZE=1280x720 FANG_VK_TYPE='`place house small 700 -1200|remove house 2340 -1894|undo|remove furniture 955 -552.3 floor 1|place sofa 1139 -561 floor 1|`' &
# (beside it, without survival, the eye in a room: the dining table picked up by a click on its top, between the two near chairs, and put down nearer)
ROOM="[[200,0],[1,0,-92,-104],[8,0],[1,0,0,0,1],[6,0],[1,0,-40,75],[8,0],[1,0,0,0,1],[8,0],[75,0]]"
record room 310 "$ROOM" FANG_SURVIVAL=0 FANG_RIVERS=0 FANG_ORGANIC=0 FANG_VK_START=1110,-748,62,180,-22 "FANG_CMD=edit; at 280; save $D/room.txt" FANG_VK_SIZE=1280x720 &
wait
# down a scope with advanced ballistics: the tap, the next distance, the wheel, the breath held, a shot, a walk, another, lowered. Once because the mode is
# hardcore, once in arcade because the settings say so, begun in the launcher (whose keys, down to Launch, the session gets too)
PGUP=67108864
AIM="[4,$R],[200,0],[4,0,0,0,2],[40,0],[1,$PGUP],[20,0],[1,0,0,0,0,1],[20,0,1,0],[80,16],[2,16,0,0,1],[90,0],[60,4],[30,0],[2,0,0,0,1],[60,0],[4,0,0,0,2],[40,0]]"
LAUNCH="[1,8],[1,0],[1,8],[1,0],[1,8],[1,0],[1,8],[1,0],[1,8],[1,0],[1,64],[1,0]"
printf '%s\n' mode=survival ballistics=on resolution=1280x720 > $D/wish-settings.txt
record aim 720 "[[60,0],$AIM" FANG_HARDCORE=1 "FANG_CMD=give rifle; give ammo308 20; time 12:00" FANG_VK_SIZE=1280x720 &
record before 420 "[[60,0],[4,$R],[200,0],[30,0,0,0,2],[4,0,2,0,3],[60,0,0,0,2],[4,0,-3,1,3],[50,0]]" FANG_HARDCORE=1 FANG_SIGHTS=0 FANG_BALLISTICS=0 "FANG_CMD=give rifle; give ammo308 20; time 12:00" FANG_VK_SIZE=1280x720 &
WAY=--launcher record wish 720 "[[3,0],$LAUNCH,[45,0],$AIM" FANG_VK_MENU=1 FANG_SETTINGS=$D/wish-settings.txt "FANG_CMD=give rifle; give ammo308 20; time 12:00" FANG_VK_SIZE=1280x720 &
wait
# a base: built in one session, there when the next begins, and on that one's tape
T=16384
record built 200 "[[60,0],[2,$T],[8,0],[2,0,0,0,1],[20,0],[2,0,0,0,1],[20,0]]" "FANG_CMD=give wood 20; time 11:00" FANG_VK_SIZE=1280x720 FANG_BASE=$D/base.txt
cp $D/base.txt $D/base.txt.first
record base 260 "[[100,0,2,0],[30,8],[60,4]]" "FANG_CMD=time 11:00" FANG_VK_SIZE=1280x720 FANG_BASE=$D/base.txt
rm -f $D/room.txt.recorded; [ -f $D/room.txt ] && mv $D/room.txt $D/room.txt.recorded
rm -f $D/houses.txt.recorded; [ -f $D/houses.txt ] && mv $D/houses.txt $D/houses.txt.recorded
rm -f $D/saved.txt.recorded; [ -f $D/saved.txt ] && mv $D/saved.txt $D/saved.txt.recorded
has() { grep -qE -- "$2" $D/$1.tape; verdict $? "$1: the session has $3"; }
[ "$(grep -cE '^f.* e=1' $D/foot.tape)" = 2 ]; verdict $? "foot: the session has the map and the bag closed with Escape"
has foot '^f.* s=1000x700' "a new window size"
has foot '^f.* c=[1-9]' "chunks built"
has car '^\| place rock' "an edit file"
has base '^base block 0 ' "what was built in the one before"
! grep -q '^base ' $D/built.tape && ! grep -q '^base ' $D/foot.tape; verdict $? "built, foot: without a base there is no word of one"
[ "$(grep -c '^block ' $D/base.txt.first)" -ge 1 ] && [ "$(tail -n 1 $D/base.txt)" = end ]; verdict $? "built: the session wrote its base"
sed '/^base /d' $D/base.tape > $D/bare.tape
[ -f $D/saved.txt.recorded ]; verdict $? "car: the session saved its edits"
# a part's fingerprint (field N of an h line) that changed at least so many times: the thing did happen
moved() { [ "$(awk -v n=$2 '/^h/ { c[$n]++ } END { print length(c) }' $D/$1.tape)" -ge $3 ]; verdict $? "$1: $4"; }
moved foot 6 9 "zombies are about"
moved car 11 6 "a car is driven"
moved boat 11 6 "a boat is rowed"

# copies with one thing changed at frame 400 (or everywhere): not the same run any more
awk '/^f/ { if (++n == 400) { sub(/ k=[0-9a-f]+/, ""); $0 = $0 " k=8" } } { print }' $D/foot.tape > $D/key.tape
awk '/^f/ { for (i = 2; i <= NF; i++) if ($i ~ /^t=/) t = substr($i, 3); if (++n == 400) { sub(/ t=[0-9a-f]+/, ""); d = substr(t, length(t)); $0 = $0 " t=" substr(t, 1, length(t) - 1) (d == "0" ? "1" : "0") } } { print }' $D/foot.tape > $D/step.tape
sed -E '/^f/s/ c=[0-9]+/ c=0/' $D/foot.tape > $D/chunks.tape
head -c $(($(wc -c < $D/car.tape) * 2 / 3)) $D/car.tape > $D/cut.tape   # and one as a crash leaves it
sed 's/^go$/set FANG_VK_CAPTURE=build\/tape-check\/stolen.ppm\ngo/' $D/car.tape > $D/stranger.tape

# and those of the scope without ballistics, or without the sights
for n in aim wish; do sed 's/^go\(\r*\)$/set FANG_BALLISTICS=0\1\ngo\1/' $D/$n.tape > $D/$n-flat.tape; done
sed 's/^set FANG_SIGHTS=1/set FANG_SIGHTS=0/' $D/aim.tape > $D/aim-blind.tape
# a hardcore session of the time before both: its tape has none of the three words
sed -E '/^set FANG_(SIGHTS|BALLISTICS)=/d; /^settings/s/ballistics=mode;//' $D/before.tape > $D/old.tape

play() { local n=$1; shift; bash tools/tape.sh play $D/$n.tape "$@" > $D/$n.play.log 2>&1; echo $? > $D/$n.status; }
linux() { bash tools/wsl.sh tools/tape.sh play $D/foot.tape > $D/linux.play.log 2>&1; echo $? > $D/linux.status; }
play foot --picture $D/foot.png & play car & play key & play step & play houses & play room & play boat & play base & play bare & { [ -f build/worldvk-rustc ] && linux; } &
wait
cp $D/foot.tape $D/full.tape; cp $D/car.tape $D/seen.tape
play chunks & play cut & play stranger & play full --full --picture $D/full.png & play seen --full --picture $D/seen.png &
wait
result() { [ "$(cat $D/$1.status)" = $2 ] && grep -q "$3" $D/$1.play.log; verdict $? "$1: $4"; }
result foot 0 '^same frames=820 of=820 .*tape=whole' "played again, the same"
result car 0 '^same frames=640 of=640 .*tape=whole' "played again, the same"
result boat 0 '^same frames=920 of=920 .*tape=whole' "played again, the same"
result base 0 '^same frames=260 of=260 .*tape=whole' "played again, the same, with nothing but the tape"
result bare 1 '^different' "without its base it is another session"
result houses 0 '^same frames=470 of=470 .*tape=whole' "houses typed and clicked: played again, the same"
for what in 'edit: place house large.*adds 1' 'edit: place house large.*moved from' 'edit: place house large.*line taken out' 'edit: undone:'; do
  sed 's/\[game\] //g' $D/houses.record.log | grep -qE "$what"; verdict $? "houses: the session had '$what'"
done
# the typed house stays, the typed removal was taken back by the typed undo, and of the clicks the two Z took back two
[ "$(grep -c '^place house' $D/houses.txt.recorded)" = 2 ] && grep -q '^place house small 700 -1200' $D/houses.txt.recorded && ! grep -q '^remove house' $D/houses.txt.recorded; verdict $? "houses: the session had houses typed, and saved the two that stayed"
grep -q '^remove furniture 955 -552.3 floor 1' $D/houses.txt.recorded && grep -q '^place sofa 1139 -561 floor 1' $D/houses.txt.recorded; verdict $? "houses: the session edited a room, and saved the two lines"
[ ! -e $D/houses.txt ]; verdict $? "houses: playing it wrote no edit file"
result room 0 '^same frames=310 of=310 .*tape=whole' "a piece of furniture moved by click: played again, the same"
sed 's/\[game\] //g' $D/room.record.log | grep -qE 'edit: place dining-table .*moved from'; verdict $? "room: the session had a piece moved by click"
grep -q '^remove dining-table ' $D/room.txt.recorded && grep -q '^place dining-table .* look ' $D/room.txt.recorded; verdict $? "room: and saved its two lines"
[ ! -e $D/room.txt ]; verdict $? "room: playing it wrote no edit file"
left=$(sed -n 's/^survival .* rounds \([0-9]*\)+\([0-9]*\) .*/\1 \2/p' $D/foot.play.log | awk '{ print $1 + $2 }')
[ "${left:-0}" -gt 0 ] && [ "$left" -lt 30 ]; verdict $? "foot: shots were fired (${left:-?} of 30 rounds left)"
[ ! -e $D/saved.txt ]; verdict $? "car: playing it wrote no edit file"
result key 1 '^diverged after=3[0-9][0-9] by=4[0-9][0-9] parts=.*player' "another key is found out"
result step 1 '^diverged after=3[0-9][0-9] by=4[0-9][0-9]' "another time step, by its last bits, is found out"
result chunks 1 '^diverged .*chunks' "other chunks built are found out"
result cut 0 '^same .*tape=cut' "a tape cut off in a line plays as far as it goes"
result stranger 0 'FANG_VK_CAPTURE, which is not a switch of tapes: left out' "a switch that names a file is not taken from a tape"
[ ! -e $D/stolen.ppm ]; verdict $? "stranger: no file written"
result full 0 '^same ' "with every frame drawn, the same"
play aim & play aim-flat & play aim-blind & wait
play wish & play wish-flat & play old & wait
result aim 0 '^same .*tape=whole' "down a scope in hardcore: played again, the same"
result wish 0 '^same .*tape=whole' "the same in arcade, ballistics from the settings and begun in the launcher: played again, the same"
! grep -qE 'FANG_SIGHTS|allistics|BALLISTICS' $D/old.tape && result old 0 '^same .*tape=whole' "a hardcore session of before the sights and ballistics: played again, the same" || verdict 1 "old: the tape has no word of them"
for n in aim wish old; do
  left=$(sed -n 's/^survival .* rounds \([0-9]*\)+\([0-9]*\) .*/\1 \2/p' $D/$n.play.log | awk '{ print $1 + $2 }')
  [ "${left:-0}" -gt 0 ] && [ "$left" -lt 20 ]; verdict $? "$n: shots were fired (${left:-?} of 20 rounds left)"
  [ $n = old ] || result $n-flat 1 '^diverged .*fight' "without ballistics it is another run, so it had them"
done
result aim-blind 1 '^diverged .*fight' "without the sights it is another run, so it looked down them"
sed 's/^set FANG_WEATHER=storm$/set FANG_WEATHER=clear/' $D/storm.tape > $D/clear.tape
play storm --full --picture $D/storm-again.png & play clear --full --picture $D/clear.png &
wait
result storm 0 '^same frames=300 of=300 ' "played again, the same"
node bridge/ppm2png.mjs $D/storm.ppm $D/storm.png
[ -s $D/storm-again.png ] && cmp -s $D/storm.png $D/storm-again.png; verdict $? "storm: the replay shows the session's weather, to the byte"
[ -s $D/clear.png ] && ! cmp -s $D/storm.png $D/clear.png; verdict $? "storm: begun under a clear sky it is another picture"
node bridge/ppm2png.mjs $D/car.ppm $D/car.png
[ -s $D/seen.png ] && cmp -s $D/car.png $D/seen.png; verdict $? "the last picture of the replay is the one the session showed (every frame drawn)"
# with only the last frames drawn the birds are elsewhere and hills at the horizon a shade off (their map was made in other steps; 2 bytes in a thousand on
# the island): at most five in a thousand by more than 8 of 255
alike() {
  node -e 'const { readFileSync } = require("fs"), { inflateSync } = require("zlib");
    const read = (f) => { const b = readFileSync(f); return inflateSync(b.subarray(41, 41 + b.readUInt32BE(33))); };
    const [a, b] = process.argv.slice(1).map(read); let n = 0, far = 0;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) { n++; if (Math.abs(a[i] - b[i]) > 8) far++; }
    console.log(`${n} of ${a.length} bytes differ, ${far} by more than 8`); process.exit(a.length === b.length && far * 200 <= a.length ? 0 : 1);' "$1" "$2"
}
said=$(alike $D/foot.png $D/full.png 2>&1); verdict $? "the last picture, all frames drawn or only the last ($(echo "$said" | tail -1))"
if [ -f $D/linux.status ]; then result linux 0 '^same ' "foot.tape from Windows, played on Linux, the same"; else echo "SKIP tape: on Linux (no build/worldvk-rustc)"; fi
exit $failed
