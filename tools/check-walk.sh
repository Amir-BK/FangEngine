#!/bin/bash
# Builds examples/walkcheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). walkcheck drives the real game
# (worldlib's Game with the walk-in houses of FANG_HOUSES=1) with synthetic input: houses of the grid and organic towns, in at the front door,
# into every room, up the stairs and out again, with the walls, the heights and the camera checked from the plan each frame, a horde round the
# figure, that no house stays closed, and the parked cars. The texts are build/walk/check-{rustc,dev,o3}.txt. About a minute.
#   bash tools/check-walk.sh            build and check
#   bash tools/check-walk.sh --rustc    the rustc build only (an agent does not run the Rattle compiler)
#   bash tools/check-walk.sh --no-build check the binaries already in build/
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-walk.sh $*"
  exit $?
fi
BUILD=1
BUILDS="rustc dev o3"
for a in "$@"; do
  case $a in
    --no-build) BUILD=0 ;;
    --rustc) BUILDS="rustc" ;;
    *) echo "usage: $0 [--rustc] [--no-build]" >&2; exit 2 ;;
  esac
done
cd "$P"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/walk
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  for v in $BUILDS; do
    ok=1
    case $v in
      rustc) EXAMPLES=walkcheck bash tools/build-rustc.sh > "$O/build-$v.txt" 2>&1 || ok=0 ;;
      dev) EXAMPLES=walkcheck bash tools/build.sh > "$O/build-$v.txt" 2>&1 || ok=0 ;;
      o3) EXAMPLES=walkcheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 > "$O/build-$v.txt" 2>&1 || ok=0 ;;
    esac
    # never go on with the program of an earlier build
    if [ $ok = 0 ]; then echo "build $v FAILED" >&2; tail -30 "$O/build-$v.txt" >&2; exit 1; fi
  done
fi
status=0
for v in $BUILDS; do
  case $v in rustc) bin=build/walkcheck-rustc ;; dev) bin=build/walkcheck ;; o3) bin=build/walkcheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  "$bin" > "$O/check-$v.txt" &   # side by side: they do not depend on each other
  pids="${pids:-} $!"
done
for p in $pids; do wait "$p" || status=1; done
for v in $BUILDS; do
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
cat "$O/check-rustc.txt"
H=$(sha256sum "$O/check-rustc.txt" | cut -d' ' -f1)
for v in $BUILDS; do
  [ $v = rustc ] && continue
  if [ "$(sha256sum "$O/check-$v.txt" | cut -d' ' -f1)" = "$H" ]; then
    echo "check: $v text identical to rustc"
  else
    echo "check: $v text DIFFERS from rustc" >&2
    diff "$O/check-rustc.txt" "$O/check-$v.txt" | head -20 >&2 || true
    status=1
  fi
done
echo "check sha256 $H"
grep -q '^ALL PASS$' "$O/check-rustc.txt" || status=1
if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
