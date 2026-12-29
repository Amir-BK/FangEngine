#!/bin/bash
# The page on which every prop of the game is looked at and judged (docs/design/props.md): exports them all (world/propview) and builds build/props/page.
# Usage (Git Bash): bash tools/prop-page.sh [--no-build] [before]     about 40 s
#   before: keep this checkout's props as what the next pages compare with (build/props/before); do it before a change
#   Look at it through a web server (it fetches props.json), or publish the folder's two files as an artifact.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
mkdir -p build/props
if [ "$1" = "--no-build" ]; then shift
else bash tools/wsl.sh EXAMPLES=propview tools/build-rustc.sh > build/props/build.txt 2>&1 || { tail -30 build/props/build.txt; echo "FAIL build"; exit 1; }
fi
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
n=now; [ "$1" = "before" ] && n=before
wsl -d rattle -u root -- "$W/build/propview-rustc" export "$W/build/props/$n" || { echo "FAIL export"; exit 1; }
[ $n = before ] || node tools/props/page.mjs build/props/now build/props/before build/props/judged.json
