# The look, second round

The first round (FANG_VK_LOOK=1: shadows, materials, sky, detailed houses) left these things looking cheap, seen on pictures at eye height, from
a car and from the air: bare blurry ground, toy trees, flat water with polygon edges, gardens with nothing in them, no contact shadows, a screen
full of debug text, empty rooms. Five slices, one branch and one worktree each, built side by side. Style: a clean, slightly stylised low-poly world with good
light, not photorealism. A thing that looks odd at eye height is worse than a thing that is missing.

## Rules for all five

- **Off is as before.** All of it is behind the look (`FANG_VK_LOOK=1`; in worldlib `Pal.rich`, set through `World::set_rich`). With the look off every
  frame, obstacle and text is byte for byte as before: `bash tools/check-frames.sh`, and compare pictures of this branch's base at two more scenes.
- **What the world is made of does not change for the rules of the game** unless the slice says so: positions of trees, rocks, houses, roads, cars stay.
- **Cost.** At 1280 x 720 with the far view, a slice may add at most about 1 ms a frame (`tools/flight-timing.sh`, off and on, twice each, back to back) and keep the
  chunk budget: no frame builds noticeably more than now. Measure, and say the numbers.
- **No pops.** Near detail fades or shrinks out with distance instead of appearing at a line.
- **Dialect.** std only, no crates, no unsafe outside fangvk, no traits, generics, macros, closures or iterator adapters in the libraries; `fang::math` for sin, cos,
  atan2. Integer overflow aborts under Rattle: careful with unsigned subtraction, wrapping_* for hashes. Deterministic: hashes of the place, no clock (the frame count or the
  game's own time for motion).
- **Only our own.** Port from ZombieGame's own source (D:/Repositories/ZombieGame/public, read only) or write new. No textures, no models, nothing from vendor/, assets/ or
  its furniture-library.js, nothing downloaded.
- **Build and check** in the slice's own worktree, from Git Bash: `bash tools/wsl.sh EXAMPLES=world tools/build-rustc.sh`, `bash tools/wsl.sh tools/build-vk-rustc.sh`, `bash tools/check-frames.sh`,
  `bash tools/shot.sh NAME X Y ALT HEADING PITCH FANG_VK_LOOK=1 FANG_CARS=1`. After a shader change `bash tools/wsl.sh tools/shaders.sh`; never edit spv.rs by hand. One build at a time in a worktree; other independent
  slow things at the same time. Never a visible window. No Rattle compiler, no proofs, no push, no merge: the lead does those.
- **Look at your pictures** and compare before and after from the same place. Useful places on the default seed (x y alt heading pitch): street 1613390 -274665 655 300 -12; town from
  the air 1627130 -262805 12000 297 -8; lake 3350 -8292 1353 0 -20 (the origin town); the start of the game is near 0 0 and is where people look first, at eye height (60 to 120 above the ground).
- **Others' files.** Another session works in farforest.rs, farhouses.rs, farroads.rs, farmap.rs, airfield.rs, window_win.rs and worldvk/src/trees.rs: leave them alone. Branch `houses` changes town.rs, world.rs, collide.rs,
  character.rs, obstacle.rs: keep out of them unless the slice names one. Everyone touches worldvk/src/main.rs and the READMEs: one small local change.
- **Leave behind:** a short section here under "As built", a sentence in README.md if the user has something new to switch or press, tests or checks where there is logic to test, commits with the trailer
  `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Plain, simple English, no em dashes, comments say why.

## 1. Plants (branch `look-plants`)

Owns: scatter.rs, a new groundcover.rs, new plant meshes, the FOLIAGE and GROUND parts of look.frag. Ground cover near the camera (to about 60 m, fading): grass tufts in clumps, flowers, ferns or
bushes by biome and zone, thicker at forest edges, never on roads, pads, aprons, water or in houses; swaying a little in the wind. Better near trees: round crowns made of several irregular clumps with
depth and light through them, pines with real tiers and drooping edges, trunks with roots, some variety in size, lean and tint, the odd bush. Same place, height, crown width and colour as now,
so the far trees still match and obstacles stay.

## 2. Water (branch `look-water`)

Owns: the WATER part of look.frag and look.glsl, the water colour and shore of chunk.rs. Moving waves (small, slow), a reflection of the sky with the sun's glitter, colour by real depth without the
triangles showing, a soft shore line: wet sand, a little foam, water that thins out to clear at the edge instead of a hard polygon. Good from 1 m above it and from the air, and the seam to the far water does not show.

## 3. The screen (branch `look-screen`)

Owns: new fangvk/src/gpu/post.rs and post shaders, the HUD (hud shaders, the text worldvk puts on the screen). Ambient occlusion from the depth buffer (contact shadows under cars, eaves, porches, in room corners),
a soft bloom on the sun and lit windows only, edges smoothed (check first what antialiasing there is), a gentle colour grade: the greens are too yellow. In the look the HUD is clean: no debug lines; a small speed and height or km/h when flying or driving, a short key hint
that fades after some seconds of game time; H (or a free key) brings the full debug text back. Smooth, well shaped letters instead of the pixel font (drawn from our own strokes, no font files).

## 4. Town dressing (branch `look-town`)

Owns: a new townprops.rs with one small hook in chunk.rs, new obstacle kinds only if needed. Along streets and round houses: garden fences and hedges with gates in line with the front door (ZombieGame: yard-fences.js, fence-shape.js),
paths from the door to the street, drives beside the house, street lamps (street-lamps.js) and wooden poles with wires, mailboxes, bins, benches, a few signs, a hydrant; back gardens with a shed, a
washing line, a vegetable patch. Placed by rules from HouseSpec and the streets of both town types. Lamps, poles, fences and hedges stop people and cars; doors, drives, parked cars and junctions stay free (`tools/check-cars.sh`, rustc part, still passes with the look on and off).

## 5. Furniture (branch `look-rooms`, on top of the planner)

Owns: new worldgen/src/furnish.rs (which piece stands where in a HousePlan, pure) and new worldlib/src/furniture.rs (their meshes and boxes). Per room kind as ZombieGame's ROOM_FURNITURE (furniture-types.js; the shapes of
PIECE_PARTS in furniture-models.js are ours to port): bed, wardrobe, nightstand, desk, sofa, armchair, coffee table, rug, bookshelf, tv, dining table with chairs, counter, stove, fridge, sink, bath, toilet, lamps, pictures. Real sizes for a figure of 60 units
(1.8 m): a counter is 30 high. Backs to walls, clear of doors, windows (only low pieces under them), the stair and its landings, and every room stays walkable from door to door for a body of radius 12. Not hooked into the world: `houses` is not finished; the lead joins them.

## As built

### 1. Plants

- **Ground cover is a layer of its own**, not part of the chunk mesh: `worldlib/src/groundcover.rs` places plants from what a chunk keeps after its mesh is uploaded (heights, road lift cells, ground colours, obstacles),
  `worldvk/src/plants.rs` makes the chunks near the camera two a frame, before they are close enough to see, and `fangvk/shaders/plant.vert` draws each kind instanced. A plant shrinks into its foot between about half of its
  range and the end of it (60 m on the ground, 84 m for leaves in the crowns), each at its own distance, so nothing pops. Above 4000 units nothing is made or drawn. Plants receive shadows and throw none.
- **Grass grows out of its ground:** a tuft has the ground's own colour at that spot, the same light and the same noise as the ground under it, darker at the foot and lighter at the tip.
- **Trees** (`worldlib/src/foliage.rs`): the same spot, height, crown width, colour and obstacle as before. A broadleaf crown has the same four lumps plus three small ones, a pine five drooping tiers, both have roots.
  The sprays of leaves round them are near detail only, part of the ground cover's layer, so the far chunks and the stand-ins beyond them are untouched.
- **Read "pads" as airfield pads and aprons.** A lot pad covers a town house's whole plot, garden included, so lawns and flower beds grow there; the strip before a house's front is left free.
- **Not done:** plants do not know the paths, drives and fences of slice 4 (they need keep-out boxes when it lands); the stand-ins beyond the built chunks draw a broadleaf tree as two cones, as before.
- **Check:** `bash tools/wsl.sh EXAMPLES=plantcheck tools/build-rustc.sh`, then `build/plantcheck-rustc` in WSL.
- **Cost,** 1280x720 with the far view and distant trees, the look on, two runs each, before and after, in ms a frame: a flight round the airfield 5.87 and 5.66, then 7.79 and 5.78 (the 7.79 did not come back);
  flying low through a wood 6.03 and 5.57, then 5.62 and 5.59; standing in it 5.46 and 5.83, then 5.68 and 6.24. So 0.0 to 0.4 ms. With the look off the runs differ by noise only. Placing a chunk's
  plants takes 0.15 ms on average and 0.32 ms at the worst (at most two chunks a frame); chunk builds are as before. About 0.3 to 0.5 million more triangles near woods.
