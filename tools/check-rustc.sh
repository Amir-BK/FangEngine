#!/bin/bash
# Every headless check program, built with rustc only and run side by side: a first answer in minutes, before (not instead of) the three-way checks.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-rustc.sh [--no-build] [--fresh] [NAME ...]     4 min on 20 cores
#   A run is left out if it passed before with the very same program, arguments and files: nothing in it can have changed. --fresh: run it all the same.
#   NAME: only the runs whose name begins so (survival, walk, civic, air-roads ...); without: all.   --list: their names, and how long each took last time
#   JOBS=n (environment): processes at once; default: the machine's cores, but one per 300 MB of its memory at most (they take up to 210)
#   It needs no Rattle compiler, and so says nothing of what that compiler makes of the code: tools/check-all.sh does.
#   Long programs run in parts (survivalcheck, walkcheck, civiccheck, editcheck, aircheck roads), what took longest last time first (build/rustc-check/times.txt).
#   Each run's words are in build/rustc-check/NAME.txt. A run counts as failed if it ends badly, says FAIL, or is not done in 15 minutes.
[ "$1" = "--help" ] && { sed -n '2,10p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 2
BUILD=1 LIST=0 FRESH=0
while :; do case "${1:-}" in --no-build) BUILD=0; shift ;; --fresh) FRESH=1; shift ;; --list) LIST=1; BUILD=0; shift ;; -*) echo "usage: check-rustc.sh [--no-build | --list] [--fresh] [NAME ...]" >&2; exit 2 ;; *) break ;; esac; done
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/rustc-check
mkdir -p $O
cores=$(nproc)
room=$(($(awk '/^MemTotal/ {print $2}' /proc/meminfo) / 300000))
JOBS=${JOBS:-$((cores < room ? cores : room))}
[ "$JOBS" -ge 1 ] || JOBS=1

PROGRAMS="survivalcheck npccheck walkcheck civiccheck aircheck editcheck flightcheck carcheck housecheck weathercheck posecheck namecheck planecheck opencheck rivercheck reliefcheck furnishcheck airbasecheck stagecheck"
start=$(date +%s)
if [ $BUILD = 1 ]; then
  for p in $PROGRAMS; do rm -f build/$p-rustc; done   # a build that fails must not pass on the last binary
  # (for a processor of the last ten years the programs are a tenth faster, and compute the same bits)
  ! grep -qw avx2 /proc/cpuinfo || ! grep -qw bmi2 /proc/cpuinfo || export FLAGS="${FLAGS:--C target-cpu=x86-64-v3}"
  JOBS=$((JOBS < 12 ? JOBS : 12)) EXAMPLES="$PROGRAMS" bash tools/build-rustc.sh > $O/build.txt 2>&1 || { grep -m5 -A9 '^error' $O/build.txt || tail -20 $O/build.txt; echo "FAIL build ($O/build.txt)"; exit 1; }
  echo "PASS build ($(($(date +%s) - start)) s)"
fi

