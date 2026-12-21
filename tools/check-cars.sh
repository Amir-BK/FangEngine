#!/bin/bash
# Builds examples/carcheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). carcheck drives the real game
# (worldlib's Game with the cars of FANG_CARS=1) with synthetic input: the parked cars round the spawn, the walk to one, getting in, the street,
# the stop against a house, a parked car and a lake, getting out, and the car still there afterwards. The texts are build/cars/check-{rustc,dev,o3}.txt.
# The three builds' `carcheck golden` outputs (the car model and a scripted drive as f64 bits) must be identical too; where node and the original
# game are reachable, tools/golden/cars.mjs compares them with the JavaScript (run it on the Windows side).
#   bash tools/check-cars.sh            build and check
#   bash tools/check-cars.sh --no-build check the binaries already in build/
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-cars.sh $*"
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
O=build/cars
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  EXAMPLES=carcheck bash tools/build-rustc.sh 2>&1 | grep -E '^(error|warning)' -A7 || true
  EXAMPLES=carcheck bash tools/build.sh 2>&1 | grep -i -E '^(error|warning)' -A7 || true
  EXAMPLES=carcheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 2>&1 | grep -i -E '^(error|warning)' -A7 || true
fi
status=0
for v in rustc dev o3; do
  case $v in rustc) bin=build/carcheck-rustc ;; dev) bin=build/carcheck ;; o3) bin=build/carcheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  if "$bin" > "$O/check-$v.txt"; then :; else status=1; fi
  "$bin" golden > "$O/golden-$v.txt" || status=1
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
cat "$O/check-rustc.txt"
for kind in check golden; do
  H=$(sha256sum "$O/$kind-rustc.txt" | cut -d' ' -f1)
  for v in dev o3; do
    if [ "$(sha256sum "$O/$kind-$v.txt" | cut -d' ' -f1)" = "$H" ]; then
      echo "$kind: $v text identical to rustc"
    else
      echo "$kind: $v text DIFFERS from rustc" >&2
      diff "$O/$kind-rustc.txt" "$O/$kind-$v.txt" | head -20 >&2 || true
      status=1
    fi
  done
  echo "$kind sha256 $H"
done
grep -q '^ALL PASS$' "$O/check-rustc.txt" || status=1
if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
