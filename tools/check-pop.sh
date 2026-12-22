#!/bin/bash
# Measures popping: how much the picture between 720 m and 1.3 km changes when real chunks replace their stand-ins, offscreen and deterministic.
# Usage (Git Bash): bash tools/check-pop.sh [--quick] [--json] [--null] [--view X,Y,ALT,HEADING,PITCH] [NAME ...] [FANG_X=value ...]
#   first: bash tools/wsl.sh tools/build-vk-rustc.sh. It is a measurement, not a gate: the exit status is 0 unless a render failed.
#   --quick three views (under a minute); --json also writes build/pop/pop.json; --view looks somewhere else (repeatable; units as tools/shot.sh);
#   NAME runs only the named views (tools/pop/pop.mjs lists them); FANG_X=value goes to the program, both renders.
#   --null compares view 48 instead of 24 against 44: nothing differs there, so the numbers must be 0 (a check of the tool itself;
#   its files are build/pop/null-*).
#   One summary line per view and a total; pictures in build/pop/: NAME-crop.png (the three worst places: stand-in | truth | difference,
#   3x), NAME-diff.png (the ring, the difference coloured by cause), NAME-standin.png and NAME-truth.png (the two renders).
#   How: each view is rendered with chunk view 24 (stand-ins beyond 720 m) and 44 (real chunks to 1.3 km). The ring is the chunks 25 to 42
#   from the camera's chunk (a square, 750 m to 1.3 km), found per pixel from its distance (a render in black and in white fog). A pixel
#   differs when no pixel next to its twin is within 24/255. Causes (water, road, house, tree, terrain) are guessed from the two colours:
#   rough. "ground tone" is stand-in minus truth (r,g,b) over pixels that are ground in both; "near" is the share of pixels that differ
#   inside 22 chunks, where both renders draw the same chunks: it must be 0.0.
#   Limits: it compares still pictures (not tiles arriving late, and not the detail radius at 480 m); the chunks of the ring are the plain
#   variant, as at the moment of the swap; distances are good to about 10 m; a percentage is of the ring, so small things read small.
#   "terrain" is also where the guess gives up: brightly lit and autumn-coloured tree faces count there, so "tree" reads low.
[ "$1" = "--help" ] && { sed -n '2,19p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
exec node tools/pop/pop.mjs "$@"
