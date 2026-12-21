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

### As built

worldlib/src/townprops.rs, one hook in chunk.rs, only with the look on. `list_props` is the rules (plain data, one chunk's props, the same from any neighbour's context); `add_props` turns the list into mesh and obstacles.
The check is examples/towncheck (`bash tools/wsl.sh EXAMPLES=towncheck tools/build-rustc.sh`, then build/towncheck-rustc in WSL; `count` and `places` are its two tools). `carcheck look` runs the car check with the look on.

- One front style a street (picket, hedge, rail or none; about one house in five has its own), side and back fences a house. Lattice towns have poles with wires along most streets; organic ones have lamps only.
- Verge things stand at least 152 from a lattice road's middle, so a parked car never meets one whether or not cars are on. Fences are a new obstacle kind, KIND_FENCE: low, and not a house.
- Far chunks (past the detail radius, about 480 m) draw only the sheds. A fence there is about 2 pixels high; nothing shows at the 720 m stand-in line.
- Where a tree, rock or cactus may stand is worked out again from scatter.rs's rules (`spot_on`): change both together. towncheck compares with the built world.
- Not done: zombies do not steer round fences; the small ground plants of the look do not keep off the paths, drives and soil.

## 5. Furniture (branch `look-rooms`, on top of the planner)

Owns: new worldgen/src/furnish.rs (which piece stands where in a HousePlan, pure) and new worldlib/src/furniture.rs (their meshes and boxes). Per room kind as ZombieGame's ROOM_FURNITURE (furniture-types.js; the shapes of
PIECE_PARTS in furniture-models.js are ours to port): bed, wardrobe, nightstand, desk, sofa, armchair, coffee table, rug, bookshelf, tv, dining table with chairs, counter, stove, fridge, sink, bath, toilet, lamps, pictures. Real sizes for a figure of 60 units
(1.8 m): a counter is 30 high. Backs to walls, clear of doors, windows (only low pieces under them), the stair and its landings, and every room stays walkable from door to door for a body of radius 12. Not hooked into the world: `houses` is not finished; the lead joins them.

## As built

### 5. Furniture

Not joined to the world. `worldgen::furnish::furnish(plan, width, depth, seed)` gives the pieces (units in the house frame: x along the plan's i,
y along j, turn 0 faces +y, then +x, -y, -x), `worldlib::furniture::add_piece(batch, piece, &Place, &Pal)` their meshes, `piece_box(piece)`
their boxes (heights from the ground floor); only pieces with `blocks` stop a walker (rugs, pictures, mirrors and the lamp on a nightstand
do not). `examples/furnishcheck` checks the rules over 1000 seeds of each house kind at three sizes; `examples/furnishview` draws a floor
from above or all kinds in rows. Neither is in the default list of `tools/build-rustc.sh`.

- **Geometry** (walls, widened doors, stair) repeats `housewalk.rs` of branch `houses` as it was on 2026-12-22; `floor_geo` is where to
  keep the two the same, or to replace one by the other.
- **Joining** (lead): the house frame's origin in the world is `to_world(a0, f0)`, `ux, uy = (-fy, fx)`, `vx, vy = (fx, fy)`, `z` the ground
  floor. Door leaves standing open are not known to `furnish`: a leaf flat on a wall passes behind the furniture (4 units are left), a leaf
  standing free and longer than 45 may cross a piece.
- **The plan's walls** end on whole cells while the walls they meet stand at half cells, which leaves stubs and slits of up to half a cell.
  A piece is therefore kept inside its room by its corners as well as by the walls.
- A room of the planner may be in two parts, each with its own door; the walking test holds for each part. In some houses the walls and
  stair alone do not connect all doors of a room for a body of 14 (furnishcheck prints how many rooms); furniture cuts nothing more.
