#!/bin/bash
# Checks walking together (world/netplay, worldlib's led.rs and company.rs) against the proved multiplayer server: world/netwalk's eight scripted
# players, with 100 ms of delay and 40 of unevenness each way: prediction, the others' figures, doors, two in one house and at one cupboard, cheats, broken lines; then the
# server is started again from what it has saved. Meanwhile, on a server of their own, one climbs a ladder and another looks on. 80 seconds.
#   bash tools/check-together.sh [DELAY UNEVENNESS]   in milliseconds; after tools/build-server.sh
#   bash tools/check-together.sh --build              only build/together/netwalk, which tools/check-online.mjs asks for ways
# Linux; from Git Bash through tools/wsl.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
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
start() {
  : > "$O/$1.txt"
  build/worldserver --listen 127.0.0.1:$PORT --word sesame --save "$T/world" --steps 5400 > "$O/$1.txt" 2>&1 &
  server=$!
  for _ in $(seq 300); do grep -q 'listening on' "$O/$1.txt" && break; sleep 0.1; done
}
# (a port and a save of its own: nothing of it is in what the others find)
ladder() {
  local url=ws://127.0.0.1:$((PORT + 1))/ s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 1)) --word sesame --save "$T/ladder" --steps 3000 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  serve come
  timeout 60 "$O/netwalk" come $url sesame "$O/ladder.txt"; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" carry "$T/ladder" "$O/ladder.txt" || return 1
  serve climb
  timeout 90 "$O/netwalk" climb $url sesame "$O/ladder.txt" "$@"; rc=$?
  kill $s; wait $s
  return $rc
}
ladder "${1:-100}" "${2:-40}" > "$O/climb.txt" 2>&1 &
climb=$!
for try in 1 2; do
  start server
  timeout 150 "$O/netwalk" ws://127.0.0.1:$PORT/ sesame "$O/kept.txt" "${1:-100}" "${2:-40}" | tee "$O/netwalk.txt"
  # what lies where is by the world's own secret: one in some twenty has nothing in a cupboard that two of them get to. That alone, and only once: another world
  [ $try = 1 ] && [ "$(grep '^FAIL' "$O/netwalk.txt" | cut -c1-31)" = "FAIL a cupboard with something i" ] || break
  echo "     (once more, in a world with other things in its houses)"
  kill $server; wait $server
  rm -f "$T"/world*
done
grep -q '^ALL PASS' "$O/netwalk.txt"
rc=$?
kill $server; wait $server
[ $? = 0 ] && build/worldserver --check "$T/world" && echo "PASS the server ends when it is told to, and its save is whole" || { echo "FAIL the server's end"; tail -3 "$O/server.txt"; rc=1; }
start server-2
timeout 60 "$O/netwalk" back ws://127.0.0.1:$PORT/ sesame "$O/kept.txt" | tee "$O/back.txt"
[ "$(grep -c '^PASS' "$O/back.txt")" = 5 ] || rc=1
wait $climb || rc=1
cat "$O/climb.txt"
if [ $rc = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $rc
