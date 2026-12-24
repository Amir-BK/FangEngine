#!/bin/bash
# Checks that no two faces that look different lie in one plane, where they would flicker: all furniture, roads and rooms (world/planecheck).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-planes.sh [--no-build] [list]      list: every pair in the chunks
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
mkdir -p build
if [ "$1" = "--no-build" ]; then shift
else EXAMPLES=planecheck bash tools/build-rustc.sh > build/planecheck.txt 2>&1 || { tail -20 build/planecheck.txt; echo "FAIL build"; exit 1; }
fi
exec build/planecheck-rustc "$@"
