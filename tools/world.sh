#!/bin/bash
# Opens the full FangWorld sandbox in a window on Linux/WSL, on the real GPU, with everything on:
# the richer look, clouds, cars, walk-in houses, mountains, far terrain, distant trees/houses/roads, and bird flocks.
# Run it inside the WSL distro, from anywhere:
#   wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/world.sh [NAME=value ...]
cd "$(dirname "$0")/.."
exec bash tools/run-worldvk.sh --gpu --window FANG_VK_LOOK=1 FANG_VK_CLOUDS=1 FANG_CARS=1 FANG_HOUSES=1 FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_BIRDS=2048 "$@"
