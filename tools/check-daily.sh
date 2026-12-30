#!/bin/bash
# Runs the whole check matrix on master once a day, in a worktree of its own, and says in a few lines what broke and which merges it can come from.
# Usage (Git Bash): bash tools/check-daily.sh [--force]     about 20 min; nothing to do if master is still the commit of the last green run (--force: anyway)
#   A failed step runs once more by itself: one that passes then is reported as FLAKY, and does not make the run red.
#   The result is in build/daily.txt of the main checkout, the whole output in build/check-all.log of the worktree "daily" beside the others.
#   First it clears away what finished work left on the disk (tools/tidy.mjs); what went is in build/tidy.txt.
#   refs/fang/daily-green is the last commit that passed. The exit status is 0 only for a green run (or nothing to do).
case "${1:-}" in
  --help) sed -n '2,7p' "$0"; exit 0 ;;
  ""|--force) ;;
  *) echo "usage: check-daily.sh [--force]" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.." || exit 2
MAIN=$(cd "$(git rev-parse --git-common-dir)/.." && pwd)
WT=${FANG_DAILY:-$MAIN-wt/daily}
GREEN=refs/fang/daily-green
mkdir -p "$MAIN/build"
node tools/tidy.mjs --do > "$MAIN/build/tidy.txt" 2>&1; grep -E '^(freed|could not|usage)' "$MAIN/build/tidy.txt"   # a cleanup that fails does not make the run red
commit=$(git rev-parse --verify master) || exit 2
green=$(git rev-parse -q --verify $GREEN)
if [ "$commit" = "$green" ] && [ "$1" != "--force" ]; then echo "nothing new: master is still ${commit:0:7}, which passed"; exit 0; fi

LOCK=$MAIN/build/daily.lock
mkdir "$LOCK" 2>/dev/null || { echo "another daily run is going on (if not: rmdir $LOCK)" >&2; exit 2; }
trap 'rmdir "$LOCK"' EXIT
if [ -e "$WT/.git" ]; then git -C "$WT" checkout -q --detach "$commit" || exit 2
else git worktree add -q --detach "$WT" "$commit" || exit 2; fi

RUN=$MAIN/build/daily-run.txt
bash "$WT/tools/check-all.sh" | tee "$RUN"
[ "${PIPESTATUS[0]}" = 0 ]; ok=$?
cp "$WT/build/check-all.log" "$WT/build/check-all-first.log" 2>/dev/null
broken= flaky=
for s in $(sed -n 's/^FAIL \([a-z0-9A-Z-]*\) .*/\1/p' "$RUN"); do
  echo "once more: $s"
  if bash "$WT/tools/check-all.sh" --only "$s"; then flaky="$flaky $s"; else broken="$broken $s"; fi
  cat "$WT/build/check-all.log" >> "$WT/build/check-all-first.log"
done
mv "$WT/build/check-all-first.log" "$WT/build/check-all.log"
# red without a failed step: the matrix itself did not run to its end
[ $ok = 0 ] || [ -n "$broken$flaky" ] || broken=" (check-all.sh itself)"
{
  if [ -z "$broken" ]; then echo "GREEN ${commit:0:7} $(date '+%Y-%m-%d %H:%M')"; else echo "RED ${commit:0:7} $(date '+%Y-%m-%d %H:%M'):$broken"; fi
  [ -z "$flaky" ] || echo "FLAKY (passed the second time):$flaky"
  if [ -n "$broken" ]; then
    if [ -n "$green" ]; then echo "merged since the last green run (${green:0:7}):"; git log --first-parent --format='  %h %s' "$green..$commit"
    else echo "no green run before this one to compare with"; fi
  fi
} > "$MAIN/build/daily.txt"
[ -n "$broken" ] || git update-ref $GREEN "$commit"
echo; cat "$MAIN/build/daily.txt"
[ -z "$broken" ]
