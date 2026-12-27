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
The check is world/towncheck (`bash tools/wsl.sh EXAMPLES=towncheck tools/build-rustc.sh`, then build/towncheck-rustc in WSL; `count` and `places` are its two tools). `carcheck look` runs the car check with the look on.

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

Joined to the walk-in houses (docs/design/houses.md). `worldgen::furnish::furnish(plan, width, depth, seed)` gives the pieces (units in the house frame: x along the plan's i,
y along j, turn 0 faces +y, then +x, -y, -x), `worldlib::furniture::add_piece(batch, piece, &Place, &Pal)` their meshes, `piece_box(piece)`
their boxes (heights from the ground floor); only pieces with `blocks` stop a walker (rugs, pictures, mirrors and the lamp on a nightstand
do not). `world/furnishcheck` checks the rules over 1000 seeds of each house kind at three sizes; `world/furnishview` draws a floor
from above or all kinds in rows. Neither is in the default list of `tools/build-rustc.sh`.

- A room of the planner may be in two parts, each with its own door; the walking test holds for each part. In some houses the walls and
  stair alone do not connect all doors of a room for a body of 14 (furnishcheck prints how many rooms); furniture cuts nothing more.

#### Rooms with a purpose

The look is simple, what a room is for is not: somebody lived or worked there. `tools/check-rooms.sh` looks at the rooms of every kind of building as a visitor does (homes, flats, public
buildings and the places there is one of; `worldlib::samples`), and `furnishview kind NAME N` draws any of them with the roof off.

- **Nothing in the way.** A window has nothing taller than its sill before it, and pictures and mirrors keep 10 clear of its frame and of a door's. Furniture may not shut off floor: what one could
  get to in the empty room one still gets to, through ways 34 wide. What stands is used from its front: a bed has a free long side (a double bed both, if there is room), a chair is pulled out, a fridge opens.
- **By use, not by the metre.** Each room has its own group first: the bed with its stands, wardrobe and drawers with a mirror; a sofa that looks at the tv from 60 to 165, out on the floor in a deep
  room; the kitchen's run with an island in a large one; shoes and coats by the front door. A room with floor to spare gets corners for other uses (`corner`: a place to read, shelves, a desk, two
  armchairs by a window, a table), one for every 15 000 square units, at most seven. New kinds of rooms: add a corner or a group, not pieces along the walls.
- **Public buildings** (`worldlib/src/civicrooms.rs`): `role` says what each of the four rooms of a storey is for (a dormitory, cells, the police counter, a classroom, an engine bay, a control room...), and
  each use is laid out in the room's own frame, so that the wings mirror one another. What is no piece of furniture (cell bars, a blackboard, a wall of dials, a rack of rifles) is built in there. Never stand
  a piece in a wall or a stair's rail, nor flush with one: `check-rooms.sh` and `check-planes.sh` find both.
- **Deserted.** Baths, basins and sinks are empty.
- **When furniture moves**, what lies in the houses does too, and `walker::rules` is another number: a client and a server from the two sides of the change do not play together, so they go up
  together. A server's save keeps its doors and bags, and its houses are full again (`world/worldserver/README.md`, "Other loot tables").

### 3. The screen

- **Chain** (`fangvk/src/gpu/post.rs`): the scene goes into an image of its own with a sampleable depth, then distance (R32F), occlusion at half size, two blur passes, a glow at quarter size and one composing pass into the old colour image, with the text on top. Readback, resizing and the window blit see the same image as before. With the look off nothing of this is made.
- **Alpha of the scene** means glow: scenery writes 1, the sun's disc (`sky.frag`, `far.frag`) and the glints (`look.frag`) write less, and it also weakens the occlusion there. A shader that writes another alpha by accident will glow.
- **Edges**: there was already 4x MSAA; it stays and nothing was added.
- **Occlusion** takes the share of sky light from how bright the pixel is (a finished picture does not say), reaches 1.2 m and fades out between 84 and 192 m.
- **Text**: first our own round strokes with amber keys; the owner did not want that style, so it is fang's 5x7 pixel font in white and grey now. The clean screen shows speed and height (plane), km/h (car), the F prompt on foot, the onslaught score and a key hint for 8 s after a change of mode. **Tab** (not H: Tab is already a key on every host) adds the numbers of the debug text at the top left, under an open window. `FANG_VK_HUD=0` still hides everything.
- **Cost** (RTX 5080 through dzn, 1280x720): about 0.1 to 0.3 ms a frame for the whole chain. Flights, base against this: 5.11 and 5.37 ms, 5.06 and 5.06 ms. Still frames (submit and GPU wait): 2.69 and 2.78 ms, 2.34 and 2.58 ms. The single parts are each under 0.2 ms and cannot be told from noise on a shared machine.
- **Gaps**: the world has no lit windows, so only the sun and glints glow (the sun was checked; no picture showed a glint strong enough to glow). The occlusion leaves a faint dark patch on a wall beside the end of a porch roof. In free flight the clean screen shows only the hint. The clean plane screen has no throttle or flaps.

### 2. Water

- In the look a water quad's corner colour is data, not a colour (chunk.rs `water_data`): the depth over the mesh's bed, the distance from the
  shore and the shallow to deep share. The water triangles share their diagonal with the ground's, so the depth is exactly zero where the two cut.
