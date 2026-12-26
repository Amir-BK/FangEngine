#!/bin/bash
# Pictures of the island's stairs, one building of every kind that has some, on one sheet to look at (docs/design/stairs.md).
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/stair-sheet.sh NAME [PATTERN [KIND [N]]]
#   PATTERN: only views whose name has it (a grep -E pattern, e.g. 'k11.*up'); KIND [N]: N buildings of one kind (stairview's own arguments).
#   Writes build/shots/stairs-NAME.png and the single pictures build/shots/st-NAME-VIEW.png.   20 s for six pictures, six at a time.
#   VIEWS=FILE takes the views from a file instead: the places an earlier run printed, so that two builds are compared from the same spots.
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
n=$1; pat=${2:-.}; shift; shift
mkdir -p build/shots
if [ -z "$VIEWS" ]; then
  bash tools/wsl.sh EXAMPLES=stairview tools/build-rustc.sh > build/stairview.txt 2>&1 || { tail -20 build/stairview.txt; exit 1; }
  VIEWS=build/stairs-$n.txt
  bash tools/wsl.sh tools/stair-views.sh "$@" > "$VIEWS" || { cat "$VIEWS"; exit 1; }
fi
rm -f build/shots/st-"$n"-*.png
export FRAMES=${FRAMES:-150} SIZE=${SIZE:-960x600}
grep -E "$pat" "$VIEWS" | xargs -P 6 -L 1 bash -c 'bash tools/shot.sh "st-$0-$1" "$2" "$3" "$4" "$5" "$6" FANG_ISLAND=1 FANG_CIVIC=1 FANG_ROADS=1 FANG_VK_VIEW=5 FANG_VK_FAR=0 FANG_VK_CLOUDS=0 > /dev/null' "$n"
python - "$n" "$VIEWS" "$pat" <<'P'
import sys, re, os
from PIL import Image, ImageDraw
n, views, pat = sys.argv[1:4]
names = [l.split()[0] for l in open(views) if re.search(pat, l)]
got = [(m, 'build/shots/st-%s-%s.png' % (n, m)) for m in names]
got = [(m, p) for m, p in got if os.path.exists(p)]
W, H, C = 640, 400, 3
sheet = Image.new('RGB', (W * C, H * ((len(got) + C - 1) // C)))
for i, (m, p) in enumerate(got):
    im = Image.open(p).convert('RGB').resize((W, H), Image.LANCZOS)
    ImageDraw.Draw(im).text((6, 4), m, fill=(255, 255, 0))
    sheet.paste(im, (W * (i % C), H * (i // C)))
sheet.save('build/shots/stairs-%s.png' % n)
print('build/shots/stairs-%s.png: %d of %d views' % (n, len(got), len(names)))
P
