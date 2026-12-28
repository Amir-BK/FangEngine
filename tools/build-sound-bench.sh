#!/bin/bash
# Builds the page on which shots are compared by ear, into build/sound-bench/: index.html (tools/sound-bench.html with the mixer, the patches and
# the game's rules in it, as wasm; one file, opened as it is) and the native twin, sound-bench SCENE.txt OUT.wav (tools/sound-bench.rs).
#   --beside FILE.wasm: an earlier build's engine.wasm goes into the page too, as the versions marked `older` in its SETS
#   bash tools/wsl.sh tools/build-sound-bench.sh        then  node tools/check-sound-bench.mjs : the page plays the very samples of the native build
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -e
BESIDE=; [ "$1" = "--beside" ] && BESIDE=$(realpath "${2:?FILE.wasm}")
cd "$(dirname "$0")/.."
. tools/crates.sh
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
O=build/sound-bench
mkdir -p $O
one() { # DIR [rustc arguments]: everything for one machine
  local D=$1; shift
  mkdir -p $D
  local F="--edition 2021 -O -D warnings -L dependency=$D $*"
  lib() { local n=$1 f=$2 x; shift 2; for x in "$@"; do set -- "$@" --extern $x=$D/lib$x.rlib; shift; done; rustc $F -A dead_code --crate-type rlib --crate-name $n -o $D/lib$n.rlib "$@" $f; }
  lib fang fang/src/lib.rs & lib worldgen $(crate_dir worldgen)/src/lib.rs & lib gamerules_rs $(crate_dir gamerules_rs)/src/lib.rs & wait
  lib fangsynth fangsynth/src/lib.rs fang & lib flightlib $(crate_dir flightlib)/src/lib.rs fang & lib survival $(crate_dir survival)/src/lib.rs fang gamerules_rs & wait
  lib fangecho fangecho/src/lib.rs fang & lib worldlib $(crate_dir worldlib)/src/lib.rs fang worldgen flightlib survival; wait
  rustc $F --crate-name sound_bench --extern fang=$D/libfang.rlib --extern fangsynth=$D/libfangsynth.rlib --extern survival=$D/libsurvival.rlib --extern worldlib=$D/libworldlib.rlib -o $D/out tools/sound-bench.rs
}
one $T/native & a=$!
one $T/page --target wasm32-wasip1 -C strip=symbols -C link-arg=--export=text -C link-arg=--export=play -C link-arg=--export=samples & b=$!
wait $a; wait $b
cp $T/native/out $O/sound-bench
# the real places, as rays hear them (tools/sound-places.rs)
D=$T/native; rustc --edition 2021 -O -A dead_code -D warnings -L dependency=$D --extern fang=$D/libfang.rlib --extern fangsynth=$D/libfangsynth.rlib --extern fangecho=$D/libfangecho.rlib --extern worldlib=$D/libworldlib.rlib -o $O/sound-places tools/sound-places.rs
$O/sound-places > $O/places.txt
cp $T/page/out $O/engine.wasm
if [ -f tools/sound-bench.html ]; then
  { sed '/ENGINE_HERE/,$d' tools/sound-bench.html; printf 'const ENGINE = "'; base64 -w0 $O/engine.wasm; printf '";\nconst OLDER = "'; [ -z "$BESIDE" ] || base64 -w0 "$BESIDE"; printf '";\nconst REAL = ['; paste -sd, $O/places.txt; printf '];\n'; sed '1,/PLACES_HERE/d' tools/sound-bench.html; } > $O/index.html
fi
# what tools/check-sound-bench.mjs compares the page with
printf 'seconds 7\nland 0 0 0 1 0\nshot rifle 0.5 800 0.3\nstep 0.1\n' > $O/check1.txt
printf 'seconds 5\nland 0 0 1 0 0\nshot ak 0.5 30 -0.5\nshot ak 0.6 30 -0.5\nshot pistol 1.5 300 0\n' > $O/check2.txt
printf 'seconds 9\nland 0 1 0 0 0\nshot charge 0.2 900 0\nshot shotgun 0.1 40 1\n' > $O/check3.txt
{ printf 'seconds 6\nland 0 0 0 0 1\n'; grep '"id":"room"' $O/places.txt | sed 's/.*"traced":"\(traced[^"]*\)".*/\1/'; printf 'shot rifle 0.3 1.2 0\nnear voice walker_moan 2 1.5 3 16 0.6 1500 2.5 0.15\n'; } > $O/check4.txt
for n in 1 2 3 4; do $O/sound-bench $O/check$n.txt $O/check$n.wav > /dev/null; done
ls -l $O
