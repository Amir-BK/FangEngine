#!/bin/bash
# Measures popping: what changes in the picture because of how far away a thing is or when it arrives, not because it moved, offscreen and deterministic.
# Usage (Git Bash): bash tools/check-pop.sh [--detail] [--quick] [--json] [--null] [--view X,Y,ALT,HEADING,PITCH] [NAME ...] [FANG_X=value ...]
#                   bash tools/check-pop.sh --motion [--json] [--null] [--frames N] [FANG_X=value ...]
#   first: bash tools/wsl.sh tools/build-vk-rustc.sh. It is a measurement, not a gate: the exit status is 0 unless a render failed.
#   Three modes: stand-ins against real chunks (still pictures, the default), the detail ring (--detail, still) and popping in time (--motion).
#   Still modes (80 s each):
#   --quick three views (under a minute); --json also writes build/pop/pop.json (detail-pop.json); --view looks somewhere else
#   (repeatable; units as tools/shot.sh); NAME runs only the named views (tools/pop/pop.mjs lists them); FANG_X=value goes to the program,
#   both renders. --null compares view 48 instead of 24 against 44 (--detail: detail radius 32 instead of 16 against 24): nothing differs
#   there, so the numbers must be 0 (a check of the tool itself; its files are null-*).
#   One summary line per view and a total; pictures in build/pop/: NAME-crop.png (the three worst places: stand-in | truth | difference,
#   3x), NAME-diff.png (the ring, the difference coloured by cause), NAME-standin.png and NAME-truth.png (the two renders). The detail
#   ring's files and lines are detail-NAME, and there "stand-in" is the usual detail radius and "truth" the larger one.
#   How: each view is rendered with chunk view 24 (stand-ins beyond 720 m) and 44 (real chunks to 1.3 km). The ring is the chunks 25 to 42
#   from the camera's chunk (a square, 750 m to 1.3 km), found per pixel from its distance (a render in black and in white fog). A pixel
#   differs when no pixel next to its twin is within 24/255. Causes (water, road, house, tree, terrain) are guessed from the two colours:
#   rough. "ground tone" is stand-in minus truth (r,g,b) over pixels that are ground in both; "near" is the share of pixels that differ
#   inside 22 chunks, where both renders draw the same chunks: it must be 0.0 without the richer look, and with it (FANG_VK_LOOK=1) if
#   FANG_VK_JOIN=0 is given: else the chunks' ground gives way to the far ground from 62% of the view on, which is another place in each.
#   --detail: view 24 both times, detail radius 16 (FANG_VK_DETAIL) against 24; the ring is the chunks 18 to 24 away (a disc: 540 to
#   720 m), near is 14 chunks, and the views are lower and nearer. Approaching, a chunk swaps at 16 chunks (480 m), where the difference
#   is larger than what this ring shows (only a chunk that moves away waits for 18).
#   Limits of the still modes: the chunks of the ring are built at once (the plain variant in the default mode); distances are good to
#   about 10 m; a percentage is of the ring, so small things read small. "terrain" is also where the guess gives up: brightly lit and
#   autumn-coloured tree faces count there, so "tree" reads low.
#   --motion (about 4 min): the autopilot's circuit (11400 frames at 60 Hz, 3 minutes of flight: take-off, left-hand circuit, landing) with
#   the chase camera, 640x360, the view and stand-ins filled in the first 200 frames, then streamed as usual. A pop is at least 12 pixels
#   (with a 2 x 2 core) that the camera's motion does not explain: the program prints its pose and puts each pixel's distance in the alpha
#   byte (FANG_VK_POSE, FANG_VK_RANGE=alpha), a pixel is looked for where it was 1 and 7 frames before (appeared) or will be 1 and 7 after
#   (vanished), and must hold there. The aircraft (nearer than 40 m in the middle of the frame) is left out; the sky does not change by
#   enough to count. Report: events and pixels by distance and kind, and two crop sheets in build/pop/ (before | after | popped):
#   motion-crops.png (the ten strongest) and motion-near-crops.png (the ten strongest nearer than 1100 m). --json: build/pop/motion.json,
#   every event. FANG_X=value goes to the program (files then motion-set*): e.g. FANG_VK_VIEW=6 (chunks pop in close by) or
#   FANG_VK_DETAIL=5 (the detail swap at 150 m) to see it fire. --frames N: only the first N frames.
#   --null: two flights on which nothing can pop (a free camera that looks round, climbs and sinks with everything built each frame, and
#   the circuit with no stand-ins, one detail variant and the view's edge in full fog): expect 0, or a few events of some tens of pixels
#   beyond 2.4 km (the far ground's own flicker).
#   Limits of --motion: offscreen the chunk budget is 3 a frame, in a window 2 ms a frame, so late arrivals differ there
#   (FANG_VK_STREAM_MS does nothing here); popping at the start of the game is not looked at; a change under 24/255, or thinner than
#   2 pixels at 640x360, is not seen, so faint swaps and small far things read low; a thing that pops among things of its colour can hide;
#   beyond 2.4 km all is one distance; the circuit stays within reach of the far maps, so no far-map swap is in it.
[ "$1" = "--help" ] && { sed -n '2,42p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
exec node tools/pop/pop.mjs "$@"
