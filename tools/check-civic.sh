#!/bin/bash
# The survival world's public buildings and compounds, built with rustc, Rattle and Rattle -O3: every kind is found, has doors, stairs and supplies, and is as rare as it should be.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-civic.sh     about 20 s
#   The outputs, with where each kind stands on the first seed, are left in build/civic-{rustc,rattle,o3}.txt and must be the same.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/civiccheck build/civiccheck-o3 build/civiccheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=civiccheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/civic-build.txt 2>&1 || { tail -20 build/civic-build.txt; echo "FAIL build"; exit 1; }
build/civiccheck-rustc > build/civic-rustc.txt 2>&1 & a=$!
build/civiccheck > build/civic-rattle.txt 2>&1 & b=$!
build/civiccheck-o3 > build/civic-o3.txt 2>&1 & c=$!
rc=0
for p in "rustc $a" "rattle $b" "o3 $c"; do
  set -- $p
  if wait $2 && grep -q "^ALL PASS" build/civic-$1.txt; then echo "PASS civiccheck $1"; else echo "FAIL civiccheck $1"; tail -3 build/civic-$1.txt; rc=1; fi
done
for n in rattle o3; do
  if cmp -s build/civic-rustc.txt build/civic-$n.txt; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; diff build/civic-rustc.txt build/civic-$n.txt | head -6; rc=1; fi
done
exit $rc
