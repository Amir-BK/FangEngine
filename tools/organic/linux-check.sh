#!/bin/bash
# Linux half of tools/check-organic.sh (the WSL distro `rattle`): builds a check binary and runs it.
#   linux-check.sh rustc    main.rs + the port with rustc (-D warnings)        -> build/organic/dump-rustc.txt
#   linux-check.sh rattle   the same with the Rattle compiler (as tools/build.sh) -> build/organic/dump-rattle.txt
#   linux-check.sh math     mathcheck.rs: js_sin/js_cos/js_atan2/js_hypot against node's results (build/organic/math.txt)
set -euo pipefail
P=$(cd "$(dirname "$0")/../.." && pwd)
. "$P/tools/crates.sh"
MODE=${1:?mode: rustc | rattle | math}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=$P/build/organic
S=$O/stage-$MODE
rm -rf "$S"
mkdir -p "$S"
cp "$P/$(crate_dir worldgen)/src/organic_rng.rs" "$S/"
case $MODE in
  rustc)
    cp "$P/tools/organic/main.rs" "$P/$(crate_dir worldgen)/src/organic_streets.rs" "$S/"
    rustc --edition 2021 -O -D warnings -o "$O/organic-check-rustc" "$S/main.rs"
    "$O/organic-check-rustc" "$P/tools/organic/cases.txt" "$O/dump-rustc.txt"
    ;;
  math)
    cp "$P/tools/organic/mathcheck.rs" "$S/main.rs"
    rustc --edition 2021 -O -D warnings -o "$O/mathcheck" "$S/main.rs"
    "$O/mathcheck" "$O/math.txt"
    ;;
  rattle)
    # Same invocation as tools/build.sh: the compiler builds Rattle's standard library from source in the same step.
    cp "$P/tools/organic/main.rs" "$P/$(crate_dir worldgen)/src/organic_streets.rs" "$S/"
    REPO=${RATTLE_REPO:-/root/rattle}
    L=$REPO/rattle/library
    RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
    [ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
    [ -x "$RATTLE" ] || { echo "error: no Rattle compiler found" >&2; exit 1; }
    W=$(mktemp -d)
    trap 'rm -rf "$W"' EXIT
    cp -r "$S" "$W/src"
    shift
    "$RATTLE" build --unproved --crate-name organic_check --output "$W/organic_check" \
      --library-crates core,os,access,heap,global,alloc,std "$@" \
      core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
      heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
      alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
      organic_check="$W/src/main.rs",core,std
    cp "$W/organic_check" "$O/organic-check-rattle"
    "$O/organic-check-rattle" "$P/tools/organic/cases.txt" "$O/dump-rattle.txt"
    ;;
  *) echo "unknown mode $MODE" >&2; exit 1 ;;
esac
