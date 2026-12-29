#!/bin/bash
# Runs the whole check matrix for THIS checkout and prints one PASS or FAIL line per step, with the hashes the steps print.
# Usage (Git Bash, it needs node): bash tools/check-all.sh [--quick | --branch [STEP ...] | --only STEP ...]
#   --branch: what a branch runs before it is merged, 3 min (7 beside much other work): the builds, layouts, engine, flight and default pictures, and the STEPs named
#   --only: just the STEPs named, by the names it prints (check-frames uses the builds that are there)     --quick skips the proofs and what is for the multiplayer server
#   without a switch: everything; that is the daily run's job (tools/check-daily.sh)
# Steps: that worldlib's modules use only what is in their layer or below, the Rattle compiler builds (dev; -O3, where any warning fails), the Vulkan struct layouts, the engine without the world, the proofs, the multiplayer server, its clients and its chunks for many players, the three-way checks
# (flight, air, survival, edits, civic, weather), faces that share a plane, places to land on the island, the rustc builds, that every sound can be heard, and the default pictures. Every step runs even after a failure; the exit status is 0 only if all pass.
# The whole output is in build/check-all.log. Checkouts may run this at the same time: what they share (the standard library cache,
# the proof workspace) is locked in the scripts that use it. Run only one per checkout: they share its build/ folder.
# Only check-frames compares with hashes stored in the repository; the other hashes are for comparing runs.
[ "$1" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
QUICK=0
WANT=   # the steps to run, with a space on both sides of each; empty: all
usage() { echo "usage: check-all.sh [--quick | --branch [STEP ...] | --only STEP ...]" >&2; exit 2; }
case "${1:-}" in
  "") ;;
  --quick) QUICK=1; [ $# = 1 ] || usage ;;
  --branch) shift; WANT=" check-layers build-vk build-vk-O3 check-vk-layout check-engine strip check-flight build-vk-rustc check-sounds build-world-rustc check-frames $* " ;;
  --only) shift; [ $# -gt 0 ] || usage; WANT=" $* " ;;
  *) usage ;;
esac
cd "$(dirname "$0")/.."
for s in $WANT; do
  grep -qE "(^|[ ;])step $s " tools/check-all.sh || { echo "check-all.sh: no step is called $s" >&2; exit 2; }
done
mkdir -p build
LOG=build/check-all.log
OUT=build/check-all.step
: > "$LOG"
status=0
START=$(date +%s)

# step NAME CHECK COMMAND...: CHECK is a function that looks at $OUT after a command that exited 0
step() {
  local name=$1 check=$2 t0 rc
  shift 2
  [ -z "$WANT" ] || [[ "$WANT" == *" $name "* ]] || return 0
  t0=$(date +%s)
  "$@" < /dev/null > "$OUT" 2>&1
  rc=$?
  [ $rc != 0 ] || $check || rc=1
  { echo "=== $name: $*"; cat "$OUT"; echo "=== $name: exit $rc"; } >> "$LOG"
  if [ $rc = 0 ]; then echo "PASS $name ($(($(date +%s) - t0)) s)"; else echo "FAIL $name ($(($(date +%s) - t0)) s)"; status=1; fi
  grep -aE 'sha256 [0-9a-f]{64}|expected [0-9a-f]{40}' "$OUT" | sed 's/^/     /'
  return $rc
}
ok() { true; }
# the notes "this code is specialized, so no theorem covers it" are expected; no line may say "warning"
no_warnings() { ! grep -ai 'warning' "$OUT" | grep -v 'this code is specialized'; }
proved() { grep -q '^bazel build exit status: 0;' "$OUT" && ! grep -q '^NOT PROVED' "$OUT"; }
lin() { bash tools/wsl.sh "$@"; }

step check-layers ok node tools/check-layers.mjs
step build-vk ok lin tools/build-vk.sh
step build-vk-O3 no_warnings lin tools/build-vk.sh -O3
step check-vk-layout ok lin tools/check-vk-layout.sh
step check-engine ok lin tools/check-engine.sh
if [ $QUICK = 0 ]; then step prove proved lin tools/prove.sh; else echo "SKIP prove (--quick)"; fi
# (the proofs of the server only if they are asked for; that the clients' copy of its messages is up to date always)
if [ $QUICK = 0 ]; then step check-server ok bash tools/check-server.sh 10; fi
if [ $QUICK = 1 ] || [ -n "$WANT" ]; then step strip ok bash tools/strip.sh --check; fi
if [ $QUICK = 0 ]; then
  step check-step ok bash tools/check-step.sh
  step check-together ok lin tools/check-together.sh
  step check-horde ok lin tools/check-horde.sh --only meet,killed,pace,fists,heard,driver,runs   # (its lane "full" measures milliseconds, and "cyclist" waits for chance)
  step check-saves ok lin tools/check-saves.sh
  step check-many ok bash tools/check-many.sh
fi
step check-flight ok lin tools/check-flight.sh
step check-air ok lin tools/check-air.sh
step check-survival ok lin tools/check-survival.sh
step check-npcs ok lin tools/check-npcs.sh
step check-edits ok lin tools/check-edits.sh
step check-weather ok lin tools/check-weather.sh
step check-civic ok lin tools/check-civic.sh
step check-planes ok lin tools/check-planes.sh
step check-open ok lin tools/check-open.sh
step check-poses ok lin tools/check-poses.sh
built=1
step build-vk-rustc ok lin tools/build-vk-rustc.sh || built=0
step check-sounds ok lin tools/check-sounds.sh
step build-world-rustc ok lin EXAMPLES=world tools/build-rustc.sh || built=0
# without both builds the binaries in build/ are old ones
if [ $built = 1 ]; then step check-frames ok bash tools/check-frames.sh; else echo "FAIL check-frames (not run: a rustc build failed)"; status=1; fi

rm -f "$OUT"
if [ $status = 0 ]; then echo "ALL PASS"; else echo "FAILED (see $LOG)"; fi
echo "total $(($(date +%s) - START)) s"
exit $status
