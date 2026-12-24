#!/bin/bash
# Opens FangWorld directly in Onslaught zombie horde mode in a window on Linux/WSL, on the real GPU.
# Run it inside the WSL distro, from anywhere:
#   wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/onslaught.sh [NAME=value ...]
cd "$(dirname "$0")/.."
exec bash tools/run-worldvk.sh --gpu --window FANG_CMD=onslaught "$@"
