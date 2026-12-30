#!/bin/bash
# Checks the river network port (world/worldgen/src/rivers*.rs) against the original JavaScript, bit for bit (tools/golden/rivers.mjs),
# through the rustc build of world/rivercheck. The original is read from D:/Repositories/ZombieGame/public (ZOMBIEGAME_PUBLIC moves it).
# Usage (Git Bash):
#   bash tools/check-rivers.sh             build, then compare 4 seeds (about 20 s)
#   bash tools/check-rivers.sh --quick     build, then compare a small area of the 4 seeds
#   bash tools/check-rivers.sh --time      build, then print what the network costs
#   bash tools/check-rivers.sh --fit       build, then print how our ground stands against the network's water levels
#   bash tools/check-rivers.sh --map       build, then draw build/shots/rivers-map.png (seed: RIVERS_SEED, default dead-signal)
[ "$1" = "--help" ] && { sed -n '2,9p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
L=$W
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); L="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
bash tools/wsl.sh "EXAMPLES=rivercheck worldcheck" tools/build-rustc.sh
RUN=(wsl -d "${RATTLE_DISTRO:-rattle}" -u root -- "$L/build/rivercheck-rustc")
command -v wsl >/dev/null 2>&1 || RUN=("$L/build/rivercheck-rustc")
case "${1:-}" in
  --time) "${RUN[@]}" time "${RIVERS_SEED:-dead-signal}" ;;
  --fit) "${RUN[@]}" fit "${RIVERS_SEED:-dead-signal}" ;;
  --map) mkdir -p build/shots; "${RUN[@]}" map "${RIVERS_SEED:-dead-signal}" "$L/build/shots/rivers-map.png" ;;
  ""|--quick)
    mkdir -p build/golden
    # the original gets our street plans: they are not its own (tools/golden/streets.mjs)
    "${RUN[@]/rivercheck-rustc/worldcheck-rustc}" streets 12 dead-signal ashfall mirelands cinder-fork p22 p100 p249 p375 p347 p393 > build/golden/streets-rivers.txt
    node "$W/tools/golden/rivers.mjs" --root "${ZOMBIEGAME_PUBLIC:-D:/Repositories/ZombieGame/public}" ${1:-} --streets build/golden/streets-rivers.txt -- "${RUN[@]}" dump ;;
  *) echo "usage: $0 [--quick | --time | --fit | --map]" >&2; exit 2 ;;
esac
