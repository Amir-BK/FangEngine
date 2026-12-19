#!/bin/bash
# Stand-in build with real rustc, for checking the code without the Rattle compiler.
# Run on Linux from anywhere; writes build/asteroids-rustc and build/demo-rustc.
set -e
cd "$(dirname "$0")/.."
mkdir -p build
rustc --edition 2021 -O -A dead_code --crate-type rlib --crate-name fang -o build/libfang.rlib fang/src/lib.rs
for ex in asteroids demo; do
  rustc --edition 2021 -O --extern fang=build/libfang.rlib -o build/$ex-rustc examples/$ex/src/main.rs
done
