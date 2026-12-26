#!/bin/bash
# Checks walking together (world/netplay, worldlib's led.rs and company.rs) against the proved multiplayer server: world/netwalk's eight scripted
# players, with 100 ms of delay and 40 of unevenness each way: prediction, the others' figures, doors, two in one house and at one cupboard, a thing on the ground, cheats, broken lines; then the
# server is started again from what it has saved. Meanwhile, on servers of their own: one climbs a ladder and another looks on; houses, doors and things become as they were; four do
# by dice what the inventory window does, to see that the server does what its colours say (netwalk's window.rs); and four drive a car and a bicycle
# through a town, share it, come off and lose their line, each going ahead of the server on his own (netwalk's rides.rs); and eight fly an An-2
# and a helicopter and jump from them (netwalk's airmen.rs); and nine row, drive a motor boat and cross on the ferry (netwalk's crews.rs); and seven at the loose
# ends of the cars: through fences, wedged, waiting, pushing (netwalk's loose.rs). And, with no server, the game itself flies and jumps against a stand-in for it in
# the same program (netwalk's air.rs). About six minutes, nearly all of them the flights of those last two, side by side.
#   bash tools/check-together.sh [DELAY UNEVENNESS]   in milliseconds; after tools/build-server.sh
#   bash tools/check-together.sh --build              only build/together/netwalk, which tools/check-online.mjs asks for ways
#   bash tools/check-together.sh --only air|live      only the lane of aircraft and jumps (netwalk's airmen.rs), or that of the game itself in them (airlive.rs)
#   bash tools/check-together.sh --only boats         only that of the boats and the ferry (netwalk's crews.rs)
#   bash tools/check-together.sh --only boatlive      only that of the game itself in them (netwalk's boatlive.rs)
#   bash tools/check-together.sh --only loose         only that of the loose ends of the cars (netwalk's loose.rs)
#   bash tools/check-together.sh --only window        only that of the inventory window (netwalk's window.rs)
# Linux; from Git Bash through tools/wsl.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,17p' "$0"; exit 0; }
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
for c in fang worldgen flightlib gamerules_rs survival worldlib wire_rs fangnet netplay; do
  case $c in fang | fangnet) src=$c ;; *) src=$(crate_dir $c) ;; esac
  rustc $F -A dead_code --crate-type rlib --crate-name $c $E -o "$T/lib$c.rlib" $src/src/lib.rs || exit 1
  E="$E --extern $c=$T/lib$c.rlib"