- look.frag `water` draws the lake: four layers of drifting ripples, the sky and clouds mirrored, the sun's glitter, colour by depth and shore
  distance, a clear shallow over painted sand, a ragged edge with a little foam. No blending: the bed is painted by the water itself. The ground
  below zero (only lake beds) is drawn as the same wet sand.
- look.glsl has what far.frag shares, so the far lakes are the same water with every ripple too small to see. This also mends the white rim of
  the far lakes: the look wrote the eye into the block's `v[13]`, which far.frag still read as the rim colour.
- The time is `Game::seconds`, sent with `Gpu::look_time`. Every pattern repeats with the 4096-unit frame of the noise.
- Not done: no reflection of the shore's trees and houses.

### 1. Plants

- **Ground cover is a layer of its own**, not part of the chunk mesh: `worldlib/src/groundcover.rs` places plants from what a chunk keeps after its mesh is uploaded (heights, road lift cells, ground colours, obstacles),
  `worldvk/src/plants.rs` makes the chunks near the camera two a frame, before they are close enough to see, and `fangvk/shaders/plant.vert` draws each kind instanced. A plant shrinks into its foot between about half of its
  range and the end of it (60 m on the ground, 84 m for leaves in the crowns), each at its own distance, so nothing pops. Above 4000 units nothing is made or drawn. Plants receive shadows and throw none.
  Through a rifle scope they stand out to 440 m ([forest.md](forest.md), "Grass and small plants").
- **Turf** (`TURF`): between the tufts stand up to four patches of 16 thin blades a spot, out to 39 m, mown on lawns, thin under trees. A chunk's plants are sorted by rank, and a chunk
  some way off draws only those that still stand; the turf is cut into 4 x 4 tiles, each culled by itself. Cost, storm, 1920x1080, in a meadow: a quarter of a million triangles more in the picture (0.9 without the tiles).
  Placing a chunk's plants takes 0.33 ms on average and 0.78 at the worst, one chunk a frame (it was two). Frame times on a machine busy with other work: three pairs with and without turf, before the tiles, 0.6 ms apart;
  after them four rounds against the build before all of this lay within the noise (medians 11.2 before, 10.2 after). Not measured on a quiet machine. **Bushes** (`SHRUB`), waist high, stand at the edge of woods and here and there in them; they stop nobody.
- **No occlusion on thin things** (`post_ao.frag`, `THIN`): to a depth buffer the ground before an upright blade is a wall, so every blade was a dark spike. What has nothing beside it within 5 cm is left light.
- **Grass grows out of its ground:** a tuft has the ground's own colour at that spot, the same light and the same noise as the ground under it, darker at the foot and lighter at the tip.
- **Trees** (`worldlib/src/foliage.rs`): the same spot, height, crown width, colour and obstacle as before. A broadleaf crown has the same four lumps plus three small ones, a pine five drooping tiers, both have roots.
  The sprays of leaves round them are near detail only, part of the ground cover's layer, so the far chunks and the stand-ins beyond them are untouched.
- **Read "pads" as airfield pads and aprons.** A lot pad covers a town house's whole plot, garden included, so lawns and flower beds grow there; the strip before a house's front is left free.
- **With the town dressing** (lead): `townprops::add_props` lists the ground it covers (paths, drives, beds, paving, the steps of a porch) in `Chunk::keep`; plants and bushes keep off that and off
  its fences and posts. A house keeps its outline as an obstacle when it is opened, so nothing changes round it then.
- **Not done:** the stand-ins beyond the built chunks draw a broadleaf tree as two cones, as before.
- **Check:** `bash tools/wsl.sh EXAMPLES=plantcheck tools/build-rustc.sh`, then `build/plantcheck-rustc` in WSL.
- **Cost,** 1280x720 with the far view and distant trees, the look on, two runs each, before and after, in ms a frame: a flight round the airfield 5.87 and 5.66, then 7.79 and 5.78 (the 7.79 did not come back);
  flying low through a wood 6.03 and 5.57, then 5.62 and 5.59; standing in it 5.46 and 5.83, then 5.68 and 6.24. So 0.0 to 0.4 ms. With the look off the runs differ by noise only. Placing a chunk's
  plants takes 0.15 ms on average and 0.32 ms at the worst (at most two chunks a frame); chunk builds are as before. About 0.3 to 0.5 million more triangles near woods.

## Hedges, as rebuilt (2026-12-26)

- `world/worldlib/src/hedge.rs` draws them; townprops.rs still says where they stand and gives them the same plain box to stop people. A hedge is laid in runs of at most 80 that do not know of each
  other, so its height, bulges and colour are functions of the place in the world: runs that meet have one outline there, without steps or gaps.
- The body is in the chunk (a cross-section about every 20). Within some 84 m clusters of small leaves stand on it, two kinds of plant (`HEDGE_SIDE`, `HEDGE_TOP`) in the lists of groundcover.rs, which thin
  out with distance as the crowns' did. They are read from the chunk's obstacles, so a hedge that is knocked down loses them with it.
- A side cluster hangs down from its place, because plant.vert bends only what is above it: a storm must not blow the leaves off the hedge.
- **Check:** `plantcheck` (above): every cluster is on a hedge.
