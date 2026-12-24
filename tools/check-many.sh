#!/bin/bash
# Builds world/manycheck three ways (rustc -D warnings, the Rattle compiler dev build, the Rattle compiler -O3), runs the three and requires:
# every line PASS ("ALL PASS" last, exit status 0), and the printed text identical between the builds (same sha256). manycheck keeps a world
# for several eyes (World::for_many: a server's chunks) with the survival game's settings and compares it with the ring made for one:
# the same walls, doors, heights and water, nothing built twice, doors left as they were, and chunks and caches within bounds. The texts
# are build/many/check-{rustc,dev,o3}.txt. About two minutes, builds included.
#   bash tools/check-many.sh            build and check
#   bash tools/check-many.sh --rustc    the rustc build only (an agent does not run the Rattle compiler)
#   bash tools/check-many.sh --no-build check the binaries already in build/
# Run from Git Bash on Windows (the compilers are in the WSL distro `rattle`, as for tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
  export MSYS_NO_PATHCONV=1
  wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -lc "bash $lp/tools/check-many.sh $*"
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
O=build/many
mkdir -p "$O"
if [ $BUILD = 1 ]; then
  # side by side: only the rustc build writes libraries into build/, the others use folders of their own
  for v in $BUILDS; do
    case $v in
      rustc) EXAMPLES=manycheck bash tools/build-rustc.sh > "$O/build-$v.txt" 2>&1 & ;;
      dev) EXAMPLES=manycheck bash tools/build.sh > "$O/build-$v.txt" 2>&1 & ;;
      o3) EXAMPLES=manycheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 > "$O/build-$v.txt" 2>&1 & ;;
    esac
    made="${made:-} $v:$!"
  done
  # never go on with the program of an earlier build
  failed=0
  for m in $made; do
    wait "${m#*:}" || { echo "build ${m%:*} FAILED" >&2; tail -30 "$O/build-${m%:*}.txt" >&2; failed=1; }
  done
  [ $failed = 0 ] || exit 1
fi
status=0
for v in $BUILDS; do
  case $v in rustc) bin=build/manycheck-rustc ;; dev) bin=build/manycheck ;; o3) bin=build/manycheck-o3 ;; esac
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
