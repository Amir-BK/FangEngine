#!/bin/bash
# Compile one probe with Rattle AND with rustc, run both, compare stdout.
# Usage (from Git Bash):
#   MSYS_NO_PATHCONV=1 wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/probes/run.sh <name>
# Reads /mnt/d/Rattlesnake/probes/<name>.rs. Optional <name>.stdin is fed to both binaries.
# Both binaries get the same args: "alpha beta". Each run is capped at 20 s.
# No set -e on purpose: a Rattle rejection must not stop the rustc half.

NAME=$1
if [ -z "$NAME" ]; then echo "usage: run.sh <name>"; exit 2; fi
D=/mnt/d/Rattlesnake/probes
R=/root/rattle/rattle
L=$R/library
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

# Strip CRs so a Windows checkout can't look like a Rattle rejection.
tr -d '\r' < "$D/$NAME.rs" > "$W/main.rs"
STDIN_FILE=$D/$NAME.stdin
[ -f "$STDIN_FILE" ] || STDIN_FILE=/dev/null

echo "===== probe: $NAME"

# ---- Rattle compile
t0=$(date +%s%3N)
"$R/build/rattle" build --unproved --crate-name probe --output "$W/probe" \
  --library-crates core,os,access,heap,global,alloc,std \
  core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
  heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
  alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
  probe=$W/main.rs,core,std > "$W/rattle.log" 2>&1
rc=$?
t1=$(date +%s%3N)
RATTLE_MS=$((t1 - t0))
if [ $rc -eq 0 ]; then
  echo "rattle: COMPILE OK (${RATTLE_MS} ms)"
  RATTLE_BUILT=1
else
  echo "rattle: COMPILE FAILED rc=$rc (${RATTLE_MS} ms)"
  head -n 8 "$W/rattle.log" | sed 's/^/  | /'
  RATTLE_BUILT=0
fi

# ---- rustc compile (reference)
t0=$(date +%s%3N)
bash -lc "RUSTUP_TOOLCHAIN=nightly-2026-08-15 rustc --edition 2024 -O -o '$W/probe-rustc' '$W/main.rs'" > "$W/rustc.log" 2>&1
rc=$?
t1=$(date +%s%3N)
RUSTC_MS=$((t1 - t0))
if [ $rc -eq 0 ]; then
  echo "rustc:  COMPILE OK (${RUSTC_MS} ms)"
  RUSTC_BUILT=1
else
  echo "rustc:  COMPILE FAILED rc=$rc (${RUSTC_MS} ms) -- probe bug, not Rattle"
  grep -v '^\s*$' "$W/rustc.log" | head -n 8 | sed 's/^/  | /'
  RUSTC_BUILT=0
fi

# ---- run Rattle binary
R_EXIT=NA
if [ $RATTLE_BUILT -eq 1 ]; then
  timeout 20 "$W/probe" alpha beta < "$STDIN_FILE" > "$W/rattle.out" 2> "$W/rattle.err"
  R_EXIT=$?
  echo "rattle run: exit=$R_EXIT"
  echo "--- rattle stdout:"
  sed 's/^/  | /' "$W/rattle.out"
  if [ -s "$W/rattle.err" ]; then
    echo "--- rattle stderr (first 5):"
    head -n 5 "$W/rattle.err" | sed 's/^/  ! /'
  fi
fi

# ---- run rustc binary
X_EXIT=NA
if [ $RUSTC_BUILT -eq 1 ]; then
  timeout 20 "$W/probe-rustc" alpha beta < "$STDIN_FILE" > "$W/rustc.out" 2> "$W/rustc.err"
  X_EXIT=$?
  echo "rustc run:  exit=$X_EXIT"
  if [ $RATTLE_BUILT -eq 0 ]; then
    echo "--- rustc stdout:"
    sed 's/^/  | /' "$W/rustc.out"
  fi
  if [ -s "$W/rustc.err" ]; then
    echo "--- rustc stderr (first 5):"
    head -n 5 "$W/rustc.err" | sed 's/^/  ! /'
  fi
fi

# ---- compare
if [ $RATTLE_BUILT -eq 1 ] && [ $RUSTC_BUILT -eq 1 ]; then
  if cmp -s "$W/rattle.out" "$W/rustc.out"; then
    echo "stdout: MATCH (exit rattle=$R_EXIT rustc=$X_EXIT)"
  else
    echo "stdout: DIFFER (exit rattle=$R_EXIT rustc=$X_EXIT)"
    echo "--- diff rattle(<) vs rustc(>):"
    diff "$W/rattle.out" "$W/rustc.out" | head -n 30 | sed 's/^/  /'
  fi
elif [ $RATTLE_BUILT -eq 0 ]; then
  echo "stdout: NO RATTLE BINARY (rattle rejected)"
fi
echo "===== end $NAME"
