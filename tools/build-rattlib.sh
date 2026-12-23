#!/bin/bash
# Builds rattlib and its programs with rustc: build/<name>-rustc for each, on Linux (from Git Bash: bash tools/wsl.sh tools/build-rattlib.sh).
#   EXAMPLES  which to build (default: all the games and rattlibcheck); any examples/NAME with a src/main.rs that uses rattlib.
#             rollervk (or any NAME whose main.rs says rattlib_vk) is linked with fangvk, fangsound and libvulkan.
#   JOBS      how many to compile at the same time (default 4)
# An example can use a library of its own in examples/NAMElib/src/lib.rs (as roller and rollervk use examples/rollerlib).
[ "$1" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
mkdir -p build
EXAMPLES=${EXAMPLES:-"bricks roller rattlibcheck pictures skyhop starlane gallery invaders jumper snake"}
F="--edition 2021 -O -D warnings -L dependency=build"
for ex in $EXAMPLES; do
  [ -f "examples/$ex/src/main.rs" ] || { echo "error: no examples/$ex/src/main.rs" >&2; exit 1; }
done
rustc $F -A dead_code --crate-type rlib --crate-name fang -o build/libfang.rlib fang/src/lib.rs
rustc $F -A dead_code --crate-type rlib --crate-name rattlib --extern fang=build/libfang.rlib -o build/librattlib.rlib rattlib/src/lib.rs
# the libraries of the examples that have one (a program NAMEvk shares NAMElib with NAME)
LIBS=""
for ex in $EXAMPLES; do
  lib=${ex%vk}lib
  case " $LIBS " in *" $lib "*) continue ;; esac
  [ -f "examples/$lib/src/lib.rs" ] || continue
  rustc $F -A dead_code --crate-type rlib --crate-name $lib --extern fang=build/libfang.rlib --extern rattlib=build/librattlib.rlib -o build/lib$lib.rlib examples/$lib/src/lib.rs
  LIBS="$LIBS $lib"
done
uses_vk() { grep -q 'rattlib_vk' "examples/$1/src/main.rs"; }
for ex in $EXAMPLES; do
  if uses_vk "$ex"; then
    rustc $F -A dead_code --crate-type rlib --crate-name fangvk --extern fang=build/libfang.rlib -o build/libfangvk.rlib fangvk/src/lib.rs
    rustc $F -A dead_code --crate-type rlib --crate-name fangsound -o build/libfangsound.rlib fangsound/src/lib.rs
    rustc $F -A dead_code --crate-type rlib --crate-name rattlib_vk --extern fang=build/libfang.rlib --extern fangvk=build/libfangvk.rlib --extern fangsound=build/libfangsound.rlib --extern rattlib=build/librattlib.rlib -o build/librattlib_vk.rlib rattlib-vk/src/lib.rs
    break
  fi
done
build_example() {
  local ex=$1 more=""
  local lib=${ex%vk}lib
  [ -f "build/lib$lib.rlib" ] && [ -f "examples/$lib/src/lib.rs" ] && more="--extern $lib=build/lib$lib.rlib"
  if uses_vk "$ex"; then
    # the program is linked to the loader by hand, as for worldvk (tools/build-vk-rustc.sh)
    more="$more --extern fangvk=build/libfangvk.rlib --extern rattlib_vk=build/librattlib_vk.rlib -C link-arg=-l:libvulkan.so.1 -C link-arg=-l:libxcb.so.1"
  fi
  rustc $F --extern fang=build/libfang.rlib --extern rattlib=build/librattlib.rlib $more -o build/$ex-rustc.new examples/$ex/src/main.rs
  mv -f build/$ex-rustc.new build/$ex-rustc  # the old file may be running
  echo "$STAMP" > build/$ex-rustc.build  # what a session says it was recorded with (fang::reports)
}
JOBS=${JOBS:-4}
STAMP=$(bash tools/build-stamp.sh)
PIDS=()
for ex in $EXAMPLES; do
  while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n || true; done
  build_example "$ex" &
  PIDS+=($!)
done
status=0
for p in "${PIDS[@]}"; do wait "$p" || status=1; done   # a failed example fails the script, after the others have finished
[ $status = 0 ] && for ex in $EXAMPLES; do echo "built build/$ex-rustc"; done
exit $status
