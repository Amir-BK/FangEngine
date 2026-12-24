#!/bin/bash
# Measures how much of the forest pops: what changes in the picture because detail goes by distance, and not because anything moved.
# Usage (Git Bash): bash tools/check-forest-pop.sh [STEP]     first: bash tools/wsl.sh tools/build-vk-rustc.sh. About 50 s.
#   The camera stands still, looking north, and only the point that distances are taken from moves on (FANG_VK_FOREST_SHIFT): by STEP metres (default
#   1.5, one frame at 90 m/s, faster than the aeroplanes; on foot always 0.1, one frame at a run) and by 30 m (a chunk, what used to swap at once). Four views: high over the forest, above the
#   crowns, among them on foot, and with a short view (8 chunks). Prints for each the share of the pixels that change by more than 24/255 in any channel, and
#   writes the pictures to build/shots/fpop-*.png. A measurement, not a gate: with the dissolve one frame's share is a few hundredths of a percent.
[ "$1" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
step=$(python -c "print(float('${1:-1.5}') / 3.0)")
one() { # NAME SHIFT X Y ALT PITCH [NAME=value ...]
  local n=$1 s=$2 x=$3 y=$4 a=$5 p=$6; shift 6
  FRAMES=20 bash tools/shot.sh fpop-$n $x $y $a 0 $p FANG_PLAIN=1 FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_LOOK=1 FANG_VK_FILL=1 FANG_VK_FOREST_SHIFT=$s "$@" > /dev/null
}
view() { one $1-0 0 "${@:2}" & one $1-a $step "${@:2}" & one $1-b 10 "${@:2}" & wait; }
view high 1862500 28500 9000 -12
view low 1862500 28500 1500 -12
step=0.0334 view foot 1862500 28500 60 4
view short 1862500 28500 5000 -14 FANG_VK_VIEW=8
python - <<'P'
from PIL import Image, ImageChops
def load(n): return Image.open('build/shots/fpop-%s.png' % n).convert('RGB')
for v in ('high', 'low', 'foot', 'short'):
    line = v
    for s, what in (('a', 'one frame'), ('b', '30 m')):
        d = ImageChops.difference(load(v + '-0'), load(v + '-' + s))
        r, g, b = d.split()
        m = ImageChops.lighter(ImageChops.lighter(r, g), b).histogram()
        line += '  %s: %.3f%% (over 60: %.3f%%)' % (what, 100.0 * sum(m[25:]) / sum(m), 100.0 * sum(m[61:]) / sum(m))
    print(line)
P
