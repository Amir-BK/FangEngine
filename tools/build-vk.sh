#!/bin/bash
# Builds the Vulkan example (fangvk and world/worldvk, or rattlib's examples/rollervk) with the Rattle compiler, on x86-64 Linux (WSL). Links libvulkan and libxcb.
# Usage: bash tools/build-vk.sh [-O3]        writes build/worldvk (build/worldvk-o3 with -O3)
#   TARGET       the binary to build: worldvk (default), rollervk, picturesvk, starlanevk, vkcheck (the struct layout check, see tools/check-vk-layout.sh)
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   RATTLE       the compiler (default: the bootstrap's build/rattle, else its stage-2 compiler)
#   FANG_CACHE   where the compiled standard library is kept between runs (default /root/.cache/fang)
# The cache is shared by all checkouts: one directory per compiler and mode (std-MODE-KEY), made under a temporary name and renamed
# when complete, and never changed or removed afterwards. Only the run that fills it holds a lock (/tmp/fang-std-*.lock).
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
CACHE=${FANG_CACHE:-/root/.cache/fang}
START=$(date +%s)

# The crates, in an order where each comes after those it depends on.
root_fang=fang/src/lib.rs;                 deps_fang=""
root_worldgen=examples/worldgen/src/lib.rs; deps_worldgen=""
root_flightlib=examples/flightlib/src/lib.rs; deps_flightlib="fang"
root_gamerules_rs=examples/gamerules_rs/src/lib.rs; deps_gamerules_rs=""
root_survival=examples/survival/src/lib.rs; deps_survival="fang gamerules_rs"
root_worldlib=examples/worldlib/src/lib.rs; deps_worldlib="fang worldgen flightlib survival"
root_fangvk=fangvk/src/lib.rs;             deps_fangvk="fang"
root_worldvk=examples/worldvk/src/main.rs; deps_worldvk="fang worldgen flightlib survival worldlib fangvk fangsound fangsynth fangecho netplay"
root_vkcheck=build/vkcheck-src/main.rs;        deps_vkcheck="fang fangvk"
root_rattlib=rattlib/src/lib.rs;           deps_rattlib="fang"
root_fangsound=fangsound/src/lib.rs;       deps_fangsound=""
root_fangsynth=fangsynth/src/lib.rs;       deps_fangsynth="fang"
root_fangecho=fangecho/src/lib.rs;         deps_fangecho="fang"
root_fangnet=fangnet/src/lib.rs;           deps_fangnet=""
root_wire_rs=examples/wire_rs/src/lib.rs;  deps_wire_rs=""
root_netplay=examples/netplay/src/lib.rs;  deps_netplay="worldlib survival wire_rs fangnet"
root_rattlib_vk=rattlib-vk/src/lib.rs;     deps_rattlib_vk="fang fangvk fangsound rattlib"
root_rollerlib=examples/rollerlib/src/lib.rs; deps_rollerlib="fang rattlib"
root_rollervk=examples/rollervk/src/main.rs; deps_rollervk="fang fangvk fangsound rattlib rattlib_vk rollerlib"
root_pictureslib=examples/pictureslib/src/lib.rs; deps_pictureslib="fang rattlib"
root_picturesvk=examples/picturesvk/src/main.rs; deps_picturesvk="fang fangvk fangsound rattlib rattlib_vk pictureslib"
root_starlanelib=examples/starlanelib/src/lib.rs; deps_starlanelib="fang rattlib"
root_starlanevk=examples/starlanevk/src/main.rs; deps_starlanevk="fang fangvk fangsound rattlib rattlib_vk starlanelib"
ALL="fang worldgen flightlib gamerules_rs survival worldlib fangvk"
case $TARGET in
  worldvk) CRATES="$ALL fangsound fangsynth fangecho fangnet wire_rs netplay worldvk" ;;
  vkcheck) CRATES="fang fangvk vkcheck" ;;
  rollervk) CRATES="fang fangvk fangsound rattlib rattlib_vk rollerlib rollervk" ;;
  picturesvk) CRATES="fang fangvk fangsound rattlib rattlib_vk pictureslib picturesvk" ;;
  starlanevk) CRATES="fang fangvk fangsound rattlib rattlib_vk starlanelib starlanevk" ;;
  *) echo "error: unknown TARGET $TARGET" >&2; exit 2 ;;
esac

bash "$P/tools/shaders.sh" --check > /dev/null  # (says what to run if spv.rs is not made from the shaders)
# Compile from a copy on the Linux filesystem, which is much faster than a Windows mount under WSL.
W=$(mktemp -d)
NEW=""   # the standard library being compiled, until it is renamed into the cache
trap 'rm -rf "$W" ${NEW:+"$NEW"}' EXIT
cp -r "$P/fang" "$P/fangvk" "$P/fangsound" "$P/fangsynth" "$P/fangecho" "$P/fangnet" "$P/rattlib" "$P/rattlib-vk" "$W/"
. "$P/tools/crates.sh"
copy_crates "$W/examples"   # and those of world/
mkdir -p "$P/build"
[ "$TARGET" != vkcheck ] || { mkdir -p "$W/build/vkcheck-src"; cp "$P/build/vkcheck-src/main.rs" "$W/build/vkcheck-src/"; }

cd "$REPO/rattle"
source bootstrap/steps.sh
set +u

# The standard library, once per compiler and mode. A directory in the cache is complete and is never touched again (a new
# compiler gets a new name), so reading it needs no lock.
stamp="$(stat -c '%Y %s' "$RATTLE") $MODE $(git -C "$REPO" rev-parse HEAD 2> /dev/null || true)"
STD=$CACHE/std-$MODE-$(printf %s "$stamp" | sha1sum | cut -c1-12)
if [ ! -f "$STD/stamp" ]; then
  exec 8> "/tmp/fang-std-$(printf %s "$STD" | sha1sum | cut -c1-12).lock"
  flock -n 8 || { echo "waiting for another run that is compiling the standard library ($MODE)"; flock -w 1800 8 || { echo "error: the standard library lock is still held after 30 min" >&2; exit 1; }; }
  if [ ! -f "$STD/stamp" ]; then
    echo "compiling the standard library ($MODE), cached in $STD"
    mkdir -p "$CACHE"
    NEW=$(mktemp -d "$STD.tmp.XXXXXX")
    compile "$RATTLE" "$NEW" library/std bodies > /dev/null
    for crate in $(crates library/std); do
      optimize_crate "$RATTLE" "$NEW" "$crate" $OPT
    done
    echo "$stamp" > "$NEW/stamp"
    mv -T "$NEW" "$STD"
    NEW=""
  fi
  exec 8>&-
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
