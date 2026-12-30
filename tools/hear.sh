#!/bin/bash
# Renders the sounds of sounds/*.patch without a sound device: WAV files, a picture of each and measurements as text, in build/hear/.
#   bash tools/hear.sh                                 every preset of every patch in what suits it, and a pass-by in stereo
#   bash tools/hear.sh play motor pickup drive         one of them; also  alone=STEP  and  KNOB=VALUE ...
#   bash tools/hear.sh show motor | blocks | check | speed motor car | speed rain open rain=1 storm=1 | compare build/hear/A.wav build/hear/B.wav
#   bash tools/hear.sh look FILE.wav                   a stereo recording of the world (FANG_VK_SOUND_WAV): loudness, sides, holes, clicks
#   --no-build first: use build/hear-rustc as it is.   --rattle first: also build with the Rattle compiler (dev and -O3), play
#   everything with all three and require the same samples and text. Nothing is played aloud.
# Run from Git Bash on Windows (it goes on in the WSL distro) or on Linux.
[ "$1" = "--help" ] && { sed -n '2,9p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then exec bash tools/wsl.sh tools/hear.sh "$@"; fi
BUILD=1; RATTLE_TOO=0
while [ $# -gt 0 ]; do
  case $1 in --no-build) BUILD=0; shift ;; --rattle) RATTLE_TOO=1; shift ;; *) break ;; esac
done
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/hear
mkdir -p "$O"
. tools/crates.sh

build_rattle() { # SUFFIX [compiler flags]
  local sfx=$1; shift
  local REPO=${RATTLE_REPO:-/root/rattle}
  local L=$REPO/rattle/library
  local RC=${RATTLE:-$REPO/rattle/build/rattle}
  [ -x "$RC" ] || RC=$REPO/rattle/build/stage2/rattle
  local W=$(mktemp -d)   # a copy on the Linux filesystem is much faster to compile from than a Windows mount; left in /tmp
  cp -r fang fangsynth rattlib "$W/"
  copy_crates "$W/examples"   # and those of world/
  "$RC" build --unproved --crate-name hear --output "$W/out" \
    --library-crates core,os,access,heap,global,alloc,std "$@" \
    core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
    heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
    alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
    fang="$W/fang/src/lib.rs",core,std fangsynth="$W/fangsynth/src/lib.rs",core,std,fang rattlib="$W/rattlib/src/lib.rs",core,std,fang \
    worldgen="$W/examples/worldgen/src/lib.rs",core,std flightlib="$W/examples/flightlib/src/lib.rs",core,std,fang \
    gamerules_rs="$W/examples/gamerules_rs/src/lib.rs",core,std \
    survival="$W/examples/survival/src/lib.rs",core,std,fang,gamerules_rs \
    worldlib="$W/examples/worldlib/src/lib.rs",core,std,fang,worldgen,flightlib,survival \
    hear="$W/examples/hear/src/main.rs",core,std,fang,fangsynth,rattlib,worldgen,worldlib
  cp "$W/out" "build/hear-$sfx"
}

# the three builds do not depend on each other
if [ $RATTLE_TOO = 1 ]; then
  build_rattle dev & ra=$!
  build_rattle o3 -O3 & rb=$!
fi

if [ $BUILD = 1 ]; then
  F="--edition 2021 -O -D warnings -L dependency=build"
  lib() { local n=$1 f=$2; shift 2; rustc $F -A dead_code --crate-type rlib --crate-name $n "$@" -o build/lib$n.rlib $f; }
  X="--extern fang=build/libfang.rlib"
  lib fang fang/src/lib.rs
  lib fangsynth fangsynth/src/lib.rs $X & a=$!
  lib rattlib rattlib/src/lib.rs $X & b=$!
  lib worldgen $(crate_dir worldgen)/src/lib.rs & c=$!
  lib flightlib $(crate_dir flightlib)/src/lib.rs $X & d=$!
  lib gamerules_rs $(crate_dir gamerules_rs)/src/lib.rs & g=$!
  wait $g
  lib survival $(crate_dir survival)/src/lib.rs $X --extern gamerules_rs=build/libgamerules_rs.rlib & e=$!
  wait $a; wait $b; wait $c; wait $d; wait $e
  X="$X --extern worldgen=build/libworldgen.rlib"
  lib worldlib $(crate_dir worldlib)/src/lib.rs $X --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib
  rustc $F $X --extern fangsynth=build/libfangsynth.rlib --extern rattlib=build/librattlib.rlib --extern worldlib=build/libworldlib.rlib -o build/hear-rustc $(crate_dir hear)/src/main.rs
