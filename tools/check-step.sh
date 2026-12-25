#!/bin/bash
# Checks the step on foot that the multiplayer server and its clients share (worldlib's walker.rs): world/stepcheck walks figures through streets,
# houses, surf and sea in both kinds of world, rides cars, boats, bicycles, the An-2 and the helicopter there (ride.rs), keeps the cars and bicycles of a
# shared world there (fleet.rs: the same lists whatever was made first, getting in, out and against them), and four builds of it have to print the same text to the last bit of every step: the Rattle
# compiler -O3 (the server's side), rustc for Linux, for Windows and for the browser (wasm, run by node). Two minutes, builds included.
#   bash tools/check-step.sh              build and check
#   bash tools/check-step.sh --no-build   check the programs already in build/step/
# Git Bash on Windows (the compilers are in the WSL distro `rattle`); on Linux without the Windows build.
[ "${1:-}" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
O=build/step
mkdir -p "$O"
if [ "${1:-}" = parts ]; then # the Linux half, called by this script
  . tools/crates.sh
  export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
  case $2 in
    rattle) EXAMPLES=stepcheck OUT_SUFFIX=-o3 bash tools/build.sh -O3 && mv -f build/stepcheck-o3 "$O/stepcheck-rattle" ;;
    run) "$O/stepcheck-$3" > "$O/$3.txt" ;;
    *)
      T=$(mktemp -d)
      trap 'rm -rf "$T"' EXIT
      F="--edition 2021 -O -D warnings -L dependency=$T"
      out="$O/stepcheck-$2"
      case $2 in
        web) F="$F --target wasm32-wasip1"; out="$O/stepcheck-web.wasm" ;; # (a name of its own: rustc names its temporary files after it, beside those of stepcheck.exe)
        windows) F="$F --target x86_64-pc-windows-gnu -C target-feature=+crt-static"; out="$O/stepcheck.exe" ;;
      esac
      E=""
      for c in fang worldgen flightlib gamerules_rs survival worldlib; do
        src=$(crate_dir $c)/src; [ $c = fang ] && src=fang/src
        rustc $F -A dead_code --crate-type rlib --crate-name $c $E -o "$T/lib$c.rlib" $src/lib.rs || exit 1
        E="$E --extern $c=$T/lib$c.rlib"
      done
      rustc $F $E -o "$out" world/stepcheck/src/main.rs ;;
  esac
  exit $?
fi
BUILDS="rattle rustc web"
WIN=0
if [ "$(uname -s)" != Linux ]; then WIN=1; BUILDS="$BUILDS windows"; fi
lin() { if [ $WIN = 1 ]; then bash tools/wsl.sh tools/check-step.sh "$@"; else bash tools/check-step.sh "$@"; fi; }
if [ "${1:-}" != --no-build ]; then
  rm -f $O/stepcheck*
  pids=""
  for b in $BUILDS; do lin parts $b > "$O/build-$b.txt" 2>&1 & pids="$pids $b:$!"; done
  for p in $pids; do wait "${p#*:}" || { echo "FAIL the build ${p%:*}"; tail -20 "$O/build-${p%:*}.txt"; failed=1; }; done
  [ -z "${failed:-}" ] || exit 1
fi
status=0
rm -f $O/rattle.txt $O/rustc.txt $O/web.txt $O/windows.txt
pids=""
for b in $BUILDS; do
  case $b in
    web) node tools/run-wasm.mjs "$O/stepcheck-web.wasm" > "$O/web.txt" & ;;
    windows) "$O/stepcheck.exe" | tr -d '\r' > "$O/windows.txt" & ;;
    *) lin parts run $b & ;;
  esac
  pids="$pids $!"
done
for p in $pids; do wait $p || status=1; done
cat "$O/rustc.txt"
for b in $BUILDS; do
  if grep -q '^ALL PASS' "$O/$b.txt" && cmp -s "$O/$b.txt" "$O/rustc.txt"; then echo "PASS $b: the same text"; else echo "FAIL $b: another text"; diff "$O/rustc.txt" "$O/$b.txt" | head -6; status=1; fi
done
echo "sha256 $(sha256sum < "$O/rustc.txt" | cut -d' ' -f1)"
if [ $status = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $status
