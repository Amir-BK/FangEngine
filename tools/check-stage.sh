#!/bin/bash
# Scenes (docs/design/scenes.md): the reader, the curve, the lens and a scene played without a picture, built with rustc and Rattle: all pass, and print the same text.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-stage.sh [--rustc] [--no-build]     about 1 min; --rustc: that build only
#   The outputs are left in build/stage-{rustc,rattle}.txt.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
builds="rustc rattle"; BUILD=1
while :; do case "${1:-}" in --rustc) builds=rustc; shift ;; --no-build) BUILD=0; shift ;; *) break ;; esac; done
export EXAMPLES=stagecheck
bin() { case $1 in rustc) echo build/stagecheck-rustc ;; rattle) echo build/stagecheck ;; esac; }
build() { case $1 in rustc) bash tools/build-rustc.sh ;; rattle) bash tools/build.sh ;; esac; }
one() {
  rm -f build/stage-$1.txt build/stage-$1.err   # (nor on its last text)
  if [ $BUILD = 1 ]; then rm -f "$(bin $1)"; build $1 > build/stage-build-$1.txt 2>&1; fi   # (one that fails must not pass on the last binary)
  [ -x "$(bin $1)" ] || { grep -m5 -A9 '^error' build/stage-build-$1.txt || tail -20 build/stage-build-$1.txt; echo "FAIL build $1"; return 1; }
  "$(bin $1)" world/scenes/*.scene world/scenes/*/*.scene > build/stage-$1.txt 2> build/stage-$1.err
}
pids=(); rc=0
for n in $builds; do one $n & pids+=($!); done
for p in "${pids[@]}"; do wait $p || rc=1; done
for n in $builds; do
  grep "^FAIL" build/stage-$n.txt
  if grep -q "^ALL PASS" build/stage-$n.txt; then echo "PASS stagecheck $n ($(grep -c '^PASS' build/stage-$n.txt) checks)"; else echo "FAIL stagecheck $n"; tail -3 build/stage-$n.err; rc=1; fi
done
if [ "$builds" != rustc ]; then
  if diff build/stage-rustc.txt build/stage-rattle.txt > build/stage.diff; then echo "PASS same text: rustc, rattle"; else echo "FAIL the text differs:"; head -6 build/stage.diff; rc=1; fi
fi
exit $rc
