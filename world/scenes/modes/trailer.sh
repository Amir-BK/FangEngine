#!/bin/bash
# How the trailer's played and scripted clips of Battle Royale and Airlift are made (slots R-title, R1 to R5, A-title, A1 to A3), with build/worldvk.exe on Windows.
# Usage (Git Bash, from the checkout): bash world/scenes/modes/trailer.sh SLOT ...     writes build/films/SLOT.mp4 and SLOT.wav
# The scripted ones (R-title, A-title, A3) are scenes and go through tools/film.sh.
set -e
cd "$(dirname "$0")/../../.."
W=$(pwd -W); D=build/films; M=world/scenes/modes; mkdir -p $D
export MSYS_NO_PATHCONV=1
# film.mjs with PRE=S: first S seconds in steps of 40 ms, not kept (the long way of an airlift run at half the cost; another step is another run)
sed 's#^if (!length) fail#for (let i = 0; i < Math.round(Number(process.env.PRE || 0) * 25); i++) await game.step(0, 40).catch(fail);\nif (!length) fail#' tools/film.mjs > build/film-pre.mjs
# played NAME KEYS HOLD PRE FROM TO ENV=val ...   (TO 0: as long as the keys)
played() {
  n=$1; keys=$2; hold=$3; pre=$4; from=$5; to=$6; shift 6
  PRE=$pre KEYS=$keys BLUR=1 env FANG_SURVIVAL=1 FANG_WEATHER=clear FANG_VK_FILL=1 FANG_VK_SIZE=1920x1080 FANG_VK_SOUND=1 FANG_VK_SOUND_WAV=$W/$D/$n.raw.wav "$@" \
    node build/film-pre.mjs $D/$n.mp4 50 $hold $from $to build/worldvk.exe
  dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 $D/$n.mp4)
  ffmpeg -y -loglevel error -ss $(python -c "print($hold/50+$pre+$from)") -i $D/$n.raw.wav -t $dur $D/$n.wav && rm $D/$n.raw.wav
}
scene() { # NAME FILE FROM TO
  FROM=$3 TO=$4 bash tools/film.sh $M/$2.scene $1
  ffmpeg -y -loglevel error -i $D/$1.mp4 -vn $D/$1.wav
}
idle() { echo "[[$1,0,0,0,0,0]]" > build/idle.json; }
ROYALE="FANG_ROYALE=1 FANG_ROYALE_SEED=7"
for slot; do case $slot in
  R-title) scene R-title r-title 3.52 7.78 ;;
  A-title) scene A-title a-title 1.4 5.66 ;;
  A3) scene A3 a3-crash 5.27 9.55 ;;
  R1) played R1 $M/r1-jump.keys.json 30 0 20.06 22.44 $ROYALE ;;
  R2) played R2 $M/r2-canopy.keys.json 30 0 31.6 34.0 $ROYALE ;;
  R3) played R3 $M/r3-attach.keys.json 20 0 1.28 5.54 "FANG_CMD=time 10:00; heli; give carbine; give suppressor; give scope; give foregrip; give ammo556 60" ;;
  R4) played R4 $M/r4-fight.keys.json 30 0 2.78 7.04 $ROYALE FANG_SCENE=$W/$M/r4-fight.scene FANG_SCENE_HOLD=30 ;;
  R5) Z='zombies 40; zombies 40; zombies 40'
      played R5 $M/r5-horde.keys.json 30 0 50.45 56.6 $ROYALE FANG_ROYALE_ZOMBIES=1 \
        "FANG_CMD=at 2355; heal; give ak; give ammo762 300; at 2420; $Z; at 2520; heal; at 2560; heal; zombies 40; at 2620; heal; at 2680; heal; zombies 40; at 2740; heal; at 2800; heal" ;;
  # (an airlift slot holds the GPU about 7 minutes: build/one.sh takes a lock older than 6 for a dead one)
  A1) idle 213; played A1 build/idle.json 30 199.4 0 0 "FANG_CMD=airlift deliver auto" ;;
  A1-b) idle 213; played A1-b build/idle.json 30 191.5 0 0 "FANG_CMD=airlift deliver auto" ;;
  A2) idle 307; played A2 build/idle.json 30 71.28 0 0 "FANG_CMD=airlift fetch auto" ;;
  *) echo "trailer: no slot $slot" >&2; exit 2 ;;
esac; done
