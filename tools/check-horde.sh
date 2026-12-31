#!/bin/bash
# Checks the zombies of the multiplayer server (world/worldserver's horde.rt, world/minds) with world/netwalk's scripted players, on five servers at once: three players in two
# towns (all are told the same, they come into the world out of sight, one goes for a player and then for the other one, they are the same after a restart); the killed (away for
# 20, 30 and 40 min, here 60 times sooner, never back where somebody is, and dead after a restart too); arcade's against hardcore's, which are slower; and 16 players in
# 16 towns on a server that is kept to one processor, whose steps have to stay under 33 ms; and cars and bicycles (heard, who is in a car left alone, a car driven into them, a cyclist caught). About 3 min.
#   bash tools/check-horde.sh [--no-build] [--only LANE[,LANE ...]] [SECONDS]   lanes: meet killed pace full fists heard driver runs cyclist drivers (the last two only when named); how long the 16 walk, 40 if not given; after tools/build-server.sh
# Linux; from Git Bash through tools/wsl.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
[ -x build/worldserver ] || { echo "error: no build/worldserver: run tools/build-server.sh first" >&2; exit 1; }
if [ "${1:-}" = --no-build ]; then shift; else bash tools/check-together.sh --build || exit 1; fi
ONLY=
[ "${1:-}" = --only ] && { ONLY=$2; shift 2; }
SECONDS_OF_WALKING=${1:-40}
O=build/horde
N=build/together/netwalk
mkdir -p "$O"
rm -f "$O"/*.txt "$O"/fell.txt.*
T=$(mktemp -d)
PORT=$((20000 + RANDOM % 20000))
pids=""
trap 'for p in $pids; do kill $p 2>/dev/null; done; rm -rf "$T"' EXIT
# serve NAME PORT [PROCESSOR] [OPTION ...]   its process is in $s; it is kept to the processor, if there is one
serve() {
  local name=$1 port=$2 on=${3:-}
  shift $(($# < 3 ? $# : 3))
  : > "$O/$name.txt"
  ${on:+taskset -c $on} build/worldserver --listen 127.0.0.1:$port --word sesame --save "$T/${name%%-*}" --steps 7200 --log 300 "$@" > "$O/$name.txt" 2>&1 &
  s=$!
  pids="$pids $s"
  for _ in $(seq 300); do grep -q 'listening on' "$O/$name.txt" && break; sleep 0.1; done
}
stop() { kill $s; wait $s; }
# (--caught stay: the players of killed, pace and full have to stay where they are; whom a zombie catches is carried off in meet and fists)
# gather NAME PORT "PLAYERS [full]" TOWN...   players come, the server ends, and they are in these towns in its save
gather() {
  local name=$1 port=$2 n=$3
  shift 3
  serve $name-come $port
  timeout 60 $N come ws://127.0.0.1:$port/ sesame "$O/$name-kept.txt" $n; local rc=$?
  stop
  [ $rc = 0 ] && $N towns "$T/$name" "$O/$name-kept.txt" "$@"
}
# (cars and bicycles: world/netwalk's wheels.rs)
# wheels NAME PORT PART "PLAN"   players come and are put beside vehicles as PLAN says, and then netwalk wheels PART goes on a server of their own
wheels() {
  local name=$1 port=$2 part=$3 plan=$4 rc=0 n
  n=$(wc -w <<< "$plan")
  serve $name-come $port
  timeout 60 $N come ws://127.0.0.1:$port/ sesame "$O/$name-kept.txt" $n || rc=1
  stop
  [ $rc = 0 ] && $N wheels carry "$T/$name" "$O/$name-kept.txt" $plan || return 1
  # (in "heard" everybody has to stay where he is)
  if [ $part = heard ]; then serve $name-1 $port "" --caught stay; else serve $name-1 $port; fi
  timeout 250 $N wheels $part ws://127.0.0.1:$port/ sesame "$O/$name-kept.txt" || rc=1
  stop || rc=1
  return $rc
}
heard() { wheels heard $((PORT + 6)) heard "hits:0 foot:0 falls:0 foot:0 bike:5"; }
# (on one server in five nobody lives near enough to hear the car, and on some none that hears it comes up to it: then once more on another,
# where others live, three times in all. Not when one of them was after somebody in the car.)
driver() {
  local out rc try
  for try in 1 2 3; do
    rc=0; out=$(wheels driver $((PORT + 7)) driver "busy:0 foot:0") || rc=1
    [ $try != 3 ] && [ $rc = 1 ] && grep -q -e ': 0 go to look' -e '^FAIL zombies come up to' <<< "$out" && ! grep -q '^FAIL none is ever after' <<< "$out" || break
    sed 's/^PASS/     passed then:/;s/^FAIL/     failed then:/' <<< "$out"
    echo "     no zombie came by the car: once more, on a server where others live"
    # (the save and what the server keeps beside it, driver.prev among them: the newest of them would be the world again)
    rm -rf "$T/driver" "$T/driver".*
  done
  echo "$out"
  return $rc
}
runs() { wheels runs $((PORT + 10)) runs "busy:0 foot:0"; }
# (a zombie has to come by itself, which took 5 to 144 s of the 150 in 24 runs: so it runs only when it is named, --only cyclist)
cyclist() { wheels cyclist $((PORT + 8)) cyclist "$(printf 'bike:%d ' $(seq 0 11))"; }
meet() {
  local url=ws://127.0.0.1:$PORT/ rc=0
  gather meet $PORT 3 0 0 1 || return 1
  serve meet-1 $PORT "" --steps 9000
  timeout 250 $N horde $url sesame "$O/meet-kept.txt" "$O/folk.txt" || rc=1
  stop || rc=1
  serve meet-2 $PORT
  timeout 60 $N horde-again $url sesame "$O/meet-kept.txt" "$O/folk.txt" || rc=1
  stop || rc=1
  return $rc
}
killed() {
  local url=ws://127.0.0.1:$((PORT + 2))/ rc=0 secret=$RANDOM$RANDOM$RANDOM
  gather killed $((PORT + 2)) 3 0 0 1 || return 1
  serve killed-1 $((PORT + 2)) "" --caught stay --sooner 60 --keeper $(printf %s $secret | sha256sum | cut -c1-64)
  timeout 150 $N killed $url sesame "$O/killed-kept.txt" "$O/dead.txt" $secret || rc=1
  stop || rc=1
  local said counted
  said=$(build/worldserver --check "$T/killed" | sed -n 's/.*, \([0-9]*\) zombies dead,.*/\1/p') counted=$(cat "$O/dead.txt.count")
  if [ "${said:-0}" = "$counted" ]; then echo "PASS the save has all $said that are dead"; else echo "FAIL the save has ${said:-no} dead and not $counted"; rc=1; fi
  serve killed-2 $((PORT + 2)) "" --caught stay
  timeout 60 $N dead $url sesame "$O/killed-kept.txt" "$O/dead.txt" || rc=1
  stop || rc=1
  return $rc
}
# (the stand-in for fights: world/netwalk's standin.rs) four at once on one server, each in a town of its own
fists() {
  local url=ws://127.0.0.1:$((PORT + 5))/ rc=0 p said fell on=()
  $N window-save tools/fixtures/save3-full.bin "$T/fists" && gather fists $((PORT + 5)) "6 full" 0 1 2 3 3 3 || return 1
  serve fists-1 $((PORT + 5)) "" --steps 10800
  for p in caught door back strike; do
    timeout 340 $N fists $p $url sesame "$O/fists-kept.txt" "$O/fell.txt" > "$O/fists-$p.txt" 2>&1 &
    on+=($!)
  done
  for p in ${on[@]}; do wait $p || rc=1; done
  cat "$O"/fists-{caught,door,back,strike}.txt
  stop || rc=1
  cat "$O"/fell.txt.* | sort -u > "$O/fell.txt"
  said=$(build/worldserver --check "$T/fists" | sed -n 's/.*, \([0-9]*\) zombies dead,.*/\1/p') fell=$(wc -l < "$O/fell.txt")
  if [ "$fell" -gt 0 ] && [ "${said:-none}" = "$fell" ]; then echo "PASS the save has the $said that fell, and no other"; else echo "FAIL the save has ${said:-no} dead, and $fell fell"; rc=1; fi
  serve fists-2 $((PORT + 5))
  timeout 60 $N fists again $url sesame "$O/fists-kept.txt" "$O/fell.txt" || rc=1
  stop || rc=1
  return $rc
}
# pace MODE PORT   how fast the zombies of a mode are
pace() {
  local rc=0
  gather $1 $2 3 0 1 2 || return 1
  serve $1-1 $2 "" --caught stay --mode $1
  timeout 180 $N pace ws://127.0.0.1:$2/ sesame "$O/$1-kept.txt" "$O/$1-pace.txt" || rc=1
  stop || rc=1
  return $rc
}
# judge NAME WHAT: what the server of the lane NAME says of its steps with 16, and of what was made too late for them
judge() {
  local name=$1 rc=0 mean worst over n late
  # (the ten seconds in which they come and the towns round them are made are among them)
  grep '^step.* 16 players' "$O/$name-1.txt" > "$O/$name-steps.txt"
  read -r n mean worst over <<< "$(sed 's/.*mean \([0-9]*\) us, worst \([0-9]*\) us.*, \([0-9]*\) longer.*/\1 \2 \3/' "$O/$name-steps.txt" | awk '{ m += $1; w = $2 > w ? $2 : w; o += $3 } END { print NR, (NR ? int(m / NR) : 0), w + 0, o + 0 }')"
  if [ "$n" -ge 2 ] && [ "$mean" -lt 33333 ] && [ $((over * 100)) -lt $((n * 300)) ]; then echo "PASS on one processor its steps take $mean us in the mean, of 33333; $over of $((n * 300)) took longer than that, the worst $worst us"
  else echo "FAIL its steps on one processor: $mean us in the mean, $over of $((n * 300)) longer than a step, the worst $worst us"; rc=1; fi
  late=$(sed 's/.*, \([0-9]*\) chunks late.*/\1/' "$O/$name-steps.txt" | awk '{ n += $1 } END { print n + 0 }')
  if [ "$n" -ge 2 ] && grep -q ' chunks late' "$O/$name-steps.txt" && [ "$late" = 0 ]; then echo "PASS whatever they $2 was made before they came there"
  else echo "FAIL $late chunks were made only when somebody $3 them, in one step"; rc=1; fi
  tail -1 "$O/$name-steps.txt" | sed 's/^/     /'
  return $rc
}
full() {
  local url=ws://127.0.0.1:$((PORT + 1))/ rc=0
  gather full $((PORT + 1)) 16 $(seq 0 15) || return 1
  # one of the processors it may use, not the first, where much of a machine's own work is
  serve full-1 $((PORT + 1)) $(( $(nproc) - 1 )) --caught stay
  timeout 150 $N full $url sesame "$O/full-kept.txt" "$SECONDS_OF_WALKING" || rc=1
  echo "     memory at the most: $(awk '/^VmHWM/ { print int($2 / 1024) }' /proc/$s/status) MB"
  stop || rc=1
  judge full "walk into" "walked into" || rc=1
  return $rc
}
# 16 drivers in 16 towns, on one processor as the 16 who walk. It measures milliseconds, so it runs only when it is named (--only drivers).
drivers() {
  local port=$((PORT + 9)) rc=0 t plan=""
  for t in $(seq 0 15); do plan="$plan drive:$t"; done
  serve drivers-come $port
  timeout 90 $N come ws://127.0.0.1:$port/ sesame "$O/drivers-kept.txt" 16 || rc=1
  stop
  [ $rc = 0 ] && $N wheels carry "$T/drivers" "$O/drivers-kept.txt" $plan || return 1
  serve drivers-1 $port $(( $(nproc) - 1 )) --caught stay
  timeout 250 $N wheels drivers ws://127.0.0.1:$port/ sesame "$O/drivers-kept.txt" "$SECONDS_OF_WALKING" || rc=1
  echo "     memory at the most: $(awk '/^VmHWM/ { print int($2 / 1024) }' /proc/$s/status) MB"
  stop || rc=1
  judge drivers "drive into" "drove into" || rc=1
  return $rc
}
lanes=()
for l in "meet" "killed" "pace arcade $((PORT + 3))" "pace hardcore $((PORT + 4))" "full" "fists" "heard" "driver" "runs" "cyclist" "drivers"; do
  set -- $l
  [ $1 != drivers ] && [ $1 != cyclist ] || [[ ",$ONLY," == *,$1,* ]] || continue
  [ -z "$ONLY" ] || [[ ",$ONLY," == *",$1,"* ]] || continue
  "$@" > "$O/lane-$1-${2:-}.txt" 2>&1 &
  lanes+=("$!:$O/lane-$1-${2:-}.txt")
done
rc=0
for l in "${lanes[@]}"; do
  wait ${l%%:*} || rc=1
  cat "${l#*:}"
done
if [ -z "$ONLY" ] || [[ ",$ONLY," == *,pace,* ]]; then
a=$(cat "$O/arcade-pace.txt" 2>/dev/null) h=$(cat "$O/hardcore-pace.txt" 2>/dev/null)
# (foe.rs: a walker makes 76 to 120 units a second in arcade, 65 to 85 in hardcore)
if [ "${h:-0}" -gt 2000 ] && [ "$h" -lt 2950 ] && [ "${a:-0}" -gt 2950 ]; then echo "PASS arcade's fastest walker is faster than any of hardcore's can be"; else echo "FAIL arcade's fastest walker makes ${a:-nothing} and hardcore's ${h:-nothing} thousandths of a unit a step"; rc=1; fi
fi
if [ $rc = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $rc
