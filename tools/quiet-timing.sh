#!/bin/bash
# Compares the frame times of two builds of the game on a quiet machine: old, new, old, new, while new builds and checks of all checkouts wait.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/quiet-timing.sh OLD NEW [NAME=value ...]     about 4 min
#   OLD and NEW are binaries (paths in this checkout); the NAME=value pairs go to both. The last line is the verdict:
#   SAME, SLOWER or FASTER (by more than 10 %), or UNJUDGED: the same program differed from itself by more than 10 %, so the machine was busy
#   and the numbers say nothing. What was running already is waited for, at most 3 minutes (tools/wsl.sh holds back what is new).
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
old=$1 new=$2; shift 2 || exit 2
[ -x "$old" ] && [ -x "$new" ] || { echo "quiet-timing.sh: $old or $new is missing" >&2; exit 2; }
exec 8> /tmp/fang-quiet.lock
flock 8
trap 'rm -f /tmp/fang-quiet' EXIT
trap 'exit 1' INT TERM
touch /tmp/fang-quiet

# how much of the processors was busy in the last 5 seconds, in percent
busy() {
  local a b
  a=$(awk '/^cpu /{print $2+$3+$4+$7+$8, $5+$6}' /proc/stat); sleep 5
  b=$(awk '/^cpu /{print $2+$3+$4+$7+$8, $5+$6}' /proc/stat)
  echo "$a $b" | awk '{u=$3-$1; i=$4-$2; printf "%d", 100*u/(u+i+0.001)}'
}
for _ in $(seq 36); do p=$(busy); [ "$p" -gt 8 ] || break; done
echo "processors busy before: $p %"
fly() {  # BINARY NAME [NAME=value ...]: its mean frame time in ms
  local b=$1 n=$2; shift 2
  touch /tmp/fang-quiet
  BIN=$b SECS=${SECS:-35} bash tools/flight-timing.sh "$n" "$@" > /dev/null 2>&1
  sed -n 's/.*frame time mean \([0-9.]*\) ms.*/\1/p' "build/timing-$n.log" | tail -n 1
}
a1=$(fly "$old" quiet-old1 "$@"); b1=$(fly "$new" quiet-new1 "$@")
a2=$(fly "$old" quiet-old2 "$@"); b2=$(fly "$new" quiet-new2 "$@")
echo "mean frame, ms: old $a1 $a2, new $b1 $b2"
for v in "$a1" "$a2" "$b1" "$b2"; do [ -n "$v" ] || { echo "UNJUDGED a flight gave no time (build/timing-quiet-*.log)"; exit 1; }; done
echo "$a1 $a2 $b1 $b2" | awk '
  function lo(x,y){return x<y?x:y} function hi(x,y){return x>y?x:y}
  { na=hi($1,$2)/lo($1,$2)-1; nb=hi($3,$4)/lo($3,$4)-1; c=lo($3,$4)/lo($1,$2)-1
    if (na>0.1||nb>0.1) v="UNJUDGED"; else if (c>0.1) v="SLOWER"; else if (c<-0.1) v="FASTER"; else v="SAME"
    printf "%s %.2f ms to %.2f ms (%+.0f %%); the same program differed by %.0f %%\n", v, lo($1,$2), lo($3,$4), 100*c, 100*hi(na,nb) }'
