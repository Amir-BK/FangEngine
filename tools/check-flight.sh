#!/bin/bash
# Builds examples/flightcheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three
# and requires: every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256).
# The result texts are build/flight/check-{rustc,dev,o3}.txt.
#   bash tools/check-flight.sh            build and check
#   bash tools/check-flight.sh --no-build check the binaries already in build/
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-flight.sh $*"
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
O=build/flight
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  rm -f build/flightcheck-rustc build/flightcheck build/flightcheck-o3   # a failed build must show as "missing", not check the old binary
  BINS=flightcheck bash tools/build-flight.sh all 2>&1 | grep -v '^note' || true
fi
status=0
for v in rustc dev o3; do
  case $v in rustc) bin=build/flightcheck-rustc ;; dev) bin=build/flightcheck ;; o3) bin=build/flightcheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  if "$bin" > "$O/check-$v.txt"; then :; else status=1; fi
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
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
if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
