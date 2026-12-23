#!/bin/bash
# Builds world/aircheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). aircheck drives the real game
# (worldlib's Game, with the An-2) with synthetic input on the real airfields of the first three seeds: the plane parked for 60 s, the scripted
# take-off (centre line, lift-off before the end of the strip, 90 s of flight), a crash into the hangar and one into the control tower. The result texts are
# build/air/check-{rustc,dev,o3}.txt. The same run with the mountain layer on (`aircheck relief`, which also checks that chunk borders in the ranges
# agree bit for bit) is required to pass too, with the same text from the three builds: build/air/check-relief-{rustc,dev,o3}.txt.
# `aircheck roads` (islands with their own roads, where the airfields are fenced compounds: parked, taxi and take-off both ways past the fence)
# is run by the rustc and -O3 builds: build/air/check-roads-{rustc,o3}.txt.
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
for v in rustc dev o3; do
  case $v in rustc) bin=build/aircheck-rustc ;; dev) bin=build/aircheck ;; o3) bin=build/aircheck-o3 ;; esac
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  if "$bin" > "$O/check-$v.txt"; then :; else status=1; fi
  echo "== $v: $(grep -c '^PASS' "$O/check-$v.txt") PASS, $(grep -c '^FAIL' "$O/check-$v.txt") FAIL"
done
# the same checks with the mountain layer on (`aircheck relief`, FANG_RELIEF=1 in the hosts), plus the seams between chunks in the ranges
for v in rustc dev o3; do
  case $v in rustc) bin=build/aircheck-rustc ;; dev) bin=build/aircheck ;; o3) bin=build/aircheck-o3 ;; esac
  if "$bin" relief > "$O/check-relief-$v.txt"; then :; else status=1; fi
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
build/aircheck-rustc relief forest > "$O/check-forest-rustc.txt" & build/aircheck-o3 relief forest > "$O/check-forest-o3.txt" & wait
echo "== forest: $(tail -1 "$O/check-forest-rustc.txt")"
grep '^FAIL' "$O/check-forest-rustc.txt" || true
grep -q '^ALL PASS$' "$O/check-forest-rustc.txt" && cmp "$O/check-forest-rustc.txt" "$O/check-forest-o3.txt" || status=1
# the airfields' compounds on islands with their own roads (`aircheck roads`)
build/aircheck-rustc roads > "$O/check-roads-rustc.txt" & build/aircheck-o3 roads > "$O/check-roads-o3.txt" & wait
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
