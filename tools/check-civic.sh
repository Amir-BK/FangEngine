#!/bin/bash
# The survival world's public buildings and compounds, built with rustc, Rattle and Rattle -O3: every kind is found, has doors, stairs and supplies, and is as rare as it should be.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-civic.sh     about 1 min
#   The outputs, with where each kind stands on the first seed, are left in build/civic-{rustc,rattle,o3}.txt and must be the same.
#   The program's parts (civiccheck part K) run as processes of their own, JOBS at once (12, or the machine's cores if fewer), joined in their order.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/civiccheck build/civiccheck-o3 build/civiccheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=civiccheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/civic-build.txt 2>&1 || { tail -20 build/civic-build.txt; echo "FAIL build"; exit 1; }
parts=$(build/civiccheck-rustc part)
[ "$parts" -gt 0 ] 2>/dev/null || { echo "FAIL civiccheck does not say how many parts it has"; exit 1; }
cores=$(nproc); JOBS=${JOBS:-$((cores < 12 ? cores : 12))}
D=build/civic-parts; rm -rf $D; mkdir -p $D
one() { local bin=build/civiccheck-$1; [ $1 = rattle ] && bin=build/civiccheck; $bin part $2 > $3/$1-$2.txt 2>&1; echo $? > $3/$1-$2.status; }
export -f one
for p in $(seq 0 $((parts - 1))); do for n in rustc rattle o3; do echo "$n $p $D"; done; done | xargs -P $JOBS -L 1 bash -c 'one "$@"' _
rc=0
for n in rustc rattle o3; do
  : > build/civic-$n.txt
  bad=""
  for p in $(seq 0 $((parts - 1))); do
    grep -v "^ALL PASS" $D/$n-$p.txt >> build/civic-$n.txt
    [ "$(cat $D/$n-$p.status)" = 0 ] && grep -q "^ALL PASS" $D/$n-$p.txt || bad="$bad $p"
  done
  if [ -z "$bad" ]; then echo "ALL PASS" >> build/civic-$n.txt; echo "PASS civiccheck $n"; else echo "FAIL civiccheck $n: part$bad"; grep "^FAIL" build/civic-$n.txt | head -5; rc=1; fi
done
for n in rattle o3; do
  if cmp -s build/civic-rustc.txt build/civic-$n.txt; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; diff build/civic-rustc.txt build/civic-$n.txt | head -6; rc=1; fi
done
exit $rc
