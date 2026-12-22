#!/bin/bash
# The survival game's rules and one whole scripted life, built with rustc, Rattle and Rattle -O3: all pass, and print the same text.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-survival.sh     about 80 s
#   The outputs are left in build/survival-{rustc,rattle,o3}.txt. Lines with times (" ms") are not compared.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
rm -f build/survivalcheck build/survivalcheck-o3 build/survivalcheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=survivalcheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/survival-build.txt 2>&1 || { tail -20 build/survival-build.txt; echo "FAIL build"; exit 1; }
build/survivalcheck-rustc > build/survival-rustc.txt 2>&1 & a=$!
build/survivalcheck > build/survival-rattle.txt 2>&1 & b=$!
build/survivalcheck-o3 > build/survival-o3.txt 2>&1 & c=$!
rc=0
wait $a || rc=1; wait $b || rc=1; wait $c || rc=1
for n in rustc rattle o3; do
  grep "^FAIL" build/survival-$n.txt
  if grep -q "^ALL PASS" build/survival-$n.txt; then echo "PASS survivalcheck $n ($(grep -c '^PASS' build/survival-$n.txt) checks)"; else echo "FAIL survivalcheck $n"; rc=1; fi
done
for n in rattle o3; do
  if diff <(grep -v " ms" build/survival-rustc.txt) <(grep -v " ms" build/survival-$n.txt) > build/survival-$n.diff; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; head -6 build/survival-$n.diff; rc=1; fi
done
exit $rc
