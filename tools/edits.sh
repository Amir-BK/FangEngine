#!/bin/bash
# Checks an edit file of the world (FANG_EDITS, docs/design/edits.md) or lists what can be removed somewhere (world/editcheck).
# Usage (Git Bash on Windows, or Linux):
#   bash tools/edits.sh check FILE                          what each edit does; exit 0 clean, 1 warnings, 2 the file is wrong
#   bash tools/edits.sh things SEED grid|organic X Y R      what can be removed within R of (X, Y), nearest first
#   bash tools/edits.sh things SEED grid|organic X Y R rooms    the rooms of the houses there: corners, doors, windows, furniture
#   bash tools/edits.sh                                     the self-check
# Houses as well: `remove house X Y` and `place house small|medium|large X Y`; the check warns of one on a road, in water, on steep ground or on another.
# Furniture: `remove sofa X Y [floor N]` (the names are `things ... rooms`'s), `remove furniture X Y [floor N]` and
# `place sofa X Y [floor N] [turn D] [wide W] [deep D] [high H] [look N]` (`up U` for a table-lamp, picture or mirror).
# `relief` as a last word turns the mountain layer on. Builds build/editcheck-rustc first when it is missing or older than the sources.
[ "$1" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
args=("$@")
# the file of `check`, given from where the caller stands, as a full path
if [ "${1:-}" = check ] && [ -n "${2:-}" ]; then
  f=$2
  case $f in [A-Za-z]:*) f=$(echo "$f" | tr '\\' '/') ;; /*) ;; *) f=$PWD/$f ;; esac
  args[1]=$f
fi
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  # Git Bash: the same script inside the WSL distro, with the paths as it sees them
  to_wsl() {
    local p=$1 d
    case $p in [A-Za-z]:*) ;; *) p=$(cygpath -m "$p") ;; esac
    d=$(echo "${p:0:1}" | tr 'A-Z' 'a-z')
    echo "/mnt/$d${p:2}"
  }
  if [ "${1:-}" = check ] && [ -n "${2:-}" ]; then args[1]=$(to_wsl "${args[1]}"); fi
  script=$(to_wsl "$P/tools/edits.sh")
  export MSYS_NO_PATHCONV=1
  exec wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash -l "$script" ${args[@]+"${args[@]}"}
fi
cd "$P"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
B=build/editcheck-rustc
. tools/crates.sh
if [ ! -x $B ] || [ -n "$(find fang $(for c in worldgen worldlib flightlib gamerules_rs survival editcheck; do crate_dir $c; done) -name '*.rs' -newer $B -print -quit)" ]; then
  mkdir -p build
  EXAMPLES=editcheck bash tools/build-rustc.sh > build/edits-build.txt 2>&1 || { tail -30 build/edits-build.txt >&2; echo "build FAILED" >&2; exit 2; }
fi
exec $B ${args[@]+"${args[@]}"}
