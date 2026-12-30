#!/bin/bash
# Kills the multiplayer server at the moment it saves, a hundred times, and starts it again each time: there has to be a whole world always. Then saves that are torn, damaged, or of another world; and cars, bicycles, aircraft and boats.
# Usage (Linux; from Windows bash tools/wsl.sh tools/check-saves.sh): bash tools/check-saves.sh [TIMES]     after tools/build-server.sh. About two minutes, ten servers at a time
[ "${1:-}" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
for f in build/worldserver build/netcheck; do [ -s $f ] || { echo "error: no $f: run tools/build-server.sh first" >&2; exit 1; }; done
# (scripted players, for the saves with cars and bicycles)
bash tools/check-together.sh --build || exit 1
N=build/together/netwalk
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

# ---- saves of the formats before: without things on the ground, with pockets, and without the dead (netcheck compares all they hold)
build/netcheck second 1 "$T/second" | grep -qx "second is read" && [ "$(od -An -tu1 -j8 -N2 "$T/second" | tr -d ' ')" = 20 ] &&
  build/worldserver --check "$T/second" > "$T/second.check" && grep -q ", [1-9][0-9]* players, [0-9]* doors, [1-9][0-9]* houses," "$T/second.check"
verdict $? "a save of format 2: it is read, with its bags, and the server finds its players and houses"
build/netcheck third 1 "$T/third" | grep -qx "third is read" && [ "$(od -An -tu1 -j8 -N2 "$T/third" | tr -d ' ')" = 30 ] &&
  build/worldserver --check "$T/third" > "$T/third.check" && grep -q ", [1-9][0-9]* things on the ground, 0 zombies dead," "$T/third.check"
verdict $? "a save of format 3: it is read, with what lies on the ground"
build/netcheck fourth 1 "$T/fourth" | grep -qx "fourth is read" && [ "$(od -An -tu1 -j8 -N2 "$T/fourth" | tr -d ' ')" = 40 ] &&
  build/worldserver --check "$T/fourth" > "$T/fourth.check" && grep -q ", [1-9][0-9]* things on the ground, 0 zombies dead," "$T/fourth.check"
verdict $? "a save of format 4: it is read, with its lists in order, and nobody is dead"
build/netcheck fifth 1 "$T/fifth" | grep -qx "fifth is read" && [ "$(od -An -tu1 -j8 -N2 "$T/fifth" | tr -d ' ')" = 50 ] &&
  build/worldserver --check "$T/fifth" > "$T/fifth.check" && grep -q ", [1-9][0-9]* things on the ground, [1-9][0-9]* zombies dead," "$T/fifth.check"
verdict $? "a save of format 5: it is read, with its dead, and there are no vehicles"
[ "$(od -An -tu1 -j8 -N2 "$T/other" | tr -d ' ')" = 60 ] && build/worldserver --check "$T/other" | grep -q ", [1-9][0-9]* zombies dead,"
verdict $? "one of today's format says how many are dead"

# ---- the island has changed since: whoever was there comes back with the bag, and what stood or lay on the old one is gone, its dead and vehicles, too. From every format
moved() { # moved FORMAT PORT WHAT-IT-HAD
  local d=$T/moved$1 stamp said
  mkdir "$d"
  build/netcheck moved $1 "$d/world" > /dev/null
  cp "$d/world" "$d/was"
  said=$(build/worldserver --check "$d/was")
  stamp=$(sed -n 's/.*: world \([0-9a-f]*\),.*/\1/p' <<< "$said")
  grep -q "$3" <<< "$said" || { echo "FAIL the made-up save of format $1 has not what it is to have: $said"; return 1; }
  start $2 "$d/world" "$d/log" && finish
  said=$(build/netcheck stayed $1 "$d/world")
  if [ "$said" = "stayed: all that has to, and nothing else" ] && cmp -s "$d/was" "$d/world.$stamp"; then echo "PASS the island has changed since a save of format $1: $4"
  else echo "FAIL the island has changed since a save of format $1: $said"; return 1; fi
}
some='[1-9][0-9]*'
# ---- cars and bicycles (world/netwalk's wheels.rs): one car is left elsewhere and a bicycle has its rider on it when the server is killed; and a save of
# before there were any, with a player where a parked car stands now
# serve PORT DIR [OPTION...]: a server that keeps its world in DIR/world, listening; its process is in $server
serve() {
  local log="$2/log"
  : > "$log"
  build/worldserver --listen 127.0.0.1:$1 --save "$2/world" --steps 7200 "${@:3}" > "$log" 2>&1 &
  server=$!
  for _ in $(seq 600); do grep -q 'listening on' "$log" && return 0; sleep 0.05; done
  return 1
}
# come PORT DIR PLAYERS: a new world in which that many have come, saved
come() { serve $1 "$2" && timeout 60 $N come ws://127.0.0.1:$1/ sesame "$2/kept" $3 > /dev/null; local rc=$?; finish; return $rc; }
vehicles() {
  local port=$((BASE + 40)) d=$T/wheels drivers said ok=1
  local url=ws://127.0.0.1:$port/
  mkdir "$d"
  come $port "$d" 2 && $N wheels carry "$d/world" "$d/kept" car:0 bike:0 || return 1
  serve $port "$d" || return 1
  timeout 200 $N wheels keep $url sesame "$d/kept" "$d/was" > "$d/keep" & drivers=$!
  for _ in $(seq 900); do grep -q '^READY' "$d/keep" && break; kill -0 $drivers 2>/dev/null || break; sleep 0.1; done
  # (the next save, one every 30 s, has all that was written down)
  touch "$d/mark"
  for _ in $(seq 600); do [ "$d/world" -nt "$d/mark" ] && break; sleep 0.1; done
  kill -9 $server $drivers 2>/dev/null; wait $server $drivers 2>/dev/null
  grep -v '^READY' "$d/keep"
  grep -q '^READY' "$d/keep" && ! grep -q '^FAIL' "$d/keep" && build/worldserver --check "$d/world" | grep -q ", 2 vehicles," || ok=0
  serve $port "$d" || return 1
  timeout 60 $N wheels back $url sesame "$d/kept" "$d/was" || ok=0
  finish
  grep -q "2 of 2 vehicles, .* from" "$d/log" && build/worldserver --check "$d/world" | grep -q ", 2 vehicles," || ok=0
  if [ $ok = 1 ]; then echo "PASS a world with vehicles and a player in a seat comes back whole after a kill"
  else echo "FAIL a world with vehicles and a player in a seat after a kill: $(grep 'vehicles' "$d/log")"; return 1; fi
}
fifth() {
  local port=$((BASE + 41)) d=$T/fifth-car ok=1
  mkdir "$d"
  come $port "$d" 1 && $N wheels carry "$d/world" "$d/kept" in:0 && $N wheels fifth "$d/world" &&
    [ "$(od -An -tu1 -j8 -N2 "$d/world" | tr -d ' ')" = 50 ] || return 1
  serve $port "$d" || return 1
  timeout 60 $N wheels beside ws://127.0.0.1:$port/ sesame "$d/kept" || ok=0
  finish
  if [ $ok = 1 ]; then echo "PASS a save of format 5 with a player where a parked car stands now: he is beside it"
  else echo "FAIL a save of format 5 with a player where a parked car stands now"; return 1; fi
}
# 256 records, which netwalk writes into the save: the longest unused makes room for one more
full() {
  local port=$((BASE + 42)) d=$T/full ok=1
  mkdir "$d"
  come $port "$d" 3 && $N wheels fill "$d/world" "$d/kept" room || return 1
  serve $port "$d" || return 1
  timeout 90 $N wheels room ws://127.0.0.1:$port/ sesame "$d/kept" || ok=0
  finish
  build/worldserver --check "$d/world" | grep -q ", 256 vehicles," || ok=0
  if [ $ok = 1 ]; then echo "PASS a full list of records: the longest unused of those nobody is near goes, or one does not get in"
  else echo "FAIL a full list of records: $(grep 'vehicles' "$d/log")"; return 1; fi
}
# the records that nobody has used for long go back where the seed has them; here 60 times sooner
home() {
  local port=$((BASE + 43)) d=$T/home ok=1
  mkdir "$d"
  come $port "$d" 1 && $N wheels fill "$d/world" "$d/kept" again || return 1
  serve $port "$d" --sooner 60 --caught stay || return 1
  timeout 120 $N wheels again ws://127.0.0.1:$port/ sesame "$d/kept" || ok=0
  finish
  build/worldserver --check "$d/world" | grep -q ", 3 vehicles," || ok=0
  if [ $ok = 1 ]; then echo "PASS a record goes home two hours after its last use, if nobody is near it or its home"
  else echo "FAIL a record that goes home: $(grep 'vehicles' "$d/log")"; return 1; fi
}
# the server is killed while somebody flies and somebody falls (netwalk's airmen.rs)
sky() {
  local port=$((BASE + 44)) d=$T/sky fliers ok=1
  local url=ws://127.0.0.1:$port/
  mkdir "$d"
  come $port "$d" 5 && $N airmen carry "$d/world" "$d/kept" || return 1
  serve $port "$d" || return 1
  timeout 200 $N airmen keep $url sesame "$d/kept" "$d/was" > "$d/keep" & fliers=$!
  for _ in $(seq 900); do grep -q '^READY' "$d/keep" && break; kill -0 $fliers 2>/dev/null || break; sleep 0.1; done
  touch "$d/mark"
  for _ in $(seq 600); do [ "$d/world" -nt "$d/mark" ] && break; sleep 0.1; done
  kill -9 $server $fliers 2>/dev/null; wait $server $fliers 2>/dev/null
  grep -v '^READY' "$d/keep"
  # (the helicopter's record is in the file: it is not taken when the file is read)
  grep -q '^READY' "$d/keep" && ! grep -q '^FAIL' "$d/keep" && build/worldserver --check "$d/world" | grep -q ", 2 vehicles," || ok=0
  serve $port "$d" || return 1
  timeout 60 $N airmen back $url sesame "$d/kept" "$d/was" || ok=0
  finish
  grep -q "1 of 2 vehicles, .* from" "$d/log" && build/worldserver --check "$d/world" | grep -q ", 1 vehicles," || ok=0
  if [ $ok = 1 ]; then echo "PASS a kill while one flies and one falls: both stand on the ground, the aircraft that flew is on its spot, the one left stands"
  else echo "FAIL a kill while one flies and one falls: $(grep 'vehicles' "$d/log")"; return 1; fi
}
# a save that the server of before the aircraft wrote (format 6, with a car driven off and left and a bicycle with its rider on it; its players'
# keys and what that server held are beside it): the car and the bicycle are where they were. It is made one of this island's first.
before() {
  local port=$((BASE + 45)) d=$T/before ok=1 kept=tools/fixtures/save6-vehicles
  mkdir "$d"
  $N restamp $kept.bin "$d/world" && mv "$d/world.was" "$d/was" && cp $kept.kept "$d/kept" || return 1
  serve $port "$d" || return 1
  timeout 60 $N wheels back ws://127.0.0.1:$port/ sesame "$d/kept" "$d/was" || ok=0
  finish
  grep -q "2 of 2 vehicles, .* from" "$d/log" || ok=0
  if [ $ok = 1 ]; then echo "PASS a save of format 6 of the server before the aircraft: its car and its bicycle are where they were"
  else echo "FAIL a save of format 6 of the server before the aircraft: $(grep 'vehicles' "$d/log")"; return 1; fi
}
# the server is killed with a rowing boat left out on the water and one aboard the motor boat and one aboard the ferry (netwalk's crews.rs)
afloat() {
  local port=$((BASE + 46)) d=$T/afloat crews ok=1
  local url=ws://127.0.0.1:$port/
  mkdir "$d"
  come $port "$d" 9 && $N crews carry "$d/world" "$d/kept" || return 1
  serve $port "$d" || return 1
  timeout 250 $N crews keep $url sesame "$d/kept" "$d/was" > "$d/keep" & crews=$!
  for _ in $(seq 1500); do grep -q '^READY' "$d/keep" && break; kill -0 $crews 2>/dev/null || break; sleep 0.1; done
  touch "$d/mark"
  for _ in $(seq 600); do [ "$d/world" -nt "$d/mark" ] && break; sleep 0.1; done
  kill -9 $server $crews 2>/dev/null; wait $server $crews 2>/dev/null
  grep -v '^READY' "$d/keep"
  grep -q '^READY' "$d/keep" && ! grep -q '^FAIL' "$d/keep" && build/worldserver --check "$d/world" | grep -q ", 3 vehicles," || ok=0
  serve $port "$d" || return 1
  timeout 60 $N crews back $url sesame "$d/kept" "$d/was" || ok=0
  finish
  grep -q "3 of 3 vehicles, .* from" "$d/log" && build/worldserver --check "$d/world" | grep -q ", 3 vehicles," || ok=0
  if [ $ok = 1 ]; then echo "PASS a kill with boats out on the water: they lie where they were, and nobody is under water or in one"
  else echo "FAIL a kill with boats out on the water: $(grep 'vehicles' "$d/log")"; return 1; fi
}
moves=()
vehicles > "$T/moved7.txt" 2>&1 & moves+=($!)
full > "$T/moved9.txt" 2>&1 & moves+=($!)
home > "$T/moved10.txt" 2>&1 & moves+=($!)
fifth > "$T/moved8.txt" 2>&1 & moves+=($!)
sky > "$T/moved11.txt" 2>&1 & moves+=($!)
before > "$T/moved12.txt" 2>&1 & moves+=($!)
afloat > "$T/moved13.txt" 2>&1 & moves+=($!)
moved 6 $((BASE + 36)) ", 12 players, $some doors, $some houses, $some things on the ground, $some zombies dead," "its 12 players have their bags; doors, houses, things, the dead and vehicles are gone" > "$T/moved6.txt" & moves+=($!)
moved 5 $((BASE + 35)) ", 12 players, $some doors, $some houses, $some things on the ground, $some zombies dead," "its 12 players have their bags; doors, houses, things and the dead are gone" > "$T/moved5.txt" & moves+=($!)
moved 4 $((BASE + 34)) ", 12 players, $some doors, $some houses, $some things on the ground, 0 zombies dead," "its 12 players have their bags; doors, houses and things are gone" > "$T/moved4.txt" & moves+=($!)
moved 3 $((BASE + 33)) ", 12 players, $some doors, $some houses, $some things on the ground, 0 zombies dead," "its 12 players have clothes, and in them what was in their pockets; doors, houses and things are gone" > "$T/moved3.txt" & moves+=($!)
moved 2 $((BASE + 32)) ", 12 players, $some doors, $some houses, 0 things on the ground, 0 zombies dead," "its 12 players have clothes, and in them what was in their pockets; doors and houses are gone" > "$T/moved2.txt" & moves+=($!)
moved 1 $((BASE + 31)) ", 12 players, $some doors, 0 houses, 0 things on the ground, 0 zombies dead," "its 12 players are known; its doors are gone" > "$T/moved1.txt" & moves+=($!)
for m in "${moves[@]}"; do wait $m || status=1; done
cat "$T"/moved[1-9].txt "$T/moved10.txt" "$T/moved11.txt" "$T/moved12.txt" "$T/moved13.txt"

# ---- a save that is whole to the byte, but in which a list is not in order: it is damaged, and no world begins over it
for n in 1 2 3; do
  mkdir "$T/crossed$n"
  build/netcheck crossed $n "$T/crossed$n/world" | grep -qx "crossed is refused" && cp "$T/crossed$n/world" "$T/crossed$n/was" &&
    ! build/worldserver --check "$T/crossed$n/world" > /dev/null 2>&1
  ok=$?
  timeout 60 build/worldserver --listen 127.0.0.1:$((BASE + 23 + n)) --save "$T/crossed$n/world" --steps 5 > "$T/crossed$n/log" 2>&1
  rc=$?
  [ $ok = 0 ] && [ $rc = 3 ] && grep -q "not in order" "$T/crossed$n/log" && cmp -s "$T/crossed$n/world" "$T/crossed$n/was"
  found=$?
  case $n in
    1) what="two things in one cell of a player's list" ;;
    2) what="a garment with something in it inside a garment on the ground" ;;
    3) what="a player who sits in two vehicles" ;;
  esac
  verdict $found "$what: the server does not start, and leaves the file as it is"
done

# ---- a save of format 3, of a server of before the grid inventory: it is read, and saved as one of today's. (What lay on the ground, and the
# doors and houses, go back to how they were by the server's own rule, the file being old: that they come over is in check-server.sh)
mkdir "$T/real"
cp tools/fixtures/save3-full.bin "$T/real/world"
build/worldserver --check "$T/real/world" > "$T/real/check" && grep -q ", 8 players, 5 doors, 1 houses, 1 things on the ground" "$T/real/check"
verdict $? "a save of format 3 of the server before the grid inventory is read"
start $((BASE + 26)) "$T/real/world" "$T/real/log" && finish
[ "$(od -An -tu1 -j8 -N2 "$T/real/world" | tr -d ' ')" = 60 ] && build/worldserver --check "$T/real/world" | grep -q ", 8 players, "
verdict $? "and saved as format 6, with all its players"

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
