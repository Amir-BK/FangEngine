#!/bin/bash
# Opens the flight demo in a window with everything on: the mountain layer, the far terrain, the distant trees and houses, on the real GPU,
# starting on foot beside the An-2 on its apron (F boards it). Run it inside the WSL distro, from anywhere:
#   wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/fly.sh [NAME=value ...]
# Extra NAME=value pairs go to worldvk (fangvk/README.md lists them), for instance FANG_VK_SIZE=1920x1080 or FANG_VK_TREES_KM=12.
cd "$(dirname "$0")/.."
exec bash tools/run-worldvk.sh --gpu --window FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_START=1595953,-212432,280,272,3 FANG_VK_AT_PLANE=1 "$@"
