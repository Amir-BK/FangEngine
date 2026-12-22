#!/bin/bash
# Stand-in build with real rustc, for checking the code without the Rattle compiler.
# Run on Linux from anywhere; writes build/<example>-rustc (and libfang/libworldgen/libworldlib/libflightlib/libsurvival rlibs).
#   EXAMPLES  which examples to build (default: all of them)
#   JOBS      how many examples to compile at the same time (default 4)
set -e
cd "$(dirname "$0")/.."
mkdir -p build
. tools/crates.sh
EXAMPLES=${EXAMPLES:-"asteroids demo world worldcheck worldbench radiance flightcheck flightview aircheck reliefcheck carcheck housecheck walkcheck furnishcheck survivalcheck editcheck civiccheck"}
# -D warnings: the code must build with no warnings (dead code is allowed in the libraries, whose API is wider than any one example)
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fang -o build/libfang.rlib fang/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o build/libworldgen.rlib $(crate_dir worldgen)/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name flightlib -L dependency=build --extern fang=build/libfang.rlib -o build/libflightlib.rlib $(crate_dir flightlib)/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name survival -L dependency=build --extern fang=build/libfang.rlib -o build/libsurvival.rlib $(crate_dir survival)/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldlib -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib -o build/libworldlib.rlib $(crate_dir worldlib)/src/lib.rs
# the examples do not depend on each other: up to JOBS at a time
JOBS=${JOBS:-4}
build_example() {
  rustc --edition 2021 -O -D warnings -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern worldlib=build/libworldlib.rlib --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib -o build/$1-rustc $(crate_dir $1)/src/main.rs
}
PIDS=()
for ex in $EXAMPLES; do
  while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n || true; done
  build_example "$ex" &
  PIDS+=($!)
done
status=0
for p in "${PIDS[@]}"; do wait "$p" || status=1; done   # a failed example fails the script, after the others have finished
exit $status
