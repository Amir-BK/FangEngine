#!/bin/bash
# Pictures of houses and their rooms from outside and inside, on one sheet to look at (docs/design/bleak.md).
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/room-sheet.sh NAME [PATTERN [N [KIND]]]
#   PATTERN: only views whose name has it (a grep -E pattern, e.g. 'living|kitchen'); N homes (default 4), or N buildings of a KIND (its
#   number, worldgen's civic.rs). Writes build/shots/rooms-NAME.png and the single pictures build/shots/rm-NAME-VIEW.png.
#   VIEWS=FILE takes the views from a file: the places an earlier run printed (build/rooms-NAME.txt), so that two builds are compared from the same spots
#   (tools/bleak-views.txt: a house, the barracks and the control tower); BIN=NAME with another program of build/ (shot.sh).
#   GAME="NAME=value ..." goes to the program, default late morning with the power out as in survival: FANG_TIME=11:30 FANG_DARK=1 (2: and a torch).
#   LIGHTS="day dark night" makes a sheet in each of these lights at once, NAME-day and so on: 11:30 with the power, 11:30 without, 23:00 with a torch.
#   One run of the program takes the pictures of many places (FANG_VK_TOUR), HOLD frames at each (default 60: the camera takes that long to come to rest); JOBS=n runs a sheet (default 2, the views shared out).
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,11p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
n=$1; pat=${2:-.}; shift; shift
mkdir -p build/shots
if [ -z "$VIEWS" ]; then
  bash tools/wsl.sh EXAMPLES=roomview tools/build-rustc.sh > build/roomview.txt 2>&1 || { tail -20 build/roomview.txt; exit 1; }
  VIEWS=build/rooms-$n.txt
  bash tools/wsl.sh tools/room-views.sh "$@" > "$VIEWS" || { cat "$VIEWS"; exit 1; }
fi
hold=${HOLD:-60}; jobs=${JOBS:-2}
export SIZE=${SIZE:-960x600}
mapfile -t list < <(grep -v "^#" "$VIEWS" | grep -E "$pat")
[ ${#list[@]} -gt 0 ] || { echo "room-sheet: no view has '$pat'"; exit 1; }
[ "$jobs" -le ${#list[@]} ] || jobs=${#list[@]}

# The pictures of views $2 to $3 - 1 of the list for sheet $1; $4 and what follows go to the program.
visit() {
  local s=$1 from=$2 to=$3 at="" first="" k v x y a h p f; shift 3
  for ((k = from; k < to; k++)); do
    read -r v x y a h p <<< "${list[k]}"
    if [ -z "$first" ]; then first="$x $y $a $h $p"; else at="$at/$x,$y,$a,$h,$p"; fi
  done
  FRAMES=$((hold * (to - from))) EVERY=$hold bash tools/shot.sh "rm-$s-run$from" $first FANG_ISLAND=1 FANG_CIVIC=1 FANG_ROADS=1 FANG_VK_VIEW=5 FANG_VK_FAR=0 \
    FANG_VK_CLOUDS=0 FANG_VK_HUD=0 "FANG_VK_TOUR=$hold:${at#/}" "$@" > /dev/null
  for ((k = from; k < to; k++)); do
    read -r v x <<< "${list[k]}"
    f=build/shots/rm-$s-run$from-$(printf %04d $((hold * (k - from + 1)))).png
    [ -f "$f" ] && mv "$f" "build/shots/rm-$s-$v.png"
  done
  rm -f build/shots/rm-"$s-run$from".*
}

# (starts 1.2 s apart: the graphics driver may crash when several start at once)
i=0; sheets=""
for light in ${LIGHTS:-one}; do
  case $light in
    one) s=$n; game=${GAME-FANG_TIME=11:30 FANG_DARK=1} ;;
    day) s=$n-$light; game="FANG_TIME=11:30 $GAME" ;;
    dark) s=$n-$light; game="FANG_TIME=11:30 FANG_DARK=1 $GAME" ;;
    night) s=$n-$light; game="FANG_TIME=23:00 FANG_DARK=2 $GAME" ;;
    *) echo "room-sheet: LIGHTS are day, dark and night"; exit 1 ;;
  esac
  sheets="$sheets $s"
  for l in "${list[@]}"; do rm -f "build/shots/rm-$s-${l%% *}.png"; done
  for ((j = 0; j < jobs; j++)); do
    ( sleep "$((i * 12 / 10)).$((i * 12 % 10))"; visit "$s" $((j * ${#list[@]} / jobs)) $(((j + 1) * ${#list[@]} / jobs)) $game ) < /dev/null &
    i=$((i + 1))
  done
done
wait
python - "$VIEWS" "$pat" $sheets <<'P'
import sys, re, os
from PIL import Image, ImageDraw
views, pat = sys.argv[1:3]
names = [l.split()[0] for l in open(views) if l.strip() and l[0] != '#' and re.search(pat, l)]
bad = 0
for n in sys.argv[3:]:
    got = [(m, 'build/shots/rm-%s-%s.png' % (n, m)) for m in names]
    got = [(m, p) for m, p in got if os.path.exists(p)]
    W, H, C = 640, 400, 3
    sheet = Image.new('RGB', (W * C, H * max((len(got) + C - 1) // C, 1)))
    for i, (m, p) in enumerate(got):
        im = Image.open(p).convert('RGB').resize((W, H), Image.LANCZOS)
        ImageDraw.Draw(im).text((6, 4), m, fill=(255, 255, 0))
        sheet.paste(im, (W * (i % C), H * (i // C)))
    sheet.save('build/shots/rooms-%s.png' % n)
    bad += len(got) < len(names)
    print('build/shots/rooms-%s.png: %d of %d views' % (n, len(got), len(names)))
sys.exit(bad > 0)
P
