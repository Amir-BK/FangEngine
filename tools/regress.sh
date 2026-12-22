#!/bin/bash
# Snapshot regression: renders scripted runs of asteroids and demo (Rattle and rustc builds)
# and prints the sha1 of each PNG. Run from Git Bash on Windows; compare output before/after engine changes.
# Usage: bash tools/regress.sh [outdir]
cd "$(dirname "$0")/../bridge" || exit 1
W=$(cd .. && { pwd -W 2>/dev/null || pwd; })   # this checkout, as the WSL distro sees it
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
OUT=${1:-../build/shots/regress}   # relative to bridge/
mkdir -p "$OUT"
echo '[[60,0],[90,4],[60,5],[60,36],[50,2],[40,1],[60,32]]' > "$OUT/ast.json"
echo '[[40,0],[60,4],[60,1],[60,8],[40,2],[40,0]]' > "$OUT/demo.json"
for ex in asteroids demo; do
  s=ast; [ $ex = demo ] && s=demo
  for b in "" -rustc; do
    node snapshot.mjs --script "$OUT/$s.json" --out "$OUT/$ex$b.png" -- wsl -d rattle -u root -- "$W/build/$ex$b" > /dev/null
    echo "$ex$b $(sha1sum "$OUT/$ex$b.png" | cut -d' ' -f1)"
  done
done
