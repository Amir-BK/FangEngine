#!/bin/bash
# Builds Fang and its examples with the Rattle compiler, on x86-64 Linux.
# Usage: bash tools/build.sh [extra rattle flags, e.g. -O3]
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   RATTLE       the compiler (default: the bootstrap's build/rattle, else its stage-2 compiler)
# Rattle's standard library is compiled from source in the same step, so Bazel isn't needed.
# Output: build/asteroids and build/demo. These builds check no proofs.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
L=$REPO/rattle/library
RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
[ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
[ -x "$RATTLE" ] || { echo "error: no Rattle compiler found; run tools/bootstrap-rattle.sh" >&2; exit 1; }

# Compile from a copy on the Linux filesystem, which is much faster than a Windows mount under WSL.
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cp -r "$P/fang" "$P/examples" "$W/"
mkdir -p "$P/build"
for ex in asteroids demo; do
  "$RATTLE" build --unproved --crate-name $ex --output "$W/$ex" \
    --library-crates core,os,access,heap,global,alloc,std "$@" \
    core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
    heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
    alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
    fang="$W/fang/src/lib.rs",core,std \
    $ex="$W/examples/$ex/src/main.rs",core,std,fang
  cp "$W/$ex" "$P/build/$ex"
done
ls -l "$P/build/asteroids" "$P/build/demo"
