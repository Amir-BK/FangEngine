#!/bin/bash
# Prints the views of world/stairview for tools/stair-sheet.sh (Linux; through tools/wsl.sh). Its arguments are stairview's.
[ "$1" = "--help" ] && { sed -n '2p' "$0"; exit 0; }
cd "$(dirname "$0")/.." && build/stairview-rustc "$@"
