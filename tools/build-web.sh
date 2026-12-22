#!/bin/bash
# Builds the browser version of worldvk (wasm32-wasip1, real rustc) on Linux (the WSL distro) into build/web/.
# In it: the page of web/, sounds/, worldvk.wasm, and probe.wasm (tools/web-probe.rs: the host side alone, for check-web-host.mjs).
#   bash tools/wsl.sh tools/build-web.sh        then, on Windows:  node tools/serve-web.mjs  (http://localhost:8790)
# Needs rustup target add wasm32-wasip1. The graphics side is the crate fangweb/src/lib.rs, whose #[no_mangle] vk* functions satisfy
# fangvk's extern block, and web/gpu.mjs. Without the crate the vk* functions are left as imports (module "env") and nothing is drawn.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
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
start lib worldgen examples/worldgen/src/lib.rs
start lib fangsound fangsound/src/lib.rs
finish
start lib flightlib examples/flightlib/src/lib.rs $(ext fang)
start lib survival examples/survival/src/lib.rs $(ext fang)
start lib fangsynth fangsynth/src/lib.rs $(ext fang)
start lib fangvk fangvk/src/lib.rs $(ext fang)
finish
lib worldlib examples/worldlib/src/lib.rs $(ext fang worldgen flightlib survival)

# the program's stack is as a native main thread's
LINK="-C link-arg=--export=fang_frame -C link-arg=-zstack-size=8388608"
if [ -f fangweb/src/lib.rs ]; then
  lib fangweb fangweb/src/lib.rs $(ext fang fangvk)
  # nothing in the program names the crate, so it is forced into the link
  GFX="-Z unstable-options --extern force:fangweb=$T/libfangweb.rlib"
else
  echo "no fangweb/src/lib.rs: the vk* functions are left as imports"
  GFX="-C link-arg=--allow-undefined"
fi
start rustc $F $(ext fang worldgen worldlib flightlib survival fangvk fangsound fangsynth) $LINK $GFX -o $T/worldvk.wasm examples/worldvk/src/main.rs
# the probe calls no vk* function, so it needs neither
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
