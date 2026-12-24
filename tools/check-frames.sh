#!/bin/bash
# Checks that the default pictures are unchanged: plays tools/fixtures/final.json through this checkout's rustc builds (software and
# Vulkan, offscreen, the plain world: FANG_PLAIN=1) and compares the last frame's sha1 with the expected one. Prints PASS or FAIL per build.
# Usage (Git Bash): bash tools/check-frames.sh     first: bash tools/wsl.sh EXAMPLES=world tools/build-rustc.sh, then bash tools/wsl.sh tools/build-vk-rustc.sh
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/shots; export MSYS_NO_PATHCONV=1; rc=0
for pair in world-rustc:05b5de1367960f4b032df36a08bc8ccbe2929583 worldvk-rustc:a21b495d630ec6dd7f7ab2571d72f8eca3b467aa; do
  b=${pair%%:*}; want=${pair##*:}
  rm -f build/shots/check-$b.png   # a run that fails must not pass on the last picture
  node bridge/snapshot.mjs --script tools/fixtures/final.json --out build/shots/check-$b.png -- wsl -d rattle -u root -- env FANG_PLAIN=1 "$W/build/$b" >/dev/null 2>&1
  got=$(sha1sum build/shots/check-$b.png | awk '{print $1}')
  if [ "$got" = "$want" ]; then echo "PASS $b"; else echo "FAIL $b: $got, expected $want"; rc=1; fi
done
exit $rc
