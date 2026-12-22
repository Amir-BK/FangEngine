#!/bin/bash
# Records what the world sounds like (FANG_VK_SOUND=1, worldvk's sound.rs) in scripted runs, offscreen and without a sound device, and
# measures the recordings: loudness of each side for every second, holes, clicks. Nothing is played and no window opens.
# Usage (Git Bash): bash tools/hear-world.sh [drive|flight|flyby|walk|siege|hands]     first: tools/build-vk-rustc.sh, tools/hear.sh (its binary measures)
#   drive    beside a parked car, in, off, a corner, the handbrake, standing, out      flight   the autopilot's circuit in the cockpit
#   flyby    the autopilot's take-off seen by a camera that stands on the ground, with other aeroplanes about
#   walk     survival, on foot: running, sprinting, sneaking, over grass and road
#   siege    survival: in at a front door, shut it, five zombies beat it down, shots, and the end
#   hands    survival, before a bookshelf: search it, take all, an empty shotgun, a pistol and its reload, the bat, eat, drop, pick up
#   (these three fail if an event is neither heard nor said to be silent; a click is no fault in them where a sound has just begun)
#   writes build/hear/world-NAME.wav, .png (a spectrogram), .txt (the measures) and .log (what was heard, second by second)
[ "$1" = "--help" ] && { sed -n '2,12p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/hear
export MSYS_NO_PATHCONV=1
record() { # NAME SCRIPT NAME=value...
  local n=$1 log; case $1 in walk|siege|hands) log=build/hear/world-$1.log ;; esac; echo "$2" > build/hear/world-$n.json; shift 2
  node bridge/snapshot.mjs --script build/hear/world-$n.json --out build/hear/world-$n-end.png -- wsl -d rattle -u root --cd "$W" -- env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib FANG_VK_SIZE=640x360 FANG_VK_VIEW=4 \
    FANG_VK_SOUND=1 FANG_VK_SOUND_LOG=1 FANG_VK_SOUND_WAV=build/hear/world-$n.wav "$@" build/worldvk-rustc > build/hear/world-$n.log 2>&1
  wsl -d rattle -u root --cd "$W" -- build/hear-rustc look build/hear/world-$n.wav $log > build/hear/world-$n.txt 2>&1
  echo $? > build/hear/world-$n.exit
}
ran=${*:-drive flight flyby walk siege hands}
for r in $ran; do
  case $r in
    # keys: 65536 F, 4 forwards, 1 and 2 steer, 32 the handbrake, 8 backwards; a frame is 16 ms
    drive) record drive "[[60,0],[10,65536],[120,0],[110,4],[70,32],[100,0],[250,4],[60,5],[120,4],[120,0],[60,8],[120,0],[10,65536],[120,0]]" FANG_CARS=1 "FANG_CMD=tp car" & ;;
    flight) record flight "[[4000,0]]" FANG_AUTOPILOT=circuit FANG_FLIGHT_CAM=cockpit & ;;
    flyby) record flyby "[[3000,0]]" FANG_AUTOPILOT=takeoff FANG_FLIGHT_CAM=flyby FANG_TRAFFIC=12 & ;;
    # E is 1024, C 256, R 262144, the 2 key 4194304; a fifth number of 1 is the left mouse button; 898 to the side turns round
    walk) record walk "[[60,0],[190,4],[125,20],[60,0],[2,256],[250,4],[2,256],[250,5],[60,0]]" FANG_SURVIVAL=1 FANG_HOUSES=1 "FANG_CMD=tp 0 0" & ;;
    siege) record siege "[[20,0],[2,1024],[25,0],[34,4],[1,0,898,0,2],[20,0,0,0,2],[2,1024,0,0,2],[900,0],$(for i in 1 2 3 4 5 6 7 8; do echo -n "[2,0,0,0,3],[28,0,0,0,2],"; done)[240,0]]" \
      FANG_SURVIVAL=1 FANG_HOUSES=1 FANG_SURVHUD_DEMO=carry "FANG_CMD=tp 910 -290; zombies 5" & ;;
    # the keys 1, 2, 3 and 7 are 2097152, 4194304, 8388608 and 68719476736, I is 8589934592 and X 128
    hands) record hands "[[80,0],[2,1024],[260,0],[2,1024],[60,0],[2,8388608],[90,0],[2,8589934592],[20,0],[2,128],[20,0],[2,8589934592],[60,0],[2,1024],[90,0],[2,68719476736],[20,0],[2,0,0,0,1],[40,0],[2,4194304],[20,0],[2,0,0,0,1],[60,0],[2,0,0,0,1],[60,0],[2,2097152],[20,0],[2,0,0,0,1],[30,0],[2,0,0,0,1],[40,0],[2,262144],[150,0]]" \
      FANG_SURVIVAL=1 FANG_HOUSES=1 FANG_SURVHUD_DEMO=carry FANG_CMD_AT=40 "FANG_CMD=give shotgun; tp 1085 -395" & ;;
    *) echo "unknown run $r" >&2; exit 2 ;;
  esac
