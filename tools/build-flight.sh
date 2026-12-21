#!/bin/bash
# Builds the flight slice (fang + examples/flightlib + the binaries flightcheck and flightview) three ways, in Linux (WSL distro `rattle`):
#   rustc   rustc -O -D warnings            -> build/flightcheck-rustc, build/flightview-rustc
#   dev     the Rattle compiler, dev build  -> build/flightcheck,       build/flightview
#   o3      the Rattle compiler, -O3        -> build/flightcheck-o3,    build/flightview-o3
# Usage: bash tools/build-flight.sh [rustc|dev|o3|all]   (default all)
#   BINS       which binaries (default "flightcheck flightview")
#   RATTLE_REPO / RATTLE as in tools/build.sh
# The invocations are those of tools/build.sh and tools/build-rustc.sh. Rlibs go to build/flight/ so that the shared build/ files are untouched.
set -euo pipefail
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
P=$(cd "$(dirname "$0")/.." && pwd)
MODE=${1:-all}
BINS=${BINS:-"flightcheck flightview"}
mkdir -p "$P/build/flight"

build_rustc() {
  cd "$P"
  rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fang -o build/flight/libfang.rlib fang/src/lib.rs
  rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name flightlib -L dependency=build/flight --extern fang=build/flight/libfang.rlib -o build/flight/libflightlib.rlib examples/flightlib/src/lib.rs
  for ex in $BINS; do
    rustc --edition 2021 -O -D warnings -L dependency=build/flight --extern fang=build/flight/libfang.rlib --extern flightlib=build/flight/libflightlib.rlib -o build/$ex-rustc examples/$ex/src/main.rs
  done
}

build_rattle() {   # $1 = output suffix, rest = extra rattle flags
  local SUF=$1; shift
  local REPO=${RATTLE_REPO:-/root/rattle}
  local L=$REPO/rattle/library
  local RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
  [ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
  [ -x "$RATTLE" ] || { echo "error: no Rattle compiler found; run tools/bootstrap-rattle.sh" >&2; exit 1; }
  local W
  W=$(mktemp -d)
  trap 'rm -rf "$W"' RETURN
  mkdir -p "$W/examples"
  cp -r "$P/fang" "$W/"
  cp -r "$P/examples/flightlib" "$W/examples/"
  for ex in $BINS; do cp -r "$P/examples/$ex" "$W/examples/"; done
  for ex in $BINS; do
    "$RATTLE" build --unproved --crate-name $ex --output "$W/$ex" \
      --library-crates core,os,access,heap,global,alloc,std "$@" \
      core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
      heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
      alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
      fang="$W/fang/src/lib.rs",core,std \
      flightlib="$W/examples/flightlib/src/lib.rs",core,std,fang \
      $ex="$W/examples/$ex/src/main.rs",core,std,fang,flightlib
    cp "$W/$ex" "$P/build/$ex$SUF"
    ls -l "$P/build/$ex$SUF"
  done
}

case $MODE in
  rustc) build_rustc ;;
  dev) build_rattle "" ;;
  o3) build_rattle -o3 -O3 ;;
  all) build_rustc; build_rattle ""; build_rattle -o3 -O3 ;;
  *) echo "usage: $0 [rustc|dev|o3|all]" >&2; exit 2 ;;
esac
