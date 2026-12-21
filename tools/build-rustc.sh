#!/bin/bash
# Stand-in build with real rustc, for checking the code without the Rattle compiler.
# Run on Linux from anywhere; writes build/<example>-rustc (and libfang/libworldgen/libworldlib/libflightlib rlibs).
#   EXAMPLES  which examples to build (default: all of them)
set -e
cd "$(dirname "$0")/.."
mkdir -p build
EXAMPLES=${EXAMPLES:-"asteroids demo world worldcheck worldbench radiance flightcheck flightview aircheck reliefcheck carcheck"}
# -D warnings: the code must build with no warnings (dead code is allowed in the libraries, whose API is wider than any one example)
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fang -o build/libfang.rlib fang/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o build/libworldgen.rlib examples/worldgen/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name flightlib -L dependency=build --extern fang=build/libfang.rlib -o build/libflightlib.rlib examples/flightlib/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name worldlib -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern flightlib=build/libflightlib.rlib -o build/libworldlib.rlib examples/worldlib/src/lib.rs
for ex in $EXAMPLES; do
  rustc --edition 2021 -O -D warnings -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern worldlib=build/libworldlib.rlib --extern flightlib=build/libflightlib.rlib -o build/$ex-rustc examples/$ex/src/main.rs
done