done
rustc $F $E -o "$O/netwalk.new" world/netwalk/src/main.rs || exit 1
mv -f "$O/netwalk.new" "$O/netwalk"
[ "${1:-}" != --build ] || exit 0
# on a port of its own; it ends by itself after three minutes
# (--caught stay, for all of them: whom a zombie catches stays here, for these players have to be where they are; tools/check-horde.sh has those that are carried off)
PORT=$((20000 + RANDOM % 20000))
# (aircraft and jumps, a port and a save of its own: eight come and are put beside an An-2 and a helicopter, see netwalk's airmen.rs; `--only air`: this alone)
air() {
  local url=ws://127.0.0.1:$((PORT + 5))/ s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 5)) --word sesame --caught stay --sooner 60 --save "$T/air" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/air" "$T"/air.*
  serve air-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$O/air-kept.txt" 8; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" airmen carry "$T/air" "$O/air-kept.txt" || return 1
  serve air 21000
  timeout 600 "$O/netwalk" airmen fly $url sesame "$O/air-kept.txt"; rc=$?
  kill $s; wait $s
  return $rc
}
# (boats and the ferry, a port and a save of their own: nine come and are put by boats, see netwalk's crews.rs; `--only boats`: this alone)
boats() {
  local url=ws://127.0.0.1:$((PORT + 7))/ kept=$O/boats-kept.txt s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 7)) --word sesame --caught stay --save "$T/boats" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/boats" "$T"/boats.*
  serve boats-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$kept" 9; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" crews carry "$T/boats" "$kept" || return 1
  serve boats 9000
  NETWALK_SERVER=$s timeout 280 "$O/netwalk" crews run $url sesame "$kept"; rc=$?
  kill $s; wait $s
  # the steps with all that going on, out on the sea: as long as they may be, and nothing made late
  awk '/^step /{ split($0, w, " "); match($0, /mean [0-9]+/); m = substr($0, RSTART + 5, RLENGTH - 5) + 0; match($0, /[0-9]+ longer/); o = substr($0, RSTART, RLENGTH - 7) + 0; match($0, /[0-9]+ chunks late/); late += substr($0, RSTART, RLENGTH - 12) + 0; n += 900; over += o; if (m > worst) worst = m }
    END { ok = n > 0 && worst < 33333 && over * 100 < n; printf "%s the server keeps its steps: the worst mean of %d us, %d of %d longer than a step, %d chunks late\n", ok ? "PASS" : "FAIL", worst, over, n, late; exit !ok }' "$O/server-boats.txt" || rc=1
  return $rc
}
# (the game itself on a server, with its own prediction: three at an An-2 and two at a helicopter, side by side, see netwalk's airlive.rs; `--only live`: this alone)
live() {
  local url=ws://127.0.0.1:$((PORT + 6))/ kept=$O/live-kept.txt s rc heli
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 6)) --word sesame --caught stay --save "$T/live" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/live" "$T"/live.*
  serve live-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$kept" 5; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" airmen carry "$T/live" "$kept" || return 1
  serve live 9000
  NETWALK_SERVER=$s timeout 280 "$O/netwalk" airlive $url sesame "$kept" heli > "$O/live-heli.txt" & heli=$!
  NETWALK_SERVER=$s timeout 280 "$O/netwalk" airlive $url sesame "$kept" plane; rc=$?
  wait $heli || rc=1
  cat "$O/live-heli.txt"
  kill $s; wait $s
  return $rc
}
# (and the game itself in them, with its own prediction: two at the rowing boat and two on the ferry, side by side, see netwalk's boatlive.rs; `--only boatlive`: this alone)
boatlive() {
  local url=ws://127.0.0.1:$((PORT + 8))/ kept=$O/boatlive-kept.txt s rc ferry
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 8)) --word sesame --caught stay --save "$T/boatlive" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/boatlive" "$T"/boatlive.*
  serve boatlive-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$kept" 9; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" crews carry "$T/boatlive" "$kept" || return 1
  serve boatlive 9000
  NETWALK_SERVER=$s timeout 280 "$O/netwalk" boatlive $url sesame "$kept" ferry > "$O/boatlive-ferry.txt" & ferry=$!
  NETWALK_SERVER=$s timeout 280 "$O/netwalk" boatlive $url sesame "$kept" row; rc=$?
  wait $ferry || rc=1
  cat "$O/boatlive-ferry.txt"
  kill $s; wait $s
  return $rc
}
# (and the loose ends of the cars, a port and a save of their own: seven come and are put beside five cars and far away, see netwalk's loose.rs;
# the server makes seconds of the two hours after which what lies stands again; `--only loose`: this alone)
loose() {
  local url=ws://127.0.0.1:$((PORT + 9))/ kept=$O/loose-kept.txt s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 9)) --word sesame --caught stay --sooner 3600 --save "$T/loose" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/loose" "$T"/loose.*
  serve loose-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$kept" 7; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" loose-carry "$T/loose" "$kept" || return 1
  serve loose 9000
  timeout 200 "$O/netwalk" loose $url sesame "$kept" "$@"; rc=$?
  kill $s; wait $s
  return $rc
}
# (and a port and a save of its own: what the inventory window asks for and what its colours say, against the server's own rules; `--only window`: this alone)
window() {
  local url=ws://127.0.0.1:$((PORT + 2))/ s rc
  : > "$O/window-server.txt"
  "$O/netwalk" window-save tools/fixtures/save3-full.bin "$T/window" || return 1
  build/worldserver --listen 127.0.0.1:$((PORT + 2)) --word sesame --caught stay --save "$T/window" --steps 7200 --log 900 > "$O/window-server.txt" 2>&1 &
  s=$!
  for _ in $(seq 300); do grep -q 'listening on' "$O/window-server.txt" && break; sleep 0.1; done
  timeout 220 "$O/netwalk" window $url sesame 200 > "$O/window.txt"; rc=$?
  kill $s; wait $s
  return $rc
}
if [ "${1:-}" = --only ]; then
  # (the window's lane writes into its file, the others here)
  case "${2:-}" in air|live|boats|boatlive|loose) "$2"; exit;; window) window; rc=$?; cat "$O/window.txt"; exit $rc;; esac
  echo "usage: check-together.sh --only air|live|boats|boatlive|loose|window" >&2; exit 2
