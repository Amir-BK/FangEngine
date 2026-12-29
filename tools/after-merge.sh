#!/bin/bash
# The queue of checks after a merge: tests the newest master by itself and compares the work it does with a baseline.
# Usage (Git Bash; start it in the background): bash tools/after-merge.sh [--time] [--with NAME=value]... [STEP ...]
#   After a merge into master: queues the STEPs (names of tools/check-all.sh). It always counts (tools/count.sh).
#   --time also flies against the baseline on the real graphics card, while other builds wait (tools/quiet-timing.sh); --with does so with that setting.
#   Whoever comes first works the queue off; everyone else's call returns at once. Merges that come in meanwhile are taken together, on the newest master.
#   bash tools/after-merge.sh results [N]     the last N results (default 10), newest last
#   bash tools/after-merge.sh baseline        from now on compare with the build measured last (when a slower game is accepted)
# The baseline stays the same build until then, so that many small losses add up to one that is seen.
# Everything is in build/after-merge of the main checkout; it runs in the worktree "after" beside the others.
[ "$1" = "--help" ] && { sed -n '2,10p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 2
MAIN=$(cd "$(git rev-parse --git-common-dir)/.." && pwd)
WT=${FANG_AFTER:-$MAIN-wt/after}
D=$MAIN/build/after-merge
mkdir -p "$D"
case "${1:-}" in
  results) tail -n "${2:-10}" "$D/results.txt" 2>/dev/null || echo "no results yet"; exit 0 ;;
  baseline) [ -f "$D/last" ] || { echo "nothing was measured yet" >&2; exit 2; }
    cp "$D/last" "$D/base" && cp "$D/last.txt" "$D/base.txt" && cp "$D/last.commit" "$D/base.commit" && echo "the baseline is now $(cat "$D/base.commit")"; exit ;;
esac
steps= with=
while [ $# -gt 0 ]; do
  case $1 in
    --with) [[ "${2:-}" == *=* ]] || { echo "after-merge.sh: --with NAME=value" >&2; exit 2; }; with="$with $2"; shift ;;
    --time) with="$with -" ;;
    -*) echo "after-merge.sh: $1? (--help)" >&2; exit 2 ;;
    *) grep -qE "(^|[ ;])step $1 " tools/check-all.sh || { echo "after-merge.sh: no step is called $1" >&2; exit 2; }; steps="$steps $1" ;;
  esac
  shift
done
echo "$steps|$with" >> "$D/queue"

LOCK=$D/lock
say() { echo "$(date '+%m-%d %H:%M') ${commit:0:7} $*" | tee -a "$D/results.txt"; }
round() {  # one pass over all that is queued, on the newest master
  local todo s flags out v
  mv "$D/queue" "$D/taken" || return
  commit=$(git rev-parse --verify master)
  todo=$(cut -d'|' -f1 "$D/taken" | tr ' ' '\n' | sort -u | tr '\n' ' ')
  if [ -e "$WT/.git" ]; then git -C "$WT" checkout -q --detach "$commit"; else git worktree add -q --detach "$WT" "$commit"; fi || { say "ERROR no checkout in $WT"; return; }
  if ! bash "$WT/tools/check-all.sh" --only build-vk-rustc; then say "FAIL build-vk-rustc"; return; fi
  # (what plays on the server only takes the one that lies in build/, and that may be of an earlier merge)
  if grep -qE '\bcheck-(together|horde|saves)\b' <<< "$todo"; then
    bash "$WT/tools/wsl.sh" tools/build-server.sh > "$D/build.log" 2>&1 || { say "FAIL the build of the server, see build/after-merge/build.log"; return; }
  fi
  for s in $todo; do
    if bash "$WT/tools/check-all.sh" --only "$s"; then say "PASS $s"; continue; fi
    cp "$WT/build/check-all.log" "$D/$s-first.log"
    if bash "$WT/tools/check-all.sh" --only "$s"; then say "PASS $s (the second time: flaky, see build/after-merge/$s-first.log)"
    else cp "$WT/build/check-all.log" "$D/$s.log"; say "FAIL $s twice, see build/after-merge/$s.log; last merge: $(git log -1 --format=%s "$commit" | cut -c1-80)"; fi
  done
  for s in world survivalcheck; do
    bash "$WT/tools/wsl.sh" EXAMPLES=$s tools/build-rustc.sh > "$D/build.log" 2>&1 || { say "FAIL the build of $s, see build/after-merge/build.log"; return; }
  done
  out=$(bash "$WT/tools/count.sh" --save "$D/new.txt" 2>&1) || { say "ERROR no counts: $(head -n 1 <<< "$out")"; return; }
  echo "$out"
  cp "$WT/build/worldvk-rustc" "$D/last"; mv "$D/new.txt" "$D/last.txt"; echo "${commit:0:7}" > "$D/last.commit"
  if [ ! -f "$D/base.txt" ]; then
    cp "$D/last" "$D/base"; cp "$D/last.txt" "$D/base.txt"; cp "$D/last.commit" "$D/base.commit"
    say "BASELINE later builds are compared with this one"; return
  fi
  v=$(grep -E ' (MORE|LESS)$' <<< "$out" | awk '{printf "%s%s %s %s %%", (NR>1?", ":""), $1, $2, $5}')
  say "WORK against $(cat "$D/base.commit"): ${v:-the same}"
  [ -n "$(cut -d'|' -f2 "$D/taken" | tr -d ' \n')" ] || return
  cp "$D/base" "$WT/build/quiet-base"
  cut -d'|' -f2 "$D/taken" | sed 's/^ *//; /^$/d' | sort -u | while read -r flags; do
    flags=$(tr ' ' '\n' <<< "$flags" | grep -v '^-$' | tr '\n' ' '); flags=${flags% }
    for _ in 1 2; do
      out=$(bash "$WT/tools/wsl.sh" tools/quiet-timing.sh build/quiet-base build/worldvk-rustc $flags < /dev/null 2>&1); v=$(tail -n 1 <<< "$out")
      echo "$out" >> "$D/timing.log"
      [[ "$v" == UNJUDGED* ]] || break
    done
    say "TIME against $(cat "$D/base.commit")${flags:+ with $flags}: $v"
  done
}
while [ -s "$D/queue" ]; do
  if ! mkdir "$LOCK" 2>/dev/null; then
    if kill -0 "$(cat "$LOCK/pid" 2>/dev/null)" 2>/dev/null || [ -z "$(find "$LOCK" -mmin +1 2>/dev/null)" ]; then
      echo "queued; another call is working the queue off (results: bash tools/after-merge.sh results)"; exit 0; fi
    rm -rf "$LOCK"; continue   # left by a run that died
  fi
  echo $$ > "$LOCK/pid"
  trap 'rm -rf "$LOCK"' EXIT
  while [ -s "$D/queue" ]; do round; done
  rm -rf "$LOCK"; trap - EXIT
done
