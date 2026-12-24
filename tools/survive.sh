#!/bin/bash
# Opens the survival game in a window on Linux/WSL, on the real GPU, with everything on: the look, clouds, cars, houses, the far view.
# Run it inside the WSL distro, from anywhere:
#   wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/survive.sh [NAME=value ...]
cd "$(dirname "$0")/.."
exec bash tools/run-worldvk.sh --gpu --window FANG_SURVIVAL=1 "$@"
