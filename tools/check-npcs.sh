#!/bin/bash
# The people who are not players (docs/design/npcs.md), built with rustc, Rattle and Rattle -O3: all pass, and print the same text.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-npcs.sh [--rustc] [--no-build] [PART ...]     about 2 min; --rustc: that build only, 1 min
#   The outputs are left in build/npcs-{rustc,rattle,o3}.txt. Lines with times (" us", " ms") are not compared.
#   Every part of the program (part("..") in its main.rs, and the duels: straight, flying) runs as a process of its own, JOBS at once (8).
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
builds="rustc rattle o3"; BUILD=1
while :; do case "${1:-}" in --rustc) builds=rustc; shift ;; --no-build) BUILD=0; shift ;; *) break ;; esac; done
export EXAMPLES=npccheck
bin() { case $1 in rustc) echo build/npccheck-rustc ;; rattle) echo build/npccheck ;; o3) echo build/npccheck-o3 ;; esac; }
build() { case $1 in rustc) bash tools/build-rustc.sh ;; rattle) bash tools/build.sh ;; o3) OUT_SUFFIX=-o3 bash tools/build.sh -O3 ;; esac; }
if [ $BUILD = 1 ]; then
  for n in $builds; do rm -f "$(bin $n)"; (build $n > build/npcs-build-$n.txt 2>&1 || echo "FAIL build $n") & done; wait   # (one that fails must not pass on the last binary)
  for n in $builds; do [ -x "$(bin $n)" ] || { grep -m5 -A9 '^error' build/npcs-build-$n.txt || tail -20 build/npcs-build-$n.txt; echo "FAIL build $n"; exit 1; }; done
fi
parts="$* "
[ "$parts" = " " ] && parts="straight flying $(grep -o 'if part("[a-z]*")' world/npccheck/src/main.rs | cut -d'"' -f2)"
D=build/npcs-parts; rm -rf $D; mkdir -p $D
one() { local b=build/npccheck-$1; [ $1 = rattle ] && b=build/npccheck; nice $b $2 > $3/$1-$2.txt 2>&1; echo $? > $3/$1-$2.status; }
export -f one
for p in $parts; do for n in $builds; do echo "$n $p $D"; done; done | xargs -P "${JOBS:-8}" -L 1 bash -c 'one "$@"' _
rc=0
for n in $builds; do
  : > build/npcs-$n.txt; bad=""
  for p in $parts; do
    grep -v "^ALL PASS" $D/$n-$p.txt >> build/npcs-$n.txt
    [ "$(cat $D/$n-$p.status)" = 0 ] && grep -q "^ALL PASS" $D/$n-$p.txt || bad="$bad $p"
  done
  grep "^FAIL" build/npcs-$n.txt
  if [ -z "$bad" ]; then echo "PASS npccheck $n ($(grep -c '^PASS' build/npcs-$n.txt) checks)"; else echo "FAIL npccheck $n:$bad"; rc=1; fi
done
for n in $builds; do
  [ $n = rustc ] && continue
  if diff <(grep -v " us\| ms" build/npcs-rustc.txt) <(grep -v " us\| ms" build/npcs-$n.txt) > build/npcs-$n.diff; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; head -6 build/npcs-$n.diff; rc=1; fi
done
exit $rc
