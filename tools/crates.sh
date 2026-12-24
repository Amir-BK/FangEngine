#!/bin/bash
# Where the crates are: sourced by the other scripts, it finds a crate by name in world/ (the game) or examples/ (small programs for the engine).
#   . tools/crates.sh        then:
#   crate_dir NAME           world/NAME if there is one, else examples/NAME (relative to the checkout)
#   copy_crates DEST         copies the crates of both folders side by side into DEST. The builds with the Rattle compiler and the proofs
#                            work from such a copy, called examples/ whatever folder a crate came from: that is why they say examples/worldlib
#   uses_world NAME          true if the program uses a crate of the world
CRATES_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

crate_dir() { if [ -d "$CRATES_ROOT/world/$1" ]; then echo "world/$1"; else echo "examples/$1"; fi; }

copy_crates() {
  local d
  mkdir -p "$1"
  for d in examples world; do [ ! -d "$CRATES_ROOT/$d" ] || cp -r "$CRATES_ROOT/$d/." "$1/"; done
}

uses_world() { grep -rqE --include='*.rs' '\b(worldgen|worldlib|flightlib|survival)::' "$CRATES_ROOT/$(crate_dir "$1")/src"; }
