#!/bin/bash
# Pictures of the park before the sword memorial (docs/design/landmarks.md), on one sheet to look at: 49 views, or those one asks for.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/park-sheet.sh NAME [PATTERN]     25 s
#   PATTERN: only views whose name has it (a grep -E pattern, e.g. 'pair|lamp'; r14 to r19 are the places of those reports, w- and x- the carved walls,
#   k- the same along them, where one sees whether a relief has sides).
#   Writes build/shots/rooms-NAME.png and the single pictures build/shots/rm-NAME-VIEW.png. BIN, GAME, LIGHTS, HOLD, JOBS, SIZE: tools/room-sheet.sh.
#   A view is a line below: its name, then where the camera is and what it looks at, each as a o z of the park's own frame on the default island:
#   a from the statue down to the gate, o to its left, z over the sea (the terraces lie at 1150 900 650 526 426, the statue's square at 1400).
#   VIEW="NAME a o z a o z" adds one of your own.
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,10p' "$0"; exit 0; }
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
r19 6560 -150 900  6180 0 650
r19-low 6050 -330 720  6180 60 655
ruins 5950 150 700  5700 372 800
flight 6950 -200 600  6440 60 640
gate 9250 0 520  8925 340 560
banner 4200 -250 1000  4400 -620 1000
over 5900 1500 1500  4700 0 900
w-up 5700 110 870 5720 372 900
w-up1 5920 140 820 5930 372 810
w-up3 5500 100 990 5500 372 1000
w-up4 5750 250 900 5700 372 870
w-hold 5700 -110 870 5720 -372 900
w-hold1 5520 -140 990 5520 -372 960
w-hold2 5740 -130 900 5750 -372 880
w-heads 5920 -180 800 5940 -360 770
w-ban1 4000 -390 990 4000 -630 1000
w-ban2 4500 -390 990 4500 -650 1000
w-ban3 4980 -390 990 4980 -610 1000
w-gate2 8600 -370 560 8880 -370 570
x-fire2 5480 -20 960 5500 -360 960
x-thr 5830 120 830 5850 360 830
x-hold-stair 5850 60 1000 5650 -372 900
x-up-stair 5850 -60 1000 5650 372 900
x-ban15 4470 -20 1010 4470 -630 1010
k-fire 5400 -290 920 5540 -350 900
k-fire2 5640 -300 880 5530 -350 910
k-fall 6080 270 760 5950 350 760
k-throw 5930 280 800 5830 350 790
k-pull 5400 280 930 5500 350 920
k-man 5780 -290 830 5690 -350 850
k-ban 4120 -500 960 4250 -590 950
k-ban2 4700 -480 960 4560 -590 950
k-far 6900 700 900 5700 0 850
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
