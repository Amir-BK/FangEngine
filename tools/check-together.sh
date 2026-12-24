#!/bin/bash
# Checks walking together (world/netplay, worldlib's led.rs and company.rs) against the proved multiplayer server: world/netwalk's eight scripted
# players, with 100 ms of delay and 40 of unevenness each way: prediction, the others' figures, two in one house, cheats, broken lines. 70 seconds.
#   bash tools/check-together.sh [DELAY UNEVENNESS]   in milliseconds; after tools/build-server.sh
#   bash tools/check-together.sh --build              only build/together/netwalk, which tools/check-online.mjs asks for ways
# Linux; from Git Bash through tools/wsl.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
[ "${1:-}" = --build ] || [ -x build/worldserver ] || { echo "error: no build/worldserver: run tools/build-server.sh first" >&2; exit 1; }
. tools/crates.sh
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/together
mkdir -p "$O"
T=$(mktemp -d)
server=""
trap 'rm -rf "$T"; [ -z "$server" ] || kill $server 2>/dev/null' EXIT
F="--edition 2021 -O -D warnings -L dependency=$T"
E=""
for c in fang worldgen flightlib survival worldlib wire_rs fangnet netplay; do
  case $c in fang | fangnet) src=$c ;; *) src=$(crate_dir $c) ;; esac
  rustc $F -A dead_code --crate-type rlib --crate-name $c $E -o "$T/lib$c.rlib" $src/src/lib.rs || exit 1
  E="$E --extern $c=$T/lib$c.rlib"
done
rustc $F $E -o "$O/netwalk.new" world/netwalk/src/main.rs || exit 1
mv -f "$O/netwalk.new" "$O/netwalk"
[ "${1:-}" != --build ] || exit 0
# on a port of its own; it ends by itself after three minutes
PORT=$((20000 + RANDOM % 20000))
build/worldserver --listen 127.0.0.1:$PORT --word sesame --steps 5400 > "$O/server.txt" 2>&1 &
server=$!
for _ in $(seq 200); do grep -q '^worldserver:' "$O/server.txt" && break; sleep 0.1; done
timeout 120 "$O/netwalk" ws://127.0.0.1:$PORT/ sesame "${1:-100}" "${2:-40}" | tee "$O/netwalk.txt"
grep -q '^ALL PASS' "$O/netwalk.txt"
rc=$?
if [ $rc = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $rc