# the runs, one a line: NAME PROGRAM [ARGUMENT ...]
runs() {
  local p k s
  for p in $(grep -o 'if part("[a-z]*")' world/survivalcheck/src/main.rs | cut -d'"' -f2); do echo "survival-$p survivalcheck $p"; done
  for p in $(grep -o 'if part("[a-z]*")' world/npccheck/src/main.rs | cut -d'"' -f2) straight flying; do echo "npc-$p npccheck $p"; done
  echo "walk-moves walkcheck moves"
  for k in $(seq 0 $(($(build/walkcheck-rustc part) - 1))); do echo "walk-$k walkcheck part $k"; done
  for k in $(seq 0 $(($(build/civiccheck-rustc part) - 1))); do echo "civic-$k civiccheck part $k"; done
  echo "air aircheck"
  echo "air-relief aircheck relief"
  echo "air-forest aircheck relief forest"
  for k in 0 1 2 3; do echo "air-roads-$k aircheck roads part $k"; echo "air-roads-forest-$k aircheck roads forest part $k"; done
  for k in $(seq 0 $(($(build/editcheck-rustc part) - 1))); do echo "edit-$k editcheck part $k"; done
  echo "stage stagecheck $(ls world/scenes/*.scene | tr '\n' ' ')"
  echo "edit-start editcheck check world/editcheck/start.txt"
  for p in flight car house weather pose name; do echo "$p ${p}check"; done
  for k in furniture lattice organic island-gate highway-junction country-junction gravel-junction track-junction; do echo "plane-$k planecheck $k"; done
  for k in 0 1 2; do echo "open-$k opencheck 2 $k"; done
  echo "rivers-isle rivercheck islecheck"
  for s in dead-signal ashfall mirelands; do echo "relief-$s reliefcheck settle $s 15"; echo "lakes-$s reliefcheck wet $s 12"; done
  echo "furnish furnishcheck 300 2 1"
  echo "furnish-forms furnishcheck forms"
  echo "airbase airbasecheck dead-signal"
}
for p in survivalcheck walkcheck civiccheck aircheck editcheck; do [ -x build/$p-rustc ] || { echo "no build/$p-rustc: build first (without --no-build)" >&2; exit 2; }; done
wanted() { local n=$1 w; shift; [ $# = 0 ] && return 0; for w in "$@"; do [[ "$n" == "$w"* ]] && return 0; done; return 1; }
touch $O/times.txt
runs | while read -r n rest; do
  if wanted "$n" "$@"; then t=$(awk -v n="$n" '$2 == n {print $1}' $O/times.txt); echo "${t:-999} $n $rest"; fi
done | sort -rn > $O/runs.txt
[ -s $O/runs.txt ] || { echo "no run is called $*" >&2; exit 2; }
if [ $LIST = 1 ]; then awk '{print $2, ($1 == 999 ? "" : $1 " s")}' $O/runs.txt; exit 0; fi

# what a run is made of: its program, its arguments and the files the programs read, with what FANG_... sets
FILES=$({ cat sounds/*.presets world/scenes/*.scene world/editcheck/start.txt tools/check-rustc.sh; env | grep '^FANG_' | sort; } | sha256sum | cut -c1-16)
(cd build && sha256sum $(for p in $PROGRAMS; do [ -x $p-rustc ] && echo $p-rustc; done)) | awk '{sub("-rustc$", "", $2); sub("^[*]", "", $2); print $2, substr($1, 1, 32)}' > $O/programs.txt
awk -v files=$FILES 'NR == FNR {sum[$1] = $2; next} {k = files " " sum[$3]; for (i = 3; i <= NF; i++) k = k " " $i; print $2 "\t" k}' $O/programs.txt $O/runs.txt > $O/keys.txt
touch $O/passed.txt
old=0
if [ $FRESH = 0 ]; then
  awk -F'\t' 'FILENAME == ARGV[1] {p[$0] = 1; next} FILENAME == ARGV[2] {k[$1] = $0; next} {split($0, w, " "); if (!(k[w[2]] in p)) print}' $O/passed.txt $O/keys.txt $O/runs.txt > $O/runs.new
  old=$(($(wc -l < $O/runs.txt) - $(wc -l < $O/runs.new)))
  mv $O/runs.new $O/runs.txt
  [ $old = 0 ] || echo "$old runs left out: they passed before with the same program and files (--fresh runs them)"
  if [ ! -s $O/runs.txt ]; then echo "total $(($(date +%s) - start)) s"; echo "ALL PASS"; exit 0; fi
fi

one() { # DIRECTORY SECONDS NAME PROGRAM [ARGUMENT ...]
  local o=$1 n=$3 bin=build/$4-rustc t rc; t=$(date +%s); shift 4
  timeout 900 $bin "$@" > $o/$n.txt 2>&1 < /dev/null; rc=$?
  t=$(($(date +%s) - t))
  if [ $rc = 0 ] && ! grep -q "^FAIL" $o/$n.txt; then echo "$t $n PASS" > $o/$n.end
  else echo "$t $n FAIL" > $o/$n.end; echo "FAIL $n ($t s, exit $rc): $(grep -m1 "^FAIL" $o/$n.txt || tail -1 $o/$n.txt)"; fi
}
export -f one
rm -f $O/*.end
sed "s#^#$O #" $O/runs.txt | xargs -P $JOBS -L 1 bash -c 'one "$@"' _
# what passed now, by what it was made of (one line a run: the newest; a run that failed has none)
cat $O/*.end | awk -F'\t' 'FILENAME == ARGV[1] {k[$1] = $0; next} FILENAME == "-" {split($0, w, " "); if (w[3] == "PASS") print k[w[2]]; ran[w[2]] = 1; next} !($1 in ran)' $O/keys.txt - $O/passed.txt > $O/passed.new
mv $O/passed.new $O/passed.txt
# (what did not run this time keeps its time)
cat $O/*.end | awk 'NR == FNR {t[$2] = $1; next} !($2 in t) {print $1, $2} END {for (n in t) print t[n], n}' - $O/times.txt | sort -rn > $O/times.new
mv $O/times.new $O/times.txt
all=$(wc -l < $O/runs.txt); good=$(cat $O/*.end | grep -c " PASS$")
echo "$good of $all runs passed, $(cat $O/*.end | awk '{s += $1} END {print s}') s of work, $JOBS at once; the longest: $(sort -rn $O/*.end | head -3 | awk '{printf "%s%s %s s", (NR > 1 ? ", " : ""), $2, $1}')"
echo "total $(($(date +%s) - start)) s"
if [ "$good" = "$all" ]; then echo "ALL PASS"; else echo "FAILED (see $O/)"; exit 1; fi