fi
air > "$O/air.txt" 2>&1 &
air=$!
boats > "$O/boats.txt" 2>&1 &
boats=$!
live > "$O/live.txt" 2>&1 &
live=$!
boatlive > "$O/boatlive.txt" 2>&1 &
boatlive=$!
loose "${1:-100}" "${2:-40}" > "$O/loose.txt" 2>&1 &
loose=$!
# beside it, on another one: what comes back when nobody is near, on a server where that takes seconds
again() {
  local url=ws://127.0.0.1:$((PORT + 3))/ try s
  for try in 1 2; do
    : > "$O/again-server.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 3)) --word sesame --caught stay --sooner 540 --steps 7200 > "$O/again-server.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/again-server.txt" && break; sleep 0.1; done
    timeout 220 "$O/netwalk" again $url sesame > "$O/again.txt"
    kill $s; wait $s
    # (what lies where is by chance here, too)
    [ $try = 1 ] && [ "$(grep '^FAIL' "$O/again.txt" | cut -c1-32)" = "FAIL a cupboard with something i" ] || break
  done
}
again &
again=$!
window &
window=$!
start() {
  : > "$O/$1.txt"
  build/worldserver --listen 127.0.0.1:$PORT --word sesame --caught stay --save "$T/world" --steps 5400 > "$O/$1.txt" 2>&1 &
  server=$!
  for _ in $(seq 300); do grep -q 'listening on' "$O/$1.txt" && break; sleep 0.1; done
}
# (a port and a save of its own: nothing of it is in what the others find)
ladder() {
  local url=ws://127.0.0.1:$((PORT + 1))/ s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 1)) --word sesame --caught stay --save "$T/ladder" --steps 3000 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  serve come
  timeout 60 "$O/netwalk" come $url sesame "$O/ladder.txt"; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" carry "$T/ladder" "$O/ladder.txt" || return 1
  serve climb
  NETWALK_SERVER=$s timeout 90 "$O/netwalk" climb $url sesame "$O/ladder.txt" "$@"; rc=$?
  kill $s; wait $s
  return $rc
}
# (3: something was not judged, because the machine was held up: once more)
{ ladder "${1:-100}" "${2:-40}"; rc=$?; [ $rc != 3 ] || { echo "     (once more)"; ladder "${1:-100}" "${2:-40}"; rc=$?; }; exit $rc; } > "$O/climb.txt" 2>&1 &
climb=$!
# (and a fourth: cars and bicycles, a port and a save of its own. Four come, are put beside a car and a bicycle of a town, and drive them)
rides() {
  local url=ws://127.0.0.1:$((PORT + 4))/ s rc
  serve() {
    : > "$O/server-$1.txt"
    build/worldserver --listen 127.0.0.1:$((PORT + 4)) --word sesame --caught stay --save "$T/rides" --steps "$2" --log 900 > "$O/server-$1.txt" 2>&1 &
    s=$!
    for _ in $(seq 300); do grep -q 'listening on' "$O/server-$1.txt" && break; sleep 0.1; done
  }
  rm -f "$T/rides" "$T"/rides.*
  serve rides-come 3000
  timeout 120 "$O/netwalk" come $url sesame "$O/rides-kept.txt" 4; rc=$?
  kill $s; wait $s
  [ $rc = 0 ] && "$O/netwalk" rides-carry "$T/rides" "$O/rides-kept.txt" || return 1
  serve rides 12000
  NETWALK_SERVER=$s timeout 320 "$O/netwalk" rides $url sesame "$O/rides-kept.txt" "$@"; rc=$?
  kill $s; wait $s
  # the steps with all that going on, Board as fast as the line takes it included: as long as they may be (check-horde.sh's line for 16)
  awk '/^step /{ split($0, w, " "); match($0, /mean [0-9]+/); m = substr($0, RSTART + 5, RLENGTH - 5) + 0; match($0, /[0-9]+ longer/); o = substr($0, RSTART, RLENGTH - 7) + 0; n += 900; over += o; if (m > worst) worst = m }
    END { ok = n > 0 && worst < 33333 && over * 100 < n; printf "%s the server keeps its steps: the worst mean of %d us, %d of %d longer than a step\n", ok ? "PASS" : "FAIL", worst, over, n; exit !ok }' "$O/server-rides.txt" || rc=1
  return $rc
}
# (each part of the air lane by itself, side by side)
airs=""
for part in keys circuit circuit-bad jumps wrong handover; do
  timeout 1800 "$O/netwalk" air $part > "$O/air-$part.txt" 2>&1 &
  airs="$airs $!:$part"
