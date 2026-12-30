#!/bin/bash
# Builds Fang and its examples with the Rattle compiler, on x86-64 Linux.
# Usage: bash tools/build.sh [extra rattle flags, e.g. -O3]
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   RATTLE       the compiler (default: the bootstrap's build/rattle, else its stage-2 compiler)
#   EXAMPLES     which examples to build (default: all of them)
#   OUT_SUFFIX   appended to the output name (e.g. -o3 gives build/world-o3)
# Rattle's standard library is compiled from source in the same step, so Bazel isn't needed.
# Output: build/<example>. These builds check no proofs (tools/prove.sh does).
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
L=$REPO/rattle/library
RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
[ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
[ -x "$RATTLE" ] || { echo "error: no Rattle compiler found; run tools/bootstrap-rattle.sh" >&2; exit 1; }
EXAMPLES=${EXAMPLES:-"asteroids demo world worldcheck worldbench radiance flightcheck flightview aircheck reliefcheck carcheck bikecheck housecheck walkcheck manycheck survivalcheck npccheck editcheck civiccheck"}
OUT_SUFFIX=${OUT_SUFFIX:-}

# Compile from a copy on the Linux filesystem, which is much faster than a Windows mount under WSL.
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cp -r "$P/fang" "$P/fangecho" "$W/"
. "$P/tools/crates.sh"
copy_crates "$W/examples"   # and those of world/
mkdir -p "$P/build"
for ex in $EXAMPLES; do
  DEPS=core,std,fang
  EXTRA=""
  case $ex in
    flightcheck|flightview) DEPS=core,std,fang,flightlib; EXTRA="flightlib=$W/examples/flightlib/src/lib.rs,core,std,fang" ;;
    world|aircheck|reliefcheck|carcheck|bikecheck|housecheck|walkcheck|manycheck|stepcheck|survivalcheck|npccheck|stagecheck|editcheck|civiccheck|eztreecheck|namecheck|boatview|stairview|posecheck) DEPS=core,std,fang,worldgen,flightlib,survival,worldlib; EXTRA="gamerules_rs=$W/examples/gamerules_rs/src/lib.rs,core,std worldgen=$W/examples/worldgen/src/lib.rs,core,std flightlib=$W/examples/flightlib/src/lib.rs,core,std,fang survival=$W/examples/survival/src/lib.rs,core,std,fang,gamerules_rs worldlib=$W/examples/worldlib/src/lib.rs,core,std,fang,worldgen,flightlib,survival" ;;
    echocheck) DEPS=core,std,fang,fangecho; EXTRA="fangecho=$W/fangecho/src/lib.rs,core,std,fang" ;;
    weathercheck|rivercheck|world*) DEPS=core,std,fang,worldgen; EXTRA="worldgen=$W/examples/worldgen/src/lib.rs,core,std" ;;
  esac
  "$RATTLE" build --unproved --crate-name $ex --output "$W/$ex" \
    --library-crates core,os,access,heap,global,alloc,std "$@" \
    core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
    heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
    alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
    fang="$W/fang/src/lib.rs",core,std $EXTRA \
    $ex="$W/examples/$ex/src/main.rs",$DEPS
  cp "$W/$ex" "$P/build/$ex$OUT_SUFFIX"
  ls -l "$P/build/$ex$OUT_SUFFIX"
done
