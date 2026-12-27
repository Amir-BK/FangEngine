#!/bin/bash
# Checks that what lies about in the rooms stays out of doorways, stairs, door swings, windows, furniture and loot, inside its room and its budget (world/cluttercheck).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-clutter.sh [--no-build] [list] [SEEDS]
#   SEEDS: houses of each size (default 30); list: every fault with its place.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
if [ "$1" = "--no-build" ]; then shift
else mkdir -p build; EXAMPLES=cluttercheck bash tools/build-rustc.sh > build/cluttercheck.txt 2>&1 || { tail -40 build/cluttercheck.txt; echo "FAIL build"; exit 1; }
fi
exec build/cluttercheck-rustc "$@"
