#!/bin/bash
# Checks the zombies of the multiplayer server (world/worldserver's horde.rt, world/minds) with world/netwalk's scripted players, on two servers at once: three players in two
# towns (all are told the same, they come into the world out of sight, one goes for a player and then for the other one, they are the same after a restart), and 16
# players in 16 towns on a server that is kept to one processor, whose mean step has to stay under 33 ms. About 100 s.
#   bash tools/check-horde.sh [--no-build] [SECONDS]   how long the 16 walk, 65 if not given (the server says once a minute what its steps took); after tools/build-server.sh
# Linux; from Git Bash through tools/wsl.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
[ -x build/worldserver ] || { echo "error: no build/worldserver: run tools/build-server.sh first" >&2; exit 1; }
if [ "${1:-}" = --no-build ]; then shift; else bash tools/check-together.sh --build || exit 1; fi
SECONDS_OF_WALKING=${1:-65}
O=build/horde
N=build/together/netwalk
mkdir -p "$O"
rm -f "$O"/*.txt
T=$(mktemp -d)
PORT=$((20000 + RANDOM % 20000))
pids=""
trap 'for p in $pids; do kill $p 2>/dev/null; done; rm -rf "$T"' EXIT
# serve NAME PORT [WORD BEFORE IT]...   its process is in $s
serve() {
  local name=$1 port=$2 on=${3:-}
  : > "$O/$name.txt"
  ${on:+taskset -c $on} build/worldserver --listen 127.0.0.1:$port --word sesame --save "$T/${name%%-*}" --steps 7200 > "$O/$name.txt" 2>&1 &
  s=$!
  pids="$pids $s"
  for _ in $(seq 300); do grep -q 'listening on' "$O/$name.txt" && break; sleep 0.1; done
}
stop() { kill $s; wait $s; }
# gather NAME PORT PLAYERS TOWN...   players come, the server ends, and they are in these towns in its save
gather() {
  local name=$1 port=$2 n=$3
  shift 3
  serve $name-come $port
  timeout 60 $N come ws://127.0.0.1:$port/ sesame "$O/$name-kept.txt" $n; local rc=$?
  stop
  [ $rc = 0 ] && $N towns "$T/$name" "$O/$name-kept.txt" "$@"
}
meet() {
  local url=ws://127.0.0.1:$PORT/ rc=0
  gather meet $PORT 3 0 0 1 || return 1
  serve meet-1 $PORT
  timeout 170 $N horde $url sesame "$O/meet-kept.txt" "$O/folk.txt" || rc=1
  stop || rc=1
  serve meet-2 $PORT
  timeout 60 $N horde-again $url sesame "$O/meet-kept.txt" "$O/folk.txt" || rc=1
  stop || rc=1
  return $rc
}
full() {
  local url=ws://127.0.0.1:$((PORT + 1))/ rc=0 line mean worst
  gather full $((PORT + 1)) 16 $(seq 0 15) || return 1
  # one of the processors it may use, not the first, where much of a machine's own work is
  serve full-1 $((PORT + 1)) $(( $(nproc) - 1 ))
  timeout 150 $N full $url sesame "$O/full-kept.txt" "$SECONDS_OF_WALKING" || rc=1
  stop || rc=1
  line=$(grep ' 16 players' "$O/full-1.txt" | tail -1)
  mean=$(sed -n 's/.*mean \([0-9]*\) us.*/\1/p' <<< "$line") worst=$(sed -n 's/.*worst \([0-9]*\) us.*/\1/p' <<< "$line")
  if [ -n "$mean" ] && [ "$mean" -lt 33333 ]; then echo "PASS on one processor its steps take $mean us in the mean and $worst at worst, of 33333"; else echo "FAIL its steps on one processor: ${line:-nothing said}"; rc=1; fi
  echo "     $line"
  return $rc
}
meet > "$O/meet.txt" 2>&1 &
a=$!
full > "$O/full.txt" 2>&1 &
b=$!
rc=0
wait $a || rc=1
cat "$O/meet.txt"
wait $b || rc=1
cat "$O/full.txt"
if [ $rc = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $rc
