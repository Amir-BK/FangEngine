#!/bin/bash
# Checks town naming (worldgen::townname + fixed-point NN) and 3D Cyrillic entrance signs (worldlib::townsign),
# built three ways (rustc -D warnings, Rattle dev, Rattle -O3): all pass and print byte-identical output.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-names.sh
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/namecheck build/namecheck-o3 build/namecheck-rustc
export EXAMPLES=namecheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/names-build.txt 2>&1 || { tail -30 build/names-build.txt; echo "FAIL build"; exit 1; }
run() {   # NAME BINARY
  $2 > build/names-$1.txt 2>&1
}
run rustc build/namecheck-rustc & a=$!
run rattle build/namecheck & b=$!
run o3 build/namecheck-o3 & c=$!
rc=0
wait $a || rc=1; wait $b || rc=1; wait $c || rc=1
for n in rustc rattle o3; do
  grep -E "^FAIL|warning:" build/names-$n.txt
  if grep -q "^ALL PASS" build/names-$n.txt; then echo "PASS namecheck $n ($(grep -c '^PASS' build/names-$n.txt) checks)"; else echo "FAIL namecheck $n"; rc=1; fi
done
for n in rattle o3; do
  if diff build/names-rustc.txt build/names-$n.txt > build/names-$n.diff; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; head -10 build/names-$n.diff; rc=1; fi
done
grep "^hash " build/names-rustc.txt || true
exit $rc
