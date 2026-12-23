#!/bin/bash
# Checks the rivers of an island (world/worldgen/src/islerivers.rs) on six seeds: every line PASS, the same text from rustc and Rattle.
# world/rivercheck's islecheck does the checking; only the times may differ between the two builds. About a minute.
# Usage (Git Bash):
#   bash tools/check-islerivers.sh             build both, run both, compare
#   bash tools/check-islerivers.sh --rustc     the rustc build only
#   bash tools/check-islerivers.sh --map       build with rustc, then draw build/shots/isle-SEED.png (seeds: RIVERS_SEED, default dead-signal)
# The texts are build/islerivers-rustc.txt and build/islerivers-rattle.txt.
[ "$1" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
L=$W
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); L="/mnt/$d${W:2}" ;; esac
export MSYS_NO_PATHCONV=1
ON=(wsl -d "${RATTLE_DISTRO:-rattle}" -u root --)
command -v wsl >/dev/null 2>&1 || ON=()
BUILDS="rustc rattle"
case "${1:-}" in
  "") ;;
  --rustc|--map) BUILDS="rustc" ;;
  *) echo "usage: $0 [--rustc | --map]" >&2; exit 2 ;;
esac
bash tools/wsl.sh EXAMPLES=rivercheck tools/build-rustc.sh
if [ "${1:-}" = --map ]; then
  mkdir -p build/shots
  for s in ${RIVERS_SEED:-dead-signal}; do "${ON[@]}" "$L/build/rivercheck-rustc" isle "$s" "$L/build/shots/isle-$s.png"; done
  exit 0
fi
[ "$BUILDS" = rustc ] || bash tools/wsl.sh EXAMPLES=rivercheck tools/build.sh
status=0
pids=""
for v in $BUILDS; do
  case $v in rustc) bin=rivercheck-rustc ;; rattle) bin=rivercheck ;; esac
  "${ON[@]}" "$L/build/$bin" islecheck > "build/islerivers-$v.txt" &   # side by side: they do not depend on each other
  pids="$pids $!"
done
for p in $pids; do wait "$p" || status=1; done
cat build/islerivers-rustc.txt
for v in $BUILDS; do
  echo "== $v: $(grep -c '^PASS' "build/islerivers-$v.txt") PASS, $(grep -c '^FAIL' "build/islerivers-$v.txt") FAIL"
done
grep -q '^ALL PASS' build/islerivers-rustc.txt || status=1
if [ "$BUILDS" != rustc ]; then
  if diff <(grep -v '^time ' build/islerivers-rustc.txt) <(grep -v '^time ' build/islerivers-rattle.txt) > /dev/null; then
    echo "check: Rattle's text identical to rustc's but for the times"
  else
    echo "check: Rattle's text DIFFERS from rustc's" >&2
    diff <(grep -v '^time ' build/islerivers-rustc.txt) <(grep -v '^time ' build/islerivers-rattle.txt) | head -20 >&2 || true
    status=1
  fi
fi
if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
