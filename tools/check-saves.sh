#!/bin/bash
# Kills the multiplayer server at the moment it saves, a hundred times, and starts it again each time: there has to be a whole world always. Then saves that are torn, damaged, or of another world.
# Usage (Linux; from Windows bash tools/wsl.sh tools/check-saves.sh): bash tools/check-saves.sh [TIMES]     after tools/build-server.sh. About a minute, ten servers at a time
[ "${1:-}" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
for f in build/worldserver build/netcheck; do [ -s $f ] || { echo "error: no $f: run tools/build-server.sh first" >&2; exit 1; }; done
O=$PWD/build/saves
mkdir -p "$O"
T=$(mktemp -d)
LANES=10
TIMES=${1:-100}
BASE=$((20000 + RANDOM % 20000))
trap 'kill $(jobs -p) 2>/dev/null; wait 2>/dev/null; rm -rf "$T"' EXIT
status=0
verdict() { if [ "$1" = 0 ]; then echo "PASS $2"; else echo "FAIL $2"; status=1; fi; }
# start PORT FILE LOG: a server that keeps its world in FILE; it is ready (or has ended) when this returns
start() {
  : > "$3" # (what the one before said must not be taken for this one's)
  build/worldserver --listen 127.0.0.1:$1 --save "$2" --steps 3000 > "$3" 2>&1 &
  server=$!
  for _ in $(seq 600); do
    grep -q "players, .* from\|a new world" "$3" && return 0
    kill -0 $server 2>/dev/null || return 1
    sleep 0.05
  done
  return 1
}
finish() { kill $server 2>/dev/null; wait $server; }

# ---- a world with players in it, made from a save of another one
mkdir "$T/first"
build/netcheck saves 1 "$T/other" > /dev/null
stamp=$(build/worldserver --check "$T/other" | sed -n 's/.*: world \([0-9a-f]*\),.*/\1/p')
folk=$(build/worldserver --check "$T/other" | sed -n 's/.*, \([0-9]*\) players,.*/\1/p')
cp "$T/other" "$T/first/world"
start $BASE "$T/first/world" "$T/first/log" && finish
[ "${folk:-0}" -gt 0 ] && grep -q "of world $stamp: its players are known" "$T/first/log" && cmp -s "$T/other" "$T/first/world.$stamp"
verdict $? "a save of another world: its $folk players are known, its doors left out, and the file is kept beside"
build/worldserver --check "$T/first/world" > "$T/first/check" && grep -q ", $folk players, 0 doors" "$T/first/check"
verdict $? "and it is saved as one of this world"
[ "$(stat -c %a "$T/first/world")" = 600 ]; verdict $? "which only its owner can read"

# ---- a save of the format before, without things on the ground (netcheck compares all it holds, the bags too)
build/netcheck second 1 "$T/second" | grep -qx "second is read" && [ "$(od -An -tu1 -j8 -N2 "$T/second" | tr -d ' ')" = 20 ] &&
  build/worldserver --check "$T/second" > "$T/second.check" && grep -q ", [1-9][0-9]* players, [0-9]* doors, [1-9][0-9]* houses," "$T/second.check"
verdict $? "a save of format 2: it is read, with its bags, and the server finds its players and houses"

# ---- a save that is whole to the byte, but in which a list is not in order: it is damaged, and no world begins over it
for n in 1 2; do
  mkdir "$T/crossed$n"
  build/netcheck crossed $n "$T/crossed$n/world" | grep -qx "crossed is refused" && cp "$T/crossed$n/world" "$T/crossed$n/was" &&
    ! build/worldserver --check "$T/crossed$n/world" > /dev/null 2>&1
  ok=$?
  timeout 60 build/worldserver --listen 127.0.0.1:$((BASE + 23 + n)) --save "$T/crossed$n/world" --steps 5 > "$T/crossed$n/log" 2>&1
  rc=$?
  [ $ok = 0 ] && [ $rc = 3 ] && grep -q "not in order" "$T/crossed$n/log" && cmp -s "$T/crossed$n/world" "$T/crossed$n/was"
  verdict $? "$([ $n = 1 ] && echo "two things in one cell of a player's list" || echo "a garment with something in it inside a garment on the ground"): the server does not start, and leaves the file as it is"
done

# ---- a save of format 3, of a server of before the grid inventory: it is read, and saved as one of today's. (What lay on the ground, and the
# doors and houses, go back to how they were by the server's own rule, the file being old: that they come over is in check-server.sh)
mkdir "$T/third"
cp tools/fixtures/save3-full.bin "$T/third/world"
build/worldserver --check "$T/third/world" > "$T/third/check" && grep -q ", 8 players, 5 doors, 1 houses, 1 things on the ground" "$T/third/check"
verdict $? "a save of format 3 of the server before the grid inventory is read"
start $((BASE + 26)) "$T/third/world" "$T/third/log" && finish
[ "$(od -An -tu1 -j8 -N2 "$T/third/world" | tr -d ' ')" = 40 ] && build/worldserver --check "$T/third/world" | grep -q ", 8 players, "
verdict $? "and saved as format 4, with all its players"

# ---- killed while it saves. One lane is one world, over and over
lane() {
  local d=$T/lane$1 i out=$T/lane$1.txt
  mkdir "$d"
  cp "$T/first/world" "$d/world"
  : > "$out"
  for i in $(seq $((TIMES / LANES))); do
    start $((BASE + 1 + $1)) "$d/world" "$d/log" || { echo "lost: $(tail -1 "$d/log")" >> "$out"; return; }
    grep -q " $folk players, 0 doors and 0 houses from" "$d/log" || { echo "lost: $(grep from "$d/log")" >> "$out"; return; }
    kill $server
    # (it goes on for a second, so that everybody hears of it)
    sleep 0.6
    while [ ! -e "$d/world.new" ] && kill -0 $server 2>/dev/null; do :; done
    sleep 0.00$((RANDOM % 9))
    kill -9 $server 2>/dev/null
    wait $server 2>/dev/null
    if [ -e "$d/world.new" ]; then
      if build/worldserver --check "$d/world.new" > /dev/null 2>&1; then
        if [ -e "$d/world" ]; then echo "written, not yet in its place"; else echo "between the two names"; fi
      else echo "half written"; fi
    else echo "saved"; fi >> "$out"
  done
  # and the last one is read, too
  start $((BASE + 1 + $1)) "$d/world" "$d/log" && grep -q " $folk players, 0 doors and 0 houses from" "$d/log" && echo "back" >> "$out"
  kill -9 $server; wait $server 2>/dev/null
}
lanes=()
for l in $(seq 0 $((LANES - 1))); do lane $l 2> /dev/null & lanes+=($!); done

# ---- what is torn
part() { # part NAME PORT: in a folder of its own, whose files the caller has made; its exit status and what it said
  build/worldserver --listen 127.0.0.1:$2 --save "$T/$1/world" --steps 5 > "$T/$1/log" 2>&1
  echo $? > "$T/$1/rc"
}
half() { head -c $(($(stat -c %s "$1") / 2)) "$1"; }
for d in torn both gone; do mkdir "$T/$d"; done
half "$T/first/world" > "$T/torn/world"; cp "$T/torn/world" "$T/torn/was"; cp "$T/first/world" "$T/torn/world.prev"
half "$T/first/world" > "$T/both/world"; { half "$T/first/world"; head -c 50 /dev/zero; } > "$T/both/world.prev"; cat "$T/both/world" "$T/both/world.prev" > "$T/both.was"
cp "$T/first/world" "$T/gone/world.prev"; half "$T/first/world" > "$T/gone/world.new"
part torn $((BASE + 20)) & p1=$!
part both $((BASE + 21)) & p2=$!
part gone $((BASE + 22)) & p3=$!
wait $p1 $p2 $p3
[ "$(cat "$T/torn/rc")" = 0 ] && grep -q "$folk players, 0 doors and 0 houses from .*world.prev" "$T/torn/log" && cmp -s "$T/torn/was" "$T/torn/world.bad"
verdict $? "a save with its end missing: the one before is taken, and the torn one is kept beside"
[ "$(cat "$T/both/rc")" = 3 ] && cat "$T/both/world" "$T/both/world.prev" | cmp -s - "$T/both.was"
verdict $? "both damaged: the server does not start, and leaves them as they are"
[ "$(cat "$T/gone/rc")" = 0 ] && grep -q "$folk players, 0 doors and 0 houses from .*world.prev" "$T/gone/log"
verdict $? "only the one before is there, and half a new one: the one before is taken"

wait "${lanes[@]}"
cat "$T"/lane*.txt > "$O/kills.txt"
sort "$O/kills.txt" | grep -v '^back' | uniq -c | sed 's/^/     killed: /'
[ "$(grep -c '^back' "$O/kills.txt")" = $LANES ] && ! grep -q '^lost' "$O/kills.txt" && [ "$(grep -vc '^back' "$O/kills.txt")" = $((TIMES / LANES * LANES)) ]
verdict $? "killed $((TIMES / LANES * LANES)) times while it saved: every time a whole world, with all $folk players"
[ "$(grep -vc '^back\|^saved' "$O/kills.txt")" -ge $((TIMES / 10)) ]
verdict $? "and the kill came in the middle of a save often enough"
if [ $status = 0 ]; then echo "OK"; else echo "FAILED (see build/saves/)" >&2; cp "$T"/*/log "$O/" 2>/dev/null; fi
exit $status
