#!/bin/bash
# Checks that the game is heard: it takes every sound it has in sounds/ (worldvk --check-sounds, the game's own reader), one bad file silences only itself,
# and a player who walks in the full game, as tools/survive.cmd starts it, hears steps and more, in a recording that is not silent. No window, no sound device.
# Usage (Git Bash, it needs node): bash tools/check-sounds.sh     first: bash tools/wsl.sh tools/build-vk-rustc.sh; about 45 s; build/sounds.log is the walk's log
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
B=build/worldvk-rustc; T=build/sounds-check
[ -f "$B" ] || { echo "FAIL $B is not there: tools/build-vk-rustc.sh first"; exit 1; }
rc=0
rm -rf $T; mkdir -p $T; cp -r sounds $T/
read_all() { wsl -d rattle -u root --cd "$W/$1" -- "$W/$B" --check-sounds; }   # FOLDER with sounds/ in it

read_all . || rc=1

for i in $(seq 40); do echo "in    extra$i 0 0..1"; done >> $T/sounds/step.patch
said=$(read_all $T); code=$?
all=$(sed -n 's/^FAIL [0-9]* of \([0-9]*\) sounds.*/\1/p' <<< "$said")
if [ $code = 1 ] && [ -n "$all" ] && grep -q "^FAIL $((all - 1)) of $all sounds" <<< "$said" && grep -q '^FAIL sounds/step.patch: .* inputs' <<< "$said"; then
  echo "PASS a sound with too many inputs is told, and the $((all - 1)) others are heard"
else
  echo "FAIL a sound with too many inputs:"; echo "$said"; rc=1
fi

# 4 is forwards; a frame is 16 ms
echo '[[30,0],[190,4]]' > $T/walk.json
node bridge/snapshot.mjs --script $T/walk.json --out $T/end.png -- wsl -d rattle -u root --cd "$W" -- env \
  VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  FANG_SURVIVAL=1 FANG_WEATHER=auto FANG_VK_SIZE=320x200 FANG_VK_SOUND=1 FANG_VK_SOUND_LOG=1 FANG_VK_SOUND_WAV=$T/walk.wav $B > build/sounds.log 2>&1
steps=$(grep -ac 'once at.*step/player' build/sounds.log)
# the root mean square of the samples behind the 44 bytes of the header, in thousandths of full scale
loud=$(node -e 'const b = require("fs").readFileSync(process.argv[1]); let s = 0, n = 0; for (let i = 44; i + 1 < b.length; i += 2) { const v = b.readInt16LE(i) / 32768; s += v * v; n++; } console.log(n > 88200 ? Math.round(1000 * Math.sqrt(s / n)) : -1);' $T/walk.wav 2>/dev/null || echo -1)
if [ "$loud" -ge 2 ] && [ "$steps" -ge 2 ]; then echo "PASS the game is heard: $steps steps of the player, loudness $loud of 1000"
else echo "FAIL the game is not heard: $steps steps of the player, loudness $loud of 1000 (-1: no recording); build/sounds.log"; grep -aiE 'sound: |left out|error|panic' build/sounds.log | head -5; rc=1; fi
rm -rf $T
exit $rc
