#!/bin/bash
# The survival game's rules and one whole scripted life, built with rustc, Rattle and Rattle -O3: all pass, and print the same text.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-survival.sh     about 2 min
#   The outputs are left in build/survival-{rustc,rattle,o3}.txt. Lines with times (" ms") are not compared.
#   Every part of the program (part("..") in its main.rs) runs as a process of its own, JOBS at once (12, or the machine's cores if fewer).
#   Some lines hold a time against a limit, which says little beside so many others: a part that fails in nothing but lines with " ms" runs
#   again by itself, three times at most, and counts as it does then. What is really too slow fails each time.
#   PARTS="roofs wreck" runs only these.
[ "$1" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/survivalcheck build/survivalcheck-o3 build/survivalcheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=survivalcheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/survival-build.txt 2>&1 || { tail -20 build/survival-build.txt; echo "FAIL build"; exit 1; }
parts=$(grep -o 'if part("[a-z]*")' world/survivalcheck/src/main.rs | cut -d'"' -f2)
parts=${PARTS:-$parts}
[ -n "$parts" ] || { echo "FAIL no parts found in world/survivalcheck/src/main.rs"; exit 1; }
cores=$(nproc); JOBS=${JOBS:-$((cores < 12 ? cores : 12))}
D=build/survival-parts; rm -rf $D; mkdir -p $D
one() { local bin=build/survivalcheck-$1; [ $1 = rattle ] && bin=build/survivalcheck; $bin $2 > $3/$1-$2.txt 2>&1; echo $? > $3/$1-$2.status; }
export -f one
# (the slowest first: royaleidle, boats, edits, rivers, roads)
first=""; for p in royaleidle boats edits rivers roads; do [[ " $(echo $parts) " == *" $p "* ]] && first="$first $p"; done
for p in $first $parts; do for n in rustc rattle o3; do echo "$n $p $D"; done; done | awk '!seen[$0]++' | xargs -P $JOBS -L 1 bash -c 'one "$@"' _
# (the program came to its end, says how many failed, and each of them is a time)
only_times() { [ "$(cat $1.status)" = 1 ] && grep -q "^[0-9]* FAILED" $1.txt && grep -q "^FAIL" $1.txt && ! grep "^FAIL" $1.txt | grep -qv " ms"; }
for p in $parts; do for n in rustc rattle o3; do
  for again in 1 2 3; do
    only_times $D/$n-$p || break
    echo "AGAIN $p of $n by itself, for a time measured beside the others: $(grep -m 1 "^FAIL" $D/$n-$p.txt | cut -c7-150)"
    one $n $p $D
  done
done; done
rc=0
for n in rustc rattle o3; do
  : > build/survival-$n.txt
  bad=""
  for p in $parts; do
    grep -v "^ALL PASS" $D/$n-$p.txt >> build/survival-$n.txt
    [ "$(cat $D/$n-$p.status)" = 0 ] && grep -q "^ALL PASS" $D/$n-$p.txt && grep -q "^PASS" $D/$n-$p.txt || bad="$bad $p"
  done
  grep "^FAIL" build/survival-$n.txt
  if [ -z "$bad" ]; then echo "ALL PASS" >> build/survival-$n.txt; echo "PASS survivalcheck $n ($(grep -c '^PASS' build/survival-$n.txt) checks)"; else echo "FAIL survivalcheck $n:$bad"; rc=1; fi
done
for n in rattle o3; do
  if diff <(grep -v " ms" build/survival-rustc.txt) <(grep -v " ms" build/survival-$n.txt) > build/survival-$n.diff; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; head -6 build/survival-$n.diff; rc=1; fi
done
exit $rc
