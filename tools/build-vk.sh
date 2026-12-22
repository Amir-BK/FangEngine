#!/bin/bash
# Builds the Vulkan example (fangvk and examples/worldvk, or rattlib's examples/rollervk) with the Rattle compiler, on x86-64 Linux (WSL). Links libvulkan and libxcb.
# Usage: bash tools/build-vk.sh [-O3]        writes build/worldvk (build/worldvk-o3 with -O3)
#   TARGET       the binary to build: worldvk (default), rollervk, picturesvk, vkcheck (the struct layout check, see tools/check-vk-layout.sh)
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   RATTLE       the compiler (default: the bootstrap's build/rattle, else its stage-2 compiler)
#   FANG_CACHE   where the compiled standard library is kept between runs (default /root/.cache/fang)
# Foreign code (libvulkan) cannot be linked by `rattle build`, so this follows the official steps by hand: every crate is
# compiled to an object, `rattle imports` writes an ELF object that names the foreign functions, the system C compiler links
# that with -lvulkan into an "image", and `rattle link` joins the Rattle program to the image. The standard library is
# compiled once per compiler and mode and cached (a rebuild then takes a few seconds). These builds check no proofs.
set -eo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
[ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
[ -x "$RATTLE" ] || { echo "error: no Rattle compiler found; run tools/bootstrap-rattle.sh" >&2; exit 1; }
TARGET=${TARGET:-worldvk}
OPT=""
SUFFIX=""
for a in "$@"; do
  case $a in -O3) OPT=-O3; SUFFIX=-o3 ;; *) echo "usage: build-vk.sh [-O3]" >&2; exit 2 ;; esac
done
MODE=dev; [ -n "$OPT" ] && MODE=o3
STD=${FANG_CACHE:-/root/.cache/fang}/std-$MODE
START=$(date +%s)

# The crates, in an order where each comes after those it depends on.
root_fang=fang/src/lib.rs;                 deps_fang=""
root_worldgen=examples/worldgen/src/lib.rs; deps_worldgen=""
root_flightlib=examples/flightlib/src/lib.rs; deps_flightlib="fang"
root_worldlib=examples/worldlib/src/lib.rs; deps_worldlib="fang worldgen flightlib"
root_fangvk=fangvk/src/lib.rs;             deps_fangvk="fang"
root_worldvk=examples/worldvk/src/main.rs; deps_worldvk="fang worldgen flightlib worldlib fangvk"
root_vkcheck=build/vkcheck-src/main.rs;        deps_vkcheck="fang fangvk"
root_rattlib=rattlib/src/lib.rs;           deps_rattlib="fang"
root_fangsound=fangsound/src/lib.rs;       deps_fangsound=""
root_rattlib_vk=rattlib-vk/src/lib.rs;     deps_rattlib_vk="fang fangvk fangsound rattlib"
root_rollerlib=examples/rollerlib/src/lib.rs; deps_rollerlib="fang rattlib"
root_rollervk=examples/rollervk/src/main.rs; deps_rollervk="fang fangvk fangsound rattlib rattlib_vk rollerlib"
root_pictureslib=examples/pictureslib/src/lib.rs; deps_pictureslib="fang rattlib"
root_picturesvk=examples/picturesvk/src/main.rs; deps_picturesvk="fang fangvk fangsound rattlib rattlib_vk pictureslib"
ALL="fang worldgen flightlib worldlib fangvk"
case $TARGET in
  worldvk) CRATES="$ALL worldvk" ;;
  vkcheck) CRATES="fang fangvk vkcheck" ;;
  rollervk) CRATES="fang fangvk fangsound rattlib rattlib_vk rollerlib rollervk" ;;
  picturesvk) CRATES="fang fangvk fangsound rattlib rattlib_vk pictureslib picturesvk" ;;
  *) echo "error: unknown TARGET $TARGET" >&2; exit 2 ;;
esac

