#!/bin/bash
# Stand-in build with real rustc, for checking the code without the Rattle compiler.
# Run on Linux from anywhere; writes build/<example>-rustc (and the rlibs: libfang, and the world's four if a program needs them).
#   EXAMPLES  which examples to build (default: all of them)
#   JOBS      how many examples to compile at the same time (default 4)
#   FLAGS     more flags for rustc, for the libraries and the examples (tools/check-rustc.sh builds for this processor)
set -e
cd "$(dirname "$0")/.."
mkdir -p build
. tools/crates.sh
EXAMPLES=${EXAMPLES:-"asteroids demo world worldcheck worldbench radiance flightcheck flightview aircheck reliefcheck carcheck bikecheck housecheck walkcheck manycheck furnishcheck survivalcheck npccheck editcheck civiccheck weathercheck rivercheck"}
# -D warnings: the code must build with no warnings (dead code is allowed in the libraries, whose API is wider than any one example)
rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name fang -o build/libfang.rlib fang/src/lib.rs
# the world's libraries, only if a program asked for uses them (a blank EXAMPLES asks for the libraries themselves)
WORLD=0
[ -n "${EXAMPLES// /}" ] || WORLD=1
for ex in $EXAMPLES; do ! uses_world "$ex" || WORLD=1; done
if [ $WORLD = 1 ]; then
  rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o build/libworldgen.rlib $(crate_dir worldgen)/src/lib.rs
  rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name flightlib -L dependency=build --extern fang=build/libfang.rlib -o build/libflightlib.rlib $(crate_dir flightlib)/src/lib.rs
  rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name gamerules_rs -o build/libgamerules_rs.rlib $(crate_dir gamerules_rs)/src/lib.rs
  rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name survival -L dependency=build --extern fang=build/libfang.rlib --extern gamerules_rs=build/libgamerules_rs.rlib -o build/libsurvival.rlib $(crate_dir survival)/src/lib.rs
  rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name worldlib -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib -o build/libworldlib.rlib $(crate_dir worldlib)/src/lib.rs
fi
case " $EXAMPLES " in *" echocheck "*) rustc --edition 2021 -O $FLAGS -A dead_code -D warnings --crate-type rlib --crate-name fangecho -L dependency=build --extern fang=build/libfang.rlib -o build/libfangecho.rlib fangecho/src/lib.rs ;; esac
# the examples do not depend on each other: up to JOBS at a time
JOBS=${JOBS:-4}
build_example() {
  local more=""
  ! uses_world "$1" || more="--extern worldgen=build/libworldgen.rlib --extern worldlib=build/libworldlib.rlib --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib"
  [ "$1" != echocheck ] || more="--extern fangecho=build/libfangecho.rlib"
  rustc --edition 2021 -O $FLAGS -D warnings -L dependency=build --extern fang=build/libfang.rlib $more -o build/$1-rustc $(crate_dir $1)/src/main.rs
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