done
wait
status=0
# every event has its sound or a line that says why it is silent, and what the run is there for did happen: heard LOG "KIND KIND ..."
heard() {
  sed 's/\[game\] //g' "$1" | awk -v must="$2" '
    BEGIN {
      want["shot"] = "gun/"; want["swing"] = "blow/swing"; want["dry"] = "handling/dry"; want["reload"] = "handling/(magazine|rounds)"
      want["reloaded"] = "handling/ready"; want["hit"] = "blow/hit"; want["hurt"] = "blow/bitten"; want["noticed"] = "_alert"; want["attack"] = "_attack"
      want["zombie died"] = "(walker|feral)_death"; want["player died"] = "player_death"; want["door"] = "door/(open|close)"; want["door hit"] = "door/struck"
      want["door broken"] = "door/broken"; want["search started"] = "handling/search"; want["picked up"] = "pick_up"; want["used"] = "handling/eat"; want["dropped"] = "put_down" }
    /event at/ { sub(/.*event at [0-9.]+ s: /, ""); events[$0]++ }
    /silent at/ { sub(/.*silent at [0-9.]+ s: /, ""); sub(/ \(.*/, ""); silent[$0]++ }
    /once at/ { at = $0; sub(/.*once at /, "", at); at += 0; for (k in want) if ($0 ~ want[k]) sounds[k]++; if ($0 ~ /step\//) ground($0) }
    function ground(l) { g = l ~ /"wood", 1/ ? "wood" : l ~ /"road", 1/ ? "road" : l ~ /"road", 0/ ? "grass" : "other"; if (l ~ /step\/player/) under[g]++; if (l ~ /step\/player.*"force", 0.15/) sneaks++ }
    END {
      for (k in events) { line = line " " k " " events[k] "=" sounds[k] + 0 "+" silent[k] + 0 ","; if (events[k] != sounds[k] + silent[k]) bad = bad " " k "," }
      print "   events=sounds+silent:" line
      print "   steps of the player: road " under["road"] + 0 ", grass " under["grass"] + 0 ", wood " under["wood"] + 0 "; sneaking " sneaks + 0
      if (bad) print "FAIL neither heard nor said to be silent:" bad
      n = split(must, m, ","); for (i = 1; i <= n; i++) { have = m[i] == "road" || m[i] == "grass" || m[i] == "wood" ? under[m[i]] : m[i] == "sneaking" ? sneaks : events[m[i]]; if (!have) missing = missing " " m[i] "," }
      if (missing) print "FAIL the run is there for these, and they did not happen:" missing
      exit (bad || missing) ? 1 : 0 }'
}
for r in $ran; do
  [ "$(cat build/hear/world-$r.exit)" = 0 ] || status=1
  echo "$r: $(grep '^whole' build/hear/world-$r.txt)"; grep '^FAIL\|cannot' build/hear/world-$r.txt build/hear/world-$r.log
  case $r in
    walk) heard build/hear/world-$r.log "road,grass,sneaking,noticed" || status=1 ;;
    siege) heard build/hear/world-$r.log "door,door hit,door broken,shot,hit,zombie died,hurt,noticed,attack,player died,wood" || status=1 ;;
    hands) heard build/hear/world-$r.log "search started,used,dropped,picked up,dry,swing,shot,reload,reloaded" || status=1 ;;
  esac
done
exit $status
