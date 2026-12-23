#!/bin/bash
# Opens FangWorld with organic towns and all vehicles enabled in a window on Linux/WSL, on the real GPU.
# F1 opens the console: car sports|suv|truck|ambulance|police|pickup|van|sedan|hatch|estate [0-7].
# Run it inside the WSL distro, from anywhere:
#   wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/drive.sh [NAME=value ...]
cd "$(dirname "$0")/.."
exec bash tools/run-worldvk.sh --gpu --window FANG_ORGANIC=1 FANG_VK_LOOK=1 FANG_VK_CLOUDS=1 FANG_CARS=1 FANG_HOUSES=1 FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_BIRDS=2048 "$@"
