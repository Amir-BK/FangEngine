#!/bin/bash
# Opens the FangEngine launcher and settings menu on Linux (WSL), allowing selection of resolution, display mode, VSync, volume, graphics, and game mode.
# Usage: bash tools/play.sh [--gpu] [NAME=value ...]     uses build/worldvk-o3 (BIN=path for another)
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -eo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
GPU=0
envs=(FANG_RIVERS=1 FANG_ROADS=1 FANG_SEA=1) # Survival's island with rolling land, lakes, rivers, its own roads and a sea to swim and sail in; FANG_SEA=0, FANG_ROADS=0, FANG_RIVERS=0 after it: without
while [ $# -gt 0 ]; do
  case $1 in
    --gpu) GPU=1 ;;
    *=*) envs+=("$1") ;;
    *) echo "usage: play.sh [--gpu] [NAME=value ...]" >&2; exit 2 ;;
  esac
  shift
done
if [ $GPU = 1 ]; then
  ICD=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json
  [ -f "$ICD" ] || { echo "error: the dzn driver is not installed ($ICD)" >&2; exit 1; }
  envs+=("VK_ICD_FILENAMES=$ICD" "LD_LIBRARY_PATH=/usr/lib/wsl/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}")
fi
BIN=${BIN:-$P/build/worldvk-o3}
[ -x "$BIN" ] || { echo "error: $BIN not found; build it with tools/build-vk.sh -O3" >&2; exit 1; }
exec env "${envs[@]}" "$BIN" --launcher