done
{ rides "${1:-100}" "${2:-40}"; rc=$?; [ $rc != 3 ] || { echo "     (once more)"; rides "${1:-100}" "${2:-40}"; rc=$?; }; exit $rc; } > "$O/rides.txt" 2>&1 &
rides=$!
for try in 1 2; do
  start server
  NETWALK_SERVER=$server timeout 150 "$O/netwalk" ws://127.0.0.1:$PORT/ sesame "$O/kept.txt" "${1:-100}" "${2:-40}" | tee "$O/netwalk.txt"
  main=${PIPESTATUS[0]}
  # what lies where is by the world's own secret: one in some twenty has nothing in a cupboard that two of them get to. That alone, and only once: another world
  # And once more when something was not judged (3): the machine had no time for it, or nobody had a thing to move. Not judged twice is no pass.
  [ $try = 1 ] && { [ $main = 3 ] || [ "$(grep '^FAIL' "$O/netwalk.txt" | cut -c1-32)" = "FAIL a cupboard with something i" ]; } || break
  echo "     (once more, in a world with other things in its houses)"
  kill $server; wait $server
  rm -f "$T"/world*
done
grep -q '^ALL PASS' "$O/netwalk.txt"
rc=$?
wait $again
cat "$O/again.txt"
grep -q '^ALL PASS' "$O/again.txt" || rc=1
kill $server; wait $server
[ $? = 0 ] && build/worldserver --check "$T/world" && echo "PASS the server ends when it is told to, and its save is whole" || { echo "FAIL the server's end"; tail -3 "$O/server.txt"; rc=1; }
start server-2
timeout 60 "$O/netwalk" back ws://127.0.0.1:$PORT/ sesame "$O/kept.txt" | tee "$O/back.txt"
[ "$(grep -c '^PASS' "$O/back.txt")" = 6 ] || rc=1
wait $climb || rc=1
cat "$O/climb.txt"
wait $rides || rc=1
cat "$O/rides.txt"
wait $window || rc=1
cat "$O/window.txt"
wait $air || rc=1
cat "$O/air.txt"
wait $live || rc=1
cat "$O/live.txt"
wait $boatlive || rc=1
cat "$O/boatlive.txt"
wait $boats || rc=1
cat "$O/boats.txt"
wait $loose || rc=1
cat "$O/loose.txt"
for a in $airs; do
  wait "${a%:*}" || rc=1
  cat "$O/air-${a#*:}.txt"
done
[ $main != 3 ] || echo "NOT JUDGED twice: see the lines above for why (that is not a failure of the game, and not a pass)" >&2
if [ $rc = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $rc
