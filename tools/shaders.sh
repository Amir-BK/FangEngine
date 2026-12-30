#!/bin/bash
# Compiles fangvk/shaders/*.{vert,frag,comp} to SPIR-V with glslangValidator (Vulkan 1.0 target) and writes the words as Rust arrays
# to fangvk/src/spv.rs, which is committed so that a normal build does not need glslang. Run on Linux (WSL):
# HLSL sources are NAME.STAGE.hlsl (glslang's HLSL front end, entry point main). Both give NAME_STAGE, so having both is an error.
#   bash tools/shaders.sh            (needs: apt-get install glslang-tools)
#   bash tools/shaders.sh --check    only says whether spv.rs is what this script made of the shaders as they are now; the game's builds ask that first
# The line with the two sums at the head of spv.rs is there for git as well: branches that both changed a shader now conflict in it. Without it git
# joined their words without a conflict, and wrongly. Do not mend spv.rs by hand after such a merge: run this script, then tools/shaders-web.sh.
# Every sum and product is marked NoContraction. A driver may compile a shader a second time while the program runs (NVIDIA's does, a few
# seconds in) and then fuse them differently, which moves a few pixels by a shade: the same frame of a replay was not the same picture.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
SPV=$P/fangvk/src/spv.rs
HEAD=4  # lines of spv.rs before the arrays
sum() { tr -d '\r' | sha256sum | cut -c1-16; }
shopt -s nullglob
LC_ALL=C  # (the order of the files must not depend on the machine's language)
HLSL=("$P"/fangvk/shaders/*.{vert,frag}.hlsl)
SOURCES=$(cat "$P"/fangvk/shaders/*.{vert,frag,comp,glsl,hlsl} "$P/tools/shaders.sh" | sum)
shopt -u nullglob
if [ "${1:-}" = "--check" ]; then
  grep -qxF "// sources: $SOURCES, words: $(tail -n +$((HEAD + 1)) "$SPV" | sum)" "$SPV" && { echo "shaders: up to date"; exit 0; }
  echo "shaders: fangvk/src/spv.rs is not what the shaders as they are now give (one was changed, or git merged the file): run bash tools/wsl.sh tools/shaders.sh" >&2
  exit 1
fi
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
OUT=$T/words  # the arrays; spv.rs is only written when all of them are there
# HLSL sources (*.STAGE.hlsl)
for h in "${HLSL[@]}"; do
  [ ! -e "${h%.hlsl}" ] || { echo "shaders.sh: both ${h%.hlsl} and $h exist and would give the same array; keep one or rename one" >&2; exit 1; }
done
fixed() {  # the SPIR-V file $1: OpDecorate ... NoContraction for the result of every floating point sum, product, dot and matrix product
  python3 - "$1" <<'PY'
import struct, sys
path = sys.argv[1]
data = open(path, "rb").read()
v = list(struct.unpack("<%dI" % (len(data) // 4), data))
SUMS = {127, 129, 131, 133, 136, 141, 142, 143, 144, 145, 146, 148}  # OpFNegate FAdd FSub FMul FDiv FMod, *Times*, OpDot
assert v[0] == 0x07230203, "not SPIR-V"
at, i, ids, have = 0, 5, [], set()
while i < len(v):
    op, n = v[i] & 0xFFFF, v[i] >> 16
    if not at and (op in (71, 72) or 19 <= op <= 33):  # the first decoration, or else the first type
        at = i
    if op == 71 and v[i + 2] == 42:
        have.add(v[i + 1])
    if op in SUMS:
        ids.append(v[i + 2])
    i += n
assert at and i == len(v), "not a whole module"
marks = [w for d in ids if d not in have for w in (3 << 16 | 71, d, 42)]
v[at:at] = marks
open(path, "wb").write(struct.pack("<%dI" % len(v), *v))
PY
}
# the array of one shader: its name and its SPIR-V file
array() {
  echo ""
  echo "pub static $1: [u32; $(( $(stat -c %s "$2") / 4 ))] = ["
  od -An -v -tx4 -w16 "$2" | sed -E 's/ ([0-9a-f]{8})/0x\1, /g; s/^/    /; s/ +$//'
  echo "];"
}
# compiles the shader $2 (see the list below) and writes its array to $T/$1.rs
one() {
  IFS=: read -r f def name <<< "$2"
  flags=()
  for d in ${def//,/ }; do flags+=("-D$d=1"); done
  { glslangValidator -V --target-env vulkan1.0 -I"$P/fangvk/shaders" "${flags[@]}" -o "$T/$1.spv" "$P/fangvk/shaders/$f" && fixed "$T/$1.spv"; } > "$T/$1.log" 2>&1 || { cat "$T/$1.log" >> "$T/failed"; return; }
  array "${name:-$(echo "$f" | tr 'a-z.' 'A-Z_')}" "$T/$1.spv" > "$T/$1.rs"
}
n=100
# name[:DEFINE[,DEFINE][:NAME]]: a shader, optionally compiled with #defines under a name of its own (the variants of the richer look;
# LK_TIME: with the light of the time of day)
for e in world.vert world.frag sky.vert sky.frag hud.vert hud.frag horde.vert far.frag tree.vert plant.vert plant.vert:LK_TIME:TIME_PLANT_VERT plant.vert:FAR:PLANT_FAR_VERT plant.vert:FAR,LK_TIME:TIME_PLANT_FAR_VERT road.frag birds.comp birds.vert birds.frag birds.frag:LOOK:LOOK_BIRDS_FRAG \
  look.frag shadow.vert shadow.vert:HORDE:SHADOW_HORDE_VERT world.vert:LOOK:LOOK_WORLD_VERT horde.vert:LOOK:LOOK_HORDE_VERT \
  tree.vert:LOOK:LOOK_TREE_VERT sky.frag:LOOK:LOOK_SKY_FRAG far.frag:LOOK:LOOK_FAR_FRAG \
  post_depth.frag post_depth.frag:MS:POST_DEPTH_MS_FRAG post_ao.frag post_blur.frag post_bright.frag post_bloom.frag post_compose.frag post_gi.frag post_blur.frag:GI:POST_GI_BLUR_FRAG post_easu.frag post_rcas.frag \
  look.frag:ROAD:LOOK_ROAD_FRAG look.frag:ROAD,LK_TIME:TIME_ROAD_FRAG look.frag:LK_TIME:TIME_FRAG look.frag:THINGS:LOOK_THING_FRAG look.frag:LK_TIME,THINGS:TIME_THING_FRAG look.frag:LK_TIME,LEAVES:TIME_LEAVES_FRAG look.frag:LK_TIME,THINGS,PLANTS:TIME_PLANTS_FRAG look.frag:SAMPLE_MASK:LOOK_MASK_FRAG look.frag:LK_TIME,SAMPLE_MASK:TIME_MASK_FRAG sky.frag:LOOK,LK_TIME:TIME_SKY_FRAG far.frag:LOOK,LK_TIME:TIME_FAR_FRAG \
  text.vert text.frag picture.vert picture.frag people.vert:LOOK:PEOPLE_VERT people.vert:SHADOW:PEOPLE_SHADOW_VERT grove.vert grove.vert:SHADOW:GROVE_SHADOW_VERT \
  puff.vert puff.frag puff.vert:LK_TIME:TIME_PUFF_VERT puff.frag:LK_TIME:TIME_PUFF_FRAG \
  cloud.frag cloud.frag:SINGLE_SAMPLE:CLOUD1_FRAG cloud.frag:LOW:CLOUD_LOW_FRAG \
  cloud.frag:LOOK:LOOK_CLOUD_FRAG cloud.frag:LOOK,SINGLE_SAMPLE:LOOK_CLOUD1_FRAG cloud.frag:LOOK,LOW:LOOK_CLOUD_LOW_FRAG cloud.frag:SHADOW:CLOUD_SHADOW_FRAG \
  water.vert water.frag water.frag:THROUGH:WATER_THROUGH_FRAG water.frag:LK_TIME:TIME_WATER_FRAG water.frag:THROUGH,LK_TIME:TIME_WATER_THROUGH_FRAG \
  glass.frag glass.frag:LK_TIME:TIME_GLASS_FRAG \
  cloud.frag:LOOK,LK_TIME:TIME_CLOUD_FRAG cloud.frag:LOOK,LK_TIME,SINGLE_SAMPLE:TIME_CLOUD1_FRAG cloud.frag:LOOK,LK_TIME,LOW:TIME_CLOUD_LOW_FRAG; do
  n=$((n + 1))
  one "$n" "$e" &
  while [ "$(jobs -rp | wc -l)" -ge 8 ]; do wait -n || true; done
done
wait
if [ -e "$T/failed" ]; then cat "$T/failed" >&2; echo "shaders.sh: nothing written" >&2; exit 1; fi
# the same for HLSL: the file name without .hlsl names the array, the stage is its last part, the entry point is main
for h in "${HLSL[@]}"; do
  f=$(basename "$h" .hlsl)
  glslangValidator -D -V --target-env vulkan1.0 -S "${f##*.}" -e main -o "$T/$f.spv" "$h" > "$T/log" || { cat "$T/log" >&2; exit 1; }
  fixed "$T/$f.spv"
  name=$(echo "$f" | tr 'a-z.' 'A-Z_')
  n=$((n + 1))
  array "$name" "$T/$f.spv" > "$T/$n.rs"
done
cat "$T"/1??.rs > "$OUT"
{
  echo "// fangvk::spv - SPIR-V for the shaders in fangvk/shaders, as 32-bit words."
  echo "// GENERATED by tools/shaders.sh from those sources: do not edit by hand, edit the GLSL and run the script."
  echo "// sources: $SOURCES, words: $(sum < "$OUT")"
  echo "#![allow(dead_code)]"
  cat "$OUT"
} > "$SPV"
echo "wrote $SPV"
