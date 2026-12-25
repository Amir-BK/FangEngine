#!/bin/bash
# Builds world/aircheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). aircheck drives the real game
# (worldlib's Game, with the An-2) with synthetic input on the real airfields of the first three seeds: the plane parked for 60 s, the scripted
# take-off (centre line, lift-off before the end of the strip, 90 s of flight), a crash into the hangar and one into the control tower. The result texts are
# build/air/check-{rustc,dev,o3}.txt. The same run with the mountain layer on (`aircheck relief`, which also checks that chunk borders in the ranges
# agree bit for bit) is required to pass too, with the same text from the three builds: build/air/check-relief-{rustc,dev,o3}.txt.
# `aircheck roads` (islands with their own roads, where the airfields are fenced compounds: parked, taxi, take-off both ways and the circuit)
# is run by the rustc and -O3 builds: build/air/check-roads-{rustc,o3}.txt. So are both with the tall trees (`relief forest`, `roads forest`).
# The two on roads take longest: each runs as four processes (`part 0` to `part 3`, a seed each and the mountain), put together in their order.
#   bash tools/check-air.sh            build and check
#   bash tools/check-air.sh --no-build check the binaries already in build/
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-air.sh $*"
  exit $?
fi
BUILD=1
for a in "$@"; do
  case $a in
    --no-build) BUILD=0 ;;
    *) echo "usage: $0 [--no-build]" >&2; exit 2 ;;
  esac
done
cd "$P"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/air
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  rm -f build/aircheck-rustc build/aircheck build/aircheck-o3   # a failed build must show as "missing", not check the old binary
  EXAMPLES=aircheck bash tools/build-rustc.sh 2>&1 | grep -E '^(error|warning)' -A7 || true
  EXAMPLES=aircheck bash tools/build.sh 2>&1 | grep -i -E '^(error|warning)' -A7 || true
  EXAMPLES=aircheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 2>&1 | grep -i -E '^(error|warning)' -A7 || true
fi
status=0
# Every run is a process of its own with one thread, and none measures time: they all go at once, and are read below.
for v in rustc dev o3; do
  case $v in rustc) bin=build/aircheck-rustc ;; dev) bin=build/aircheck ;; o3) bin=build/aircheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
done
declare -A run
for v in rustc dev o3; do
  case $v in rustc) bin=build/aircheck-rustc ;; dev) bin=build/aircheck ;; o3) bin=build/aircheck-o3 ;; esac
  "$bin" > "$O/check-$v.txt" & run[$v]=$!
  "$bin" relief > "$O/check-relief-$v.txt" & run[relief-$v]=$!
  if [ $v != dev ]; then
    "$bin" relief forest > "$O/check-forest-$v.txt" & run[forest-$v]=$!
    for p in 0 1 2 3; do
      "$bin" roads part $p > "$O/part-roads-$v-$p.txt" & run[roads-$v-$p]=$!
      "$bin" roads forest part $p > "$O/part-roads-forest-$v-$p.txt" & run[roads-forest-$v-$p]=$!
    done
  fi
done
for k in "${!run[@]}"; do
  wait "${run[$k]}" || { echo "$k: exit status $?" >&2; status=1; }
done
for v in rustc o3; do
  for k in roads roads-forest; do
    cat "$O/part-$k-$v-"[0-3].txt | grep -v '^ALL PASS$' > "$O/check-$k-$v.txt" || true
    if [ "$(cat "$O/part-$k-$v-"[0-3].txt | grep -c '^ALL PASS$')" = 4 ]; then echo "ALL PASS" >> "$O/check-$k-$v.txt"; fi
  done
done
for v in rustc dev o3; do
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
# the same checks with the mountain layer on (`aircheck relief`, FANG_RELIEF=1 in the hosts), plus the seams between chunks in the ranges
for v in rustc dev o3; do
  echo "== relief $v: $(grep -c '^PASS' "$O/check-relief-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-relief-$v.txt") FAIL"
done
grep -E '^(FAIL|PASS s1)' "$O/check-relief-rustc.txt" || true
HR=$(sha256sum "$O/check-relief-rustc.txt" | cut -d' ' -f1)
for v in dev o3; do
  if [ "$(sha256sum "$O/check-relief-$v.txt" | cut -d' ' -f1)" != "$HR" ]; then
    echo "relief $v text DIFFERS from rustc" >&2
    diff "$O/check-relief-rustc.txt" "$O/check-relief-$v.txt" >&2 || true
    status=1
  fi
done
grep -q '^ALL PASS$' "$O/check-relief-rustc.txt" || status=1
# and among the tall branching trees (`aircheck relief forest`, worldvk's with the richer look): the climb-outs and approaches are clear
echo "== forest: $(tail -1 "$O/check-forest-rustc.txt")"
grep '^FAIL' "$O/check-forest-rustc.txt" || true
grep -q '^ALL PASS$' "$O/check-forest-rustc.txt" && cmp "$O/check-forest-rustc.txt" "$O/check-forest-o3.txt" || status=1
# and both together, as in the game
echo "== roads and forest: $(tail -1 "$O/check-roads-forest-rustc.txt")"
grep '^FAIL' "$O/check-roads-forest-rustc.txt" || true
grep -q '^ALL PASS$' "$O/check-roads-forest-rustc.txt" && cmp "$O/check-roads-forest-rustc.txt" "$O/check-roads-forest-o3.txt" || status=1
# the airfields' compounds on islands with their own roads (`aircheck roads`)
echo "== roads: $(tail -1 "$O/check-roads-rustc.txt")"
grep '^FAIL' "$O/check-roads-rustc.txt" || true
grep -q '^ALL PASS$' "$O/check-roads-rustc.txt" && cmp "$O/check-roads-rustc.txt" "$O/check-roads-o3.txt" || status=1
cat "$O/check-rustc.txt"
H=$(sha256sum "$O/check-rustc.txt" | cut -d' ' -f1)
for v in dev o3; do
  if [ "$(sha256sum "$O/check-$v.txt" | cut -d' ' -f1)" = "$H" ]; then
    echo "$v text identical to rustc"
  else
    echo "$v text DIFFERS from rustc" >&2
    diff "$O/check-rustc.txt" "$O/check-$v.txt" >&2 || true
    status=1
  fi
done
grep -q '^ALL PASS$' "$O/check-rustc.txt" || status=1
echo "sha256 $H"
echo "with the mountain layer on: $(tail -1 "$O/check-relief-rustc.txt"), all three builds the same text, sha256 $HR"
if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
