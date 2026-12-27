#!/bin/bash
# A picture of the things that lie about, close (world/itemview, software renderer, 5 s after the build), and the check that each stays in the room it takes.
# Usage (Git Bash): bash tools/item-sheet.sh [--no-build] [NAME [FROM TO [was]]]     writes build/items-NAME.png; without FROM and TO all of them
#   FROM, TO: ids of survival's item.rs; was: as they were before olditems.rs.    bash tools/item-sheet.sh check: only the check
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
mkdir -p build
if [ "$1" = "--no-build" ]; then shift
else bash tools/wsl.sh EXAMPLES=itemview tools/build-rustc.sh > build/itemview.txt 2>&1 || { tail -30 build/itemview.txt; echo "FAIL build"; exit 1; }
fi
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
wsl -d rattle -u root -- "$W/build/itemview-rustc" check; status=$?
[ "$1" = "check" ] && exit $status
n=${1:-all}; shift
node bridge/snapshot.mjs --frames 1 --out "build/items-$n.png" -- wsl -d rattle -u root -- "$W/build/itemview-rustc" "$@" 2>&1 | grep -E "^wrote|error"
exit $status
