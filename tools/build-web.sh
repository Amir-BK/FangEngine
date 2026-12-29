#!/bin/bash
# Builds the browser version of worldvk (wasm32-wasip1, real rustc) on Linux (the WSL distro) into build/web/.
# In it: the page of web/, sounds/, worldvk.wasm, and probe.wasm (tools/web-probe.rs: the host side alone, for check-web-host.mjs).
#   bash tools/wsl.sh tools/build-web.sh        then, on Windows:  node tools/serve-web.mjs  (http://localhost:8790)
# Needs rustup target add wasm32-wasip1. The graphics are fangvk's vkweb.rs with web/gpu.mjs, the shaders web/shaders.mjs: after a change
# to a shader run tools/shaders-web.sh too (this says so if it is due).
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
. tools/crates.sh
bash tools/shaders-web.sh --check
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
F="--edition 2021 -O --target wasm32-wasip1 -D warnings -L dependency=$T"
lib() { # NAME source [rustc arguments]
  local name=$1 src=$2; shift 2
  rustc $F -A dead_code --crate-type rlib --crate-name $name -o $T/lib$name.rlib "$@" $src
}
ext() { # --extern for each name
  for n in "$@"; do printf -- '--extern %s=%s ' $n $T/lib$n.rlib; done
}
PIDS=()
start() { "$@" & PIDS+=($!); }
finish() {
  local p failed=0
  for p in "${PIDS[@]}"; do wait "$p" || failed=1; done
  PIDS=()
  [ $failed = 0 ] || exit 1
}
start lib fang fang/src/lib.rs
start lib worldgen $(crate_dir worldgen)/src/lib.rs
start lib fangsound fangsound/src/lib.rs
start lib fangnet fangnet/src/lib.rs
start lib wire_rs $(crate_dir wire_rs)/src/lib.rs
start lib gamerules_rs $(crate_dir gamerules_rs)/src/lib.rs
finish
start lib flightlib $(crate_dir flightlib)/src/lib.rs $(ext fang)
start lib survival $(crate_dir survival)/src/lib.rs $(ext fang gamerules_rs)
start lib fangsynth fangsynth/src/lib.rs $(ext fang)
start lib fangecho fangecho/src/lib.rs $(ext fang)
start lib fangvk fangvk/src/lib.rs $(ext fang)
finish
lib worldlib $(crate_dir worldlib)/src/lib.rs $(ext fang worldgen flightlib survival)
lib netplay $(crate_dir netplay)/src/lib.rs $(ext worldlib survival wire_rs fangnet)

# the program's stack is as a native main thread's
LINK="-C link-arg=--export=fang_frame -C link-arg=-zstack-size=8388608"
start rustc $F $(ext fang worldgen worldlib flightlib survival fangvk fangsound fangsynth fangecho netplay) $LINK -o $T/worldvk.wasm $(crate_dir worldvk)/src/main.rs
start rustc $F $(ext fang fangvk fangsound) $LINK -o $T/probe.wasm --crate-name web_probe tools/web-probe.rs
finish

O=build/web
rm -rf $O
mkdir -p $O/sounds
cp web/* $O/
cp sounds/* $O/sounds/
# what the page puts in the program's file system
(cd $O && { printf '['; ls sounds/* | sed 's/.*/"&"/' | paste -sd, - | tr -d '\n'; printf ']\n'; } > files.json)
cp $T/worldvk.wasm $T/probe.wasm $O/
ls -l $O/worldvk.wasm
