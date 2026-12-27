#!/bin/bash
# Prints the views of world/roomview for tools/room-sheet.sh (Linux; through tools/wsl.sh). Its arguments are roomview's.
[ "$1" = "--help" ] && { sed -n '2p' "$0"; exit 0; }
cd "$(dirname "$0")/.." && build/roomview-rustc "$@"
