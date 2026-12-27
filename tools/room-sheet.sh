#!/bin/bash
# Pictures of houses and their rooms from outside and inside, on one sheet to look at (docs/design/bleak.md).
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/room-sheet.sh NAME [PATTERN [N [KIND]]]
#   PATTERN: only views whose name has it (a grep -E pattern, e.g. 'living|kitchen'); N homes (default 4), or N buildings of a KIND (its
#   number, worldgen's civic.rs). Writes build/shots/rooms-NAME.png and the single pictures build/shots/rm-NAME-VIEW.png.
#   VIEWS=FILE takes the views from a file: the places an earlier run printed (build/rooms-NAME.txt), so that two builds are compared from the same spots
#   (tools/bleak-views.txt: a house, the barracks and the control tower); BIN=NAME with another program of build/ (shot.sh).
#   GAME="NAME=value ..." goes to the program, default late morning with the power out as in survival: FANG_TIME=11:30 FANG_DARK=1 (2: and a torch).
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,9p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
n=$1; pat=${2:-.}; shift; shift
mkdir -p build/shots
if [ -z "$VIEWS" ]; then
  bash tools/wsl.sh EXAMPLES=roomview tools/build-rustc.sh > build/roomview.txt 2>&1 || { tail -20 build/roomview.txt; exit 1; }
  VIEWS=build/rooms-$n.txt
  bash tools/wsl.sh tools/room-views.sh "$@" > "$VIEWS" || { cat "$VIEWS"; exit 1; }
fi
rm -f build/shots/rm-"$n"-*.png
export FRAMES=${FRAMES:-150} SIZE=${SIZE:-960x600} GAME=${GAME-FANG_TIME=11:30 FANG_DARK=1}
# (starts 1.2 s apart: the graphics driver may crash when several start at once)
i=0
while read -r v x y a h p; do
  ( sleep $(( i * 12 / 10 )); bash tools/shot.sh "rm-$n-$v" "$x" "$y" "$a" "$h" "$p" FANG_ISLAND=1 FANG_CIVIC=1 FANG_ROADS=1 FANG_VK_VIEW=5 FANG_VK_FAR=0 FANG_VK_CLOUDS=0 FANG_VK_HUD=0 $GAME > /dev/null ) < /dev/null &
  i=$((i + 1))
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-5}" ]; do wait -n || true; i=0; done
done < <(grep -v "^#" "$VIEWS" | grep -E "$pat")
wait
python - "$n" "$VIEWS" "$pat" <<'P'
import sys, re, os
from PIL import Image, ImageDraw
n, views, pat = sys.argv[1:4]
names = [l.split()[0] for l in open(views) if l.strip() and l[0] != '#' and re.search(pat, l)]
got = [(m, 'build/shots/rm-%s-%s.png' % (n, m)) for m in names]
got = [(m, p) for m, p in got if os.path.exists(p)]
W, H, C = 640, 400, 3
sheet = Image.new('RGB', (W * C, H * max((len(got) + C - 1) // C, 1)))
for i, (m, p) in enumerate(got):
    im = Image.open(p).convert('RGB').resize((W, H), Image.LANCZOS)
    ImageDraw.Draw(im).text((6, 4), m, fill=(255, 255, 0))
    sheet.paste(im, (W * (i % C), H * (i // C)))
sheet.save('build/shots/rooms-%s.png' % n)
print('build/shots/rooms-%s.png: %d of %d views' % (n, len(got), len(names)))
P
