#!/bin/bash
# Pictures of the park before the sword memorial (docs/design/landmarks.md), on one sheet to look at: 21 views, or those one asks for.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/park-sheet.sh NAME [PATTERN]     25 s
#   PATTERN: only views whose name has it (a grep -E pattern, e.g. 'pair|lamp'; r14 to r18 are the places of those reports).
#   Writes build/shots/rooms-NAME.png and the single pictures build/shots/rm-NAME-VIEW.png. BIN, GAME, LIGHTS, HOLD, JOBS, SIZE: tools/room-sheet.sh.
#   A view is a line below: its name, then where the camera is and what it looks at, each as a o z of the park's own frame on the default island:
#   a from the statue down to the gate, o to its left, z over the sea (the terraces lie at 1150 900 650 526 426, the statue's square at 1400).
#   VIEW="NAME a o z a o z" adds one of your own.
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,9p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
mkdir -p build
{ cat <<'V'
r14 2020 40 1225  1500 0 1290
r14side 1900 -520 1260  1450 0 1270
r15 2420 -150 1225  2300 60 1200
hall 2560 0 1215  2300 0 1260
wreath 2420 60 1190  2374 14 1170
tent 2470 60 1230  2320 188 1175
r16 4100 330 990  4320 565 1010
pair0 3720 260 1000  3720 565 1030
pair1 4012 260 1000  4012 565 1030
pair2 4304 260 1000  4304 565 1030
pair3 4596 260 1000  4596 565 1030
pair4 4888 260 1000  4888 565 1030
pair5 5180 260 1000  5180 565 1030
r17 7060 180 590  7300 260 640
lamp 7180 130 610  7110 228 640
r18 8290 -80 545  7400 60 690
ruins 5950 150 700  5700 372 800
flight 6950 -200 600  6440 60 640
gate 9250 0 520  8925 340 560
banner 4200 -250 1000  4400 -620 1000
over 5900 1500 1500  4700 0 900
V
[ -z "$VIEW" ] || echo "$VIEW"; } > build/park-frame.txt
python - > build/park-views.txt <<'P'
from math import atan2, degrees, hypot
X, Y, U, V = -19891.1, -20440.2, 0.3420201, -0.9396926
at = lambda a, o: (X + U * a - V * o, Y + V * a + U * o)
for l in open('build/park-frame.txt'):
    n, *c = l.split()
    a, o, z, a1, o1, z1 = map(float, c)
    (x, y), (x1, y1) = at(a, o), at(a1, o1)
    print(n, '%.0f %.0f %.0f %.1f %.1f' % (x, y, z, degrees(atan2(x1 - x, y - y1)) % 360, degrees(atan2(z1 - z, hypot(x1 - x, y1 - y)))))
P
VIEWS=build/park-views.txt GAME="${GAME-FANG_TIME=12:20}" bash tools/room-sheet.sh "$1" "${2:-.}"
