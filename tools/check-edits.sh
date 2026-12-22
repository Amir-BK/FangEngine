#!/bin/bash
# The world's edit files: examples/editcheck's self-check and its report on examples/editcheck/start.txt (no warning), built with rustc,
# Rattle and Rattle -O3: all pass, and print the same text.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-edits.sh     about 40 s
#   The outputs are left in build/edits-{rustc,rattle,o3}.txt.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
rm -f build/editcheck build/editcheck-o3 build/editcheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=editcheck
. tools/crates.sh
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/edits-build.txt 2>&1 || { tail -20 build/edits-build.txt; echo "FAIL build"; exit 1; }
run() {   # NAME BINARY
  { $2 && $2 check $(crate_dir editcheck)/start.txt; } > build/edits-$1.txt 2>&1
}
run rustc build/editcheck-rustc & a=$!
run rattle build/editcheck & b=$!
run o3 build/editcheck-o3 & c=$!
rc=0
wait $a || rc=1; wait $b || rc=1; wait $c || rc=1
for n in rustc rattle o3; do
  grep -E "^FAIL|warning:" build/edits-$n.txt
  if grep -q "^ALL PASS" build/edits-$n.txt && grep -q " 0 warnings$" build/edits-$n.txt; then echo "PASS editcheck $n ($(grep -c '^PASS' build/edits-$n.txt) checks, start.txt without a warning)"; else echo "FAIL editcheck $n"; rc=1; fi
done
for n in rattle o3; do
  if diff build/edits-rustc.txt build/edits-$n.txt > build/edits-$n.diff; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; head -6 build/edits-$n.diff; rc=1; fi
done
exit $rc
