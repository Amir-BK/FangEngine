#!/bin/bash
# Spike: times `rattle build --unproved --incremental` (and --watch) on the rules demo, in a scratch copy under /root/rulesinc-KEY (one per checkout). Run inside WSL: bash tools/rules-incremental.sh [--incremental|--watch|plain]
set -u
P=$(cd "$(dirname "$0")/.." && pwd)
L=/root/rattle/rattle/library
RATTLE=/root/rattle/rattle/build/rattle
W=/root/rulesinc-$(printf %s "$P" | sha1sum | cut -c1-12)
MODE=${1:---incremental}
rm -rf $W && mkdir -p $W && cp -r $P/examples/rules $W/rules
cd $W
now() { date +%s.%N; }
lap() { awk -v a="$1" -v b="$2" 'BEGIN{printf "%.2f s", b-a}'; }
CMD=("$RATTLE" build --unproved $MODE --crate-name rules_demo --output $W/rules_demo
  --library-crates core,os,access,heap,global,alloc,std
  core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os
  heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core
  alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os
  rules=$W/rules/src/lib.rt,core
  rules_demo=$W/rules/app/src/main.rt,core,std,rules)
if [ "$MODE" = "plain" ]; then
  unset 'CMD[3]'
  t0=$(now); "${CMD[@]}" > plain.log 2>&1; rc=$?; t1=$(now); echo "plain unproved build: $(lap $t0 $t1) exit $rc"; ./rules_demo | tail -1; exit 0
fi
mkfifo in.fifo
"${CMD[@]}" < in.fifo > inc.log 2>&1 &
RP=$!
exec 3> in.fifo
okcount() { grep -c -E '^(ok|failed)' inc.log; }
waitmore() { local base=$1; for i in $(seq 1 3000); do [ "$(okcount)" -gt "$base" ] && return 0; sleep 0.01; done; return 1; }
step() {
  local base; base=$(okcount); local t0; t0=$(now)
  if [ "$MODE" = "--incremental" ]; then echo >&3; fi
  waitmore "$base"; local t1; t1=$(now)
  echo "$1: $(lap $t0 $t1) (log: $(okcount) builds)"; ./rules_demo | tail -1
}
t0=$(now); waitmore 0; t1=$(now); echo "initial build, done on launch: $(lap $t0 $t1)"; ./rules_demo | tail -1
sed -i 's/Run::new(30)/Run::new(20)/' $W/rules/app/src/main.rt
step "after editing main.rt (cap 30 -> 20)"
sed -i 's/if level >= 8 {/if level >= 12 {/' $W/rules/src/lib.rt
step "after editing a body in rules (weapon threshold 8 -> 12)"
sed -i 's/ensures alive_within_cap { result.0.alive ≤ run.cap × result.0.cap ≡ run.cap }/ensures alive_within_cap { result.0.alive ≤ run.cap }/' $W/rules/src/lib.rt
step "after editing a contract in rules"
exec 3>&-
kill $RP 2>/dev/null; wait $RP 2>/dev/null
echo "--- log"; head -8 inc.log
