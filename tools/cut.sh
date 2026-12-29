#!/bin/bash
# Cuts one short film out of the films of scenes, by an edit list; the scenes are not filmed again.
# Usage (Git Bash, after tools/film.sh or reel.sh): bash tools/cut.sh LIST.cut [OUT.mp4]    (OUT: build/films/LIST.mp4, and a sheet LIST.png)
#   A line of the list: NAME FROM TO [xK]     seconds FROM to TO of build/films/NAME.mp4; xK: K times as fast (a whole number), its frames blended
#   FILM=1  first films those seconds of every scene in the list, black between them (tools/film.sh with its SIZE, FINAL ...; AT_ONCE=2), as build/films/NAME-cut.mp4
#   # begins a comment. FPS=50 (of the film, and of FILM=1), CRF=N (19; larger is smaller), FADE=S (0.5: out of black at the start, into it at the end), TILES=N (40).
[ "$1" = "--help" ] || [ -z "$1" ] && { sed -n '2,7p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 2
[ -f "$1" ] || { echo "cut: there is no $1" >&2; exit 2; }
D=build/films
name=$(basename "$1" .cut)
out=${2:-$D/$name.mp4}
FADE=${FADE:-0.5}
export FPS=${FPS:-50}
if [ "$FILM" = 1 ]; then
  one() { # SCENE NAME FROM TO SPANS WAIT: the first ones start 1.5 s apart, for AMD's driver may crash when several start at once
    sleep "$6"; rm -f "build/films/$2-cut.from"
    FROM=$3 TO=$4 SPANS=$5 bash tools/film.sh "$1" "$2-cut" > "build/films/$2-cut.reel" 2>&1 && echo "$3" > "build/films/$2-cut.from" || { echo "FAIL $2: $(grep -E "line [0-9]|failed" "build/films/$2-cut.reel" | head -3)"; exit 1; }
  }
  export -f one
  mkdir -p $D; dir=$(dirname "$1")
  sed 's/#.*//; s/\r//' "$1" | awk -v d="$dir" -v m="${AT_ONCE:-2}" 'NF { if (!($1 in a)) { o[n++] = $1; a[$1] = $2; b[$1] = $3 } else s[$1] = s[$1] ","; s[$1] = s[$1] $2 "-" $3; if ($2 < a[$1]) a[$1] = $2; if ($3 > b[$1]) b[$1] = $3 }
    END { for (i = 0; i < n; i++) print d "/" o[i] ".scene", o[i], a[o[i]], b[o[i]], s[o[i]], i < m ? i * 1.5 : 0 }' | xargs -L 1 -P "${AT_ONCE:-2}" bash -c 'one "$@"' _ || exit 1
fi
inputs=() graph= joined= n=0 total=0
while read -r film from to fast rest; do
  [ -n "$film" ] || continue
  f="$D/$film.mp4" skip=0
  # (only its seconds, when they were filmed for a list)
  [ -s "$D/$film-cut.from" ] && [ ! "$f" -nt "$D/$film-cut.mp4" ] && f="$D/$film-cut.mp4" && skip=$(cat "$D/$film-cut.from")
  [ -s "$f" ] || { echo "cut: there is no $f (film the scene first)" >&2; exit 2; }
  k=${fast#x}; k=${k:-1}
  [[ "$k" =~ ^[1-9][0-9]*$ && -z "$rest" ]] || { echo "cut: expected NAME FROM TO [xK], found '$film $from $to $fast $rest'" >&2; exit 2; }
  long=$(awk -v a="$from" -v b="$to" -v k="$k" 'BEGIN { if (b <= a) exit 1; printf "%.3f", (b - a) / k }') || { echo "cut: $film: $to is not after $from" >&2; exit 2; }
  inputs+=(-ss "$(awk -v a="$from" -v s="$skip" 'BEGIN { print a - s }')" -t "$(awk -v a="$from" -v b="$to" 'BEGIN { print b - a }')" -i "$f")
  picture="null" sound="anull"
  if [ "$k" -gt 1 ]; then
    picture="tmix=frames=$k,setpts=PTS/$k"
    sound="atempo=$k,volume=0.6"
    [ "$k" -gt 2 ] && sound="atempo=2,atempo=$(awk -v k="$k" 'BEGIN { print k / 2 }'),volume=0.5"
  fi
  graph+="[$n:v]setpts=PTS-STARTPTS,$picture,fps=$FPS,format=yuv420p,setsar=1[v$n];"
  # (4 hundredths of a second of fade, or a cut clicks)
  graph+="[$n:a]asetpts=PTS-STARTPTS,$sound,apad,atrim=0:$long,afade=t=in:d=0.04,afade=t=out:st=$(awk -v l="$long" 'BEGIN { print l - 0.04 }'):d=0.04[a$n];"
  joined+="[v$n][a$n]"
  total=$(awk -v t="$total" -v l="$long" 'BEGIN { print t + l }')
  n=$((n + 1))
done < <(sed 's/#.*//; s/\r//' "$1")
[ "$n" -gt 0 ] || { echo "cut: $1 has no line with a film" >&2; exit 2; }
end=$(awk -v t="$total" -v f="$FADE" 'BEGIN { print t - f }')
graph+="${joined}concat=n=$n:v=1:a=1[v][a];[v]fade=t=in:d=$FADE,fade=t=out:st=$end:d=$FADE[vo];[a]afade=t=out:st=$end:d=$FADE[ao]"
ffmpeg -v error -y "${inputs[@]}" -filter_complex "$graph" -map "[vo]" -map "[ao]" -c:v libx264 -crf "${CRF:-19}" -preset medium -c:a aac -b:a 160k -movflags +faststart "$out" || exit 1
t=${TILES:-40}
ffmpeg -v error -y -i "$out" -vf "fps=$t/$total,scale=426:-1,tile=5x$(((t + 4) / 5))" -frames:v 1 "${out%.mp4}.png"
echo "wrote $out: $n pieces, $total s"
