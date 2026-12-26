#!/bin/bash
# NPCs against each other, to see what the numbers of a level are worth (docs/design/npcs.md, "Trying them out"). No window, no graphics card.
# Usage (Git Bash or Linux, after `EXAMPLES=npccheck tools/build-rustc.sh`): bash tools/npc-arena.sh duels|bands|royale|lives|struck [open|town] [TIMES]
#        or: bash tools/npc-arena.sh soak [foot|car|stands] [TIMES] [hardcore] [off] [who]
#        or: bash tools/npc-arena.sh rows build/FILE LEVEL straight|flying [FIGHTS]   what the scripted driver sees and does, to train a model on
#   duels   every gun at three distances, in both kinds of ballistics: how many of its duels the better level wins, how long they take, hits in 100 shots (worse:better). 2 s
#   bands   a lone one of each level against bands of 1 to 5 as they come after no night, 3 and 7 (npc::of_group); `stands`: one who only stands there. 15 s
#           Everybody fights to the end; `bands town 32 bandits`: they are bandits as in the game, who may run, and who lives for two minutes has got rid of them. 30 s
#   struck  the player goes for somebody who did him no harm, with fists, a bat and a pistol: who stands up for himself, who runs, and what it costs the player. 10 s
#   royale  last one standing: 12 of mixed levels in the first town, who begin with nothing: TIMES rounds of each kind of ballistics
#   lives   scavengers alone among the zombies: how long they live, and what they die of
#   soak    20 minutes (MINUTES=n) of the whole game as it comes, TIMES over, round somebody who cannot die: whom one meets, what a step takes (`off`: without NPCs),
#           whether anybody gets stuck, vanishes in sight or changes his mind five times in a second; `who`: everybody who came, and what he was at every ten seconds. 10 s
#   FANG_NPC_TUNE=veteran:reaction:0.3,all:sight:2000 tries other numbers. Everything is in build/npc-arena/. It runs 6 at a time (JOBS=n), at low priority.
[ "$1" = "--help" ] || [ -z "$1" ] && { sed -n '2,14p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}"; run="wsl -d rattle -u root -e" ;; *) run="" ;; esac # (-e: no shell in between, which would take the $ of the jobs)
export MSYS_NO_PATHCONV=1
[ "$1" = rows ] && { $run bash -c 'cd "$0" && nice -n 10 build/npccheck-rustc "$@"' "$W" "$@"; exit $?; }
what=$1; ground=${2:-open}; times=$3
out=build/npc-arena; mkdir -p $out; rm -f $out/$what-*.txt
parts=()
case "$what" in
  duels) for how in straight flying; do for gun in pistol shotgun smg ak rifle mosin; do parts+=("$gun $how $ground ${times:-16}"); done; done ;;
  bands) for how in straight flying; do for l in stands rookie regular veteran elite; do parts+=("$l $how $ground ${times:-24}${4:+ $4}"); done; done ;;
  struck) for l in rookie regular veteran elite; do parts+=("${times:-24} $ground $l"); done ;;
  royale) for how in straight flying; do for k in $(seq 1 ${times:-8}); do parts+=("$k $how"); done; done ;;
  lives) for k in $(seq 1 ${times:-8}); do parts+=("$k"); done ;;
  soak) for k in $(seq 1 ${times:-6}); do parts+=("$k ${MINUTES:-20} ${2:-foot}${4:+ ${*:4}}"); done ;; # (no blank at the end: xargs would take the next line for the rest of this one)
  *) sed -n '2,14p' "$0"; exit 1 ;;
esac
# all in one call: a list of numbered jobs, so many at a time
jobs=""; n=100
for p in "${parts[@]}"; do jobs+="$n $what $p
"; n=$((n + 1)); done
printf '%s' "$jobs" | $run env FANG_NPC_TUNE="$FANG_NPC_TUNE" xargs -P "${JOBS:-6}" -L 1 bash -c 'k=$1; shift; cd "$0" && nice -n 10 build/npccheck-rustc "$@" > build/npc-arena/$1-$k.txt 2>&1' "$W"
case "$what" in
  duels) echo "                              | rookie:regular | regular:veteran | veteran:elite | rookie:elite     (won by the better one in 100, seconds, hits in 100 shots)" ;;
  bands) echo "                                | size of the band : won by the lone one, seconds" ;;
esac
cat $out/$what-*.txt | grep -v "^seat"
if [ "$what" = royale ]; then
  for how in straight flying; do echo "$how: won by $(cat $out/royale-*.txt | awk -v h=$how '$3 == h { w[$5]++; t += $7; n++ } END { for (k in w) printf "%s %d, ", k, w[k]; printf "after %d s", t / (n ? n : 1) }')"; done
  for l in rookie regular veteran elite; do
    cat $out/royale-*.txt | awk -v l=$l '$1 == "seat" && $2 == l { n++; w += $3; g += $4; k += $5; t += $6 } END { if (n) printf "%-8s %4d places: %3d %% win, %3d %% find a gun, %.2f kills, live %d s\n", l, n, w * 100 / n + 0.5, g * 100 / n + 0.5, k / n, t / n }'
  done
fi
