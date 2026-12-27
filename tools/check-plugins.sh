#!/bin/bash
# Checks the crates that other games can take as packages (docs/design/plugins.md): each one is copied out with what its rattlebell.json names and nothing else,
# the first rust block of its README is compiled and has to print what the README says (its first text block), and its programs in bins/ run.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-plugins.sh [--bell] [NAME ...]     15 s
#   --bell   also `bell check`, which proves every package memory-safe with rattlebell's compiler: 2 min, needs bell (https://rattlebell.com) and the network
# The pictures and sounds of the programs are left in build/plugins/.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
. tools/crates.sh
BELL=0; [ "$1" = "--bell" ] && { BELL=1; shift; }
NAMES=${*:-"fang rattlib fangsynth flightlib worldgen"}
P=$PWD
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p build/plugins
dir() { if [ -d "$P/$1" ]; then echo "$1"; else crate_dir "$1"; fi; }
needs() { sed -n 's/^ *"\([a-z_]*\)": { "path".*/\1/p' "$P/$(dir "$1")/rattlebell.json"; }
block() { awk -v k="$2" '$0=="```" && on {exit} on {print} $0=="```" k {on=1}' "$1"; }
# at the same places as here, so that the paths between them hold
for n in fang $NAMES; do mkdir -p "$W/$(dir "$n")"; cp -r "$P/$(dir "$n")/." "$W/$(dir "$n")/"; done

lib() {   # NAME: its rlib in $W/lib
  local d
  local x=""
  for d in $(needs "$1"); do x="$x --extern $d=$W/lib/lib$d.rlib"; done
  rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name "$1" -L "$W/lib" $x -o "$W/lib/lib$1.rlib" "$W/$(dir "$1")/src/lib.rs"
}
one() {
  local n=$1 d x b f
  local at=$W/$(dir "$n")
  for f in README.md LICENSE rattlebell.json; do [ -f "$at/$f" ] || { echo "FAIL $n: no $f"; return 1; }; done
  [ "$n" = fang ] || lib "$n" || { echo "FAIL $n: does not build by itself"; return 1; }
  x="--extern $n=$W/lib/lib$n.rlib"
  for d in $(needs "$n"); do x="$x --extern $d=$W/lib/lib$d.rlib"; done
  if [ -d "$at/bins" ]; then
    mkdir -p "$W/run-$n"
    block "$at/README.md" rust > "$W/$n-readme.rs"
    block "$at/README.md" text > "$W/$n-readme.txt"
    [ -s "$W/$n-readme.rs" ] && [ -s "$W/$n-readme.txt" ] || { echo "FAIL $n: its README has no program or no output"; return 1; }
    rustc --edition 2021 -O -L "$W/lib" $x -o "$W/$n-readme" "$W/$n-readme.rs" || { echo "FAIL $n: the program in its README does not compile"; return 1; }
    (cd "$W/run-$n" && "$W/$n-readme") > "$W/$n-out.txt"
    diff "$W/$n-readme.txt" "$W/$n-out.txt" || { echo "FAIL $n: its README says < and the program prints >"; return 1; }
    for b in "$at"/bins/*/; do
      b=$(basename "$b")
      rustc --edition 2021 -O -D warnings -L "$W/lib" $x -o "$W/$n-$b" "$at/bins/$b/src/main.rs" || { echo "FAIL $n: $b does not compile"; return 1; }
      (cd "$W/run-$n" && "$W/$n-$b") > "$P/build/plugins/$b.txt" || { echo "FAIL $n: $b"; return 1; }
    done
    [ -n "$(ls "$W/run-$n")" ] || { echo "FAIL $n: its programs wrote no file"; return 1; }
    cp "$W/run-$n"/* "$P/build/plugins/"
  fi
  echo "PASS $n by itself$([ -d "$at/bins" ] && echo ", its README and $(ls "$at/bins" | tr '\n' ' ')")"
}
proof() {
  local s=$SECONDS
  if (cd "$W/$(dir "$1")" && bell install && bell check) > "build/plugins/bell-$1.txt" 2>&1; then echo "PASS bell check $1 ($((SECONDS - s)) s)"
  else echo "FAIL bell check $1 (build/plugins/bell-$1.txt)"; tail -5 "build/plugins/bell-$1.txt"; return 1; fi
}
mkdir -p "$W/lib"
lib fang || exit 1
PIDS=()
for n in $NAMES; do one "$n" & PIDS+=($!); done
if [ $BELL = 1 ]; then
  export PATH=/root/.local/bin:$PATH RATTLEBELL_UPDATE_NOTICE=off RATTLEBELL_ANIMATION=off
  command -v bell > /dev/null || { echo "FAIL there is no bell here"; exit 1; }
  for n in $NAMES; do proof "$n" & PIDS+=($!); done
fi
rc=0
for p in "${PIDS[@]}"; do wait "$p" || rc=1; done
exit $rc
