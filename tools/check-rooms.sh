#!/bin/bash
# Checks that the rooms of every kind of building make sense: no window or picture blocked, no floor shut off, everything in reach (world/roomcheck).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-rooms.sh [--no-build] [list] [SEEDS [NAME]]
#   SEEDS: houses of each size (default 60); NAME: one kind only, as the table has it; list: every fault with its place.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
if [ "$1" = "--no-build" ]; then shift
else mkdir -p build; EXAMPLES=roomcheck bash tools/build-rustc.sh > build/roomcheck.txt 2>&1 || { tail -30 build/roomcheck.txt; echo "FAIL build"; exit 1; }
fi
exec build/roomcheck-rustc "$@"
