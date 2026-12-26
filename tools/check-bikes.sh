#!/bin/bash
# Builds world/bikecheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). bikecheck checks the
# bicycles (docs/design/vehicles.md, V2): where they stand, the numbers of the step, the same ride at three rates of frames, coming off,
# getting on and off and survival's rider. The texts are build/bikes/check-{rustc,dev,o3}.txt.
#   bash tools/check-bikes.sh            build and check
#   bash tools/check-bikes.sh --no-build check the binaries already in build/
# While working: build/bikecheck-rustc ride   (only how they are ridden, not where they stand: some seconds)
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
[ "${1:-}" = "--help" ] && { sed -n '2,10p' "$0"; exit 0; }
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-bikes.sh $*"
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
O=build/bikes
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  EXAMPLES=bikecheck bash tools/build-rustc.sh 2>&1 | grep -E '^(error|warning)' -A7 || true
  EXAMPLES=bikecheck bash tools/build.sh 2>&1 | grep -i -E '^(error|warning)' -A7 || true
  EXAMPLES=bikecheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 2>&1 | grep -i -E '^(error|warning)' -A7 || true
fi
status=0
# (the three at once: each takes one processor for a minute and a half)
for v in rustc dev o3; do
  case $v in rustc) bin=build/bikecheck-rustc ;; dev) bin=build/bikecheck ;; o3) bin=build/bikecheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  { if "$bin" > "$O/check-$v.txt"; then echo 0; else echo 1; fi > "$O/exit-$v"; } &
done
wait
for v in rustc dev o3; do
  [ "$(cat "$O/exit-$v")" = 0 ] || status=1
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
cat "$O/check-rustc.txt"
H=$(sha256sum "$O/check-rustc.txt" | cut -d' ' -f1)
for v in dev o3; do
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