fi

# Everything with one binary into one folder, side by side: play_all BINARY DIR
play_all() {
  local bin=$1 dir=$2 status=0 pids=() m s p
  mkdir -p "$dir"
  "$bin" check > "$dir/check.txt" || { cat "$dir/check.txt"; status=1; }
  for m in motor_old motor; do
    for s in car:idle car:sweep car:drive pickup:idle pickup:sweep pickup:drive aeroplane:idle aeroplane:sweep aeroplane:flight; do
      "$bin" play $m ${s%:*} ${s#*:} "$dir" > "$dir/$m-${s%:*}-${s#*:}.txt" & pids+=($!)
    done
  done
  for s in tyres:car:road tyres:car:grass tyres:car:sand tyres:car:mud tyres:aeroplane:road wind:open:air wind:open:jump flutter:canopy:jump bicycle:ride:ride bicycle:rusty:ride tyres:bicycle:road rain:open:shower gale:open:gusts gale:open:blizzard radio:car:signal radio:place:signal river:open:river; do
    "$bin" play ${s//:/ } "$dir" > "$dir/${s//:/-}.txt" & pids+=($!)
  done
  # what is played once: four takes of each; one job a patch, and a step on each kind of ground
  for m in gun report crack door blow handling voice step thunder fire siren chute bell timber house blast; do {
    st=0
    for s in $(sed -n 's/^preset //p' sounds/$m.presets); do
      if [ $m = step ]; then
        for g in road=0 road=1 wood=1 sand=1 mud=1 water=1 snow=1; do "$bin" play step $s takes "$dir" $g > "$dir/step-$s-${g/=/}.txt" || st=1; done
      elif [ $m = thunder ]; then
        for g in "0.05 1" "0.3 0.15" "1 0"; do "$bin" play thunder $s takes "$dir" far=${g% *} crack=${g#* } > "$dir/thunder-far${g% *}.txt" || st=1; done
      elif [ $m = timber ]; then
        for g in "0 1.3" "0.5 2.7" "1 4.1"; do "$bin" play timber $s takes "$dir" size=${g% *} falls_for=${g#* } > "$dir/timber-$s-size${g% *}.txt" || st=1; done
      elif [ $m = house ]; then
        for g in "0 0" "1 0" "0 1" "1 1"; do "$bin" play house $s takes "$dir" size=${g% *} wood=${g#* } > "$dir/house-$s-size${g% *}-wood${g#* }.txt" || st=1; done
      else "$bin" play $m $s takes "$dir" > "$dir/$m-$s-takes.txt" || st=1; fi
    done
    exit $st; } & pids+=($!)
  done
  { "$bin" pass "$dir" && "$bin" look "$dir/pass.wav"; } > "$dir/pass.txt" & pids+=($!)   # through the mixer, in stereo
  for p in "${pids[@]}"; do wait "$p" || status=1; done
  return $status
}

if [ $RATTLE_TOO = 1 ]; then
  wait $ra; wait $rb
  status=0; pids=()
  for v in rustc dev o3; do play_all build/hear-$v "$O/$v" & pids+=($!); done
  for p in "${pids[@]}"; do wait "$p" || status=1; done
  for v in rustc dev o3; do sed -i "s#$O/$v/##" "$O/$v"/*.txt; done
  for v in dev o3; do
    if diff -rq "$O/rustc" "$O/$v"; then echo "PASS $v: the same samples, pictures and text as rustc ($(ls "$O/$v"/*.wav | wc -l) sounds)"; else echo "FAIL $v differs from rustc"; status=1; fi
  done
  exit $status
fi
if [ $# -gt 0 ]; then
  if [ "$1" = play ]; then p=$2 q=$3 s=$4; shift 4; exec build/hear-rustc play $p $q $s "$O" "$@"; fi
  exec build/hear-rustc "$@"
fi
status=0
play_all build/hear-rustc "$O" || status=1
for f in "$O"/motor*-*-*.txt "$O"/tyres-*.txt "$O"/{wind,flutter,bicycle,rain,gale,river}-*.txt "$O"/{thunder,gun,report,crack,door,blow,handling,voice,step,chute,bell,timber,house,blast}-*.txt "$O"/pass.txt; do echo "$(basename "$f" .txt): $(grep '^whole' "$f")"; grep -h '^FAIL\|^warn' "$f" || true; done
exit $status