# Compile from a copy on the Linux filesystem, which is much faster than a Windows mount under WSL.
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cp -r "$P/fang" "$P/fangvk" "$P/fangsound" "$P/rattlib" "$P/rattlib-vk" "$P/examples" "$W/"
mkdir -p "$P/build"
[ "$TARGET" != vkcheck ] || { mkdir -p "$W/build/vkcheck-src"; cp "$P/build/vkcheck-src/main.rs" "$W/build/vkcheck-src/"; }

cd "$REPO/rattle"
source bootstrap/steps.sh
set +u

# The standard library, once per compiler and mode.
stamp="$(stat -c '%Y %s' "$RATTLE") $MODE $(git -C "$REPO" rev-parse HEAD 2> /dev/null || true)"
if [ "$(cat "$STD/stamp" 2> /dev/null || true)" != "$stamp" ]; then
  echo "compiling the standard library ($MODE), cached in $STD"
  rm -rf "$STD" && mkdir -p "$STD"
  compile "$RATTLE" "$STD" library/std bodies > /dev/null
  for crate in $(crates library/std); do
    optimize_crate "$RATTLE" "$STD" "$crate" $OPT
  done
  echo "$stamp" > "$STD/stamp"
fi
STD_NAMES=$(for crate in $(crates library/std); do name "$crate"; done)

closure() { # NAME: the crates NAME depends on, dependencies first, then NAME
  local d deps=deps_$1
  for d in ${!deps}; do closure "$d"; done
  echo "$1"
}
unique() { awk '!seen[$0]++'; }

# Interfaces first (each crate waits for those of its dependencies), then the code of all of them at once.
jobs=()
wait_all() {
  local j failed=0
  for j in "${jobs[@]}"; do wait "$j" || failed=1; done
  jobs=()
  [ $failed = 0 ] || { echo "error: a compiler step failed" >&2; exit 1; }
}
for c in $CRATES; do
  root=root_$c; deps=deps_$c
  opts=(--interface "$STD/core.interface" --codegen-interface "$STD/core.codegen-interface"
        --interface "$STD/std.interface" --codegen-interface "$STD/std.codegen-interface")
  for d in ${!deps}; do opts+=(--interface "$W/$d.interface" --codegen-interface "$W/$d.codegen-interface"); done
  src=$W/${!root}
  step "$RATTLE" "$W" "$c" interface "${opts[@]}" "$src" &
  pid=$!
  step "$RATTLE" "$W" "$c" codegen-interface "${opts[@]}" "$src" || { echo "error: codegen-interface of $c failed" >&2; exit 1; }
  wait $pid || { echo "error: interface of $c failed" >&2; exit 1; }
  step "$RATTLE" "$W" "$c" bodies "${opts[@]}" "$src" &
  jobs+=($!)
done
wait_all
for c in $CRATES; do
  inputs=()
  for n in $STD_NAMES; do inputs+=("$STD/$n.bodies"); done
  for d in $(closure "$c" | sed '$d' | unique); do inputs+=("$W/$d.bodies"); done
  step "$RATTLE" "$W" "$c" object $OPT "$W/$c.bodies" "${inputs[@]}" &
  jobs+=($!)
done
wait_all

objects=()
for n in $STD_NAMES; do objects+=("$STD/$n.object"); done
for d in $(closure "$TARGET" | unique); do objects+=("$W/$d.object"); done
step "$RATTLE" "$W" "$TARGET" imports "${objects[@]}"
cc "$W/$TARGET.imports" -pthread -l:libvulkan.so.1 -l:libxcb.so.1 -o "$W/image"
step "$RATTLE" "$W" "$TARGET" link --unproved --image "$W/image" "${objects[@]}"
OUT=$P/build/$TARGET$SUFFIX
cp "$W/$TARGET.link" "$OUT.new" && chmod +x "$OUT.new" && mv -f "$OUT.new" "$OUT"
ls -l "$OUT"
echo "built in $(($(date +%s) - START)) s"
