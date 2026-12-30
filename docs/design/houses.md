# Walk-in houses

`FANG_HOUSES=1` (both renderers, off by default, and then every frame, obstacle and text is as before): every house of the towns, of one,
two or three storeys, can be walked into, with rooms, doors, windows and stairs.

Two pieces that meet at `world/worldgen/src/houseplan.rs` (the format, already there):

## 1. The planner (worldgen, pure)

A port of ZombieGame's own house planner: `planHouse` (floorplan.js) with what it needs of wfc.js, room-program.js, building-types.js,
stairs.js, stairs-reach.js; the walls and windows of `planTemplate` (plan-walls.js, windows.js); the stair of `planStairs`. Same draws of the same generator in the same
order, so a golden comparison with the JavaScript is exact: whole plans, every seed, no tolerance. Then `house_plan(...)` turns the result
into `HousePlan`. No furniture yet.

Built (`world/worldgen/src/house*.rs`, `houseplanner.rs` has `house_plan`; `tools/check-houses.sh` checks it): the golden text of 600 plans
(bungalow 2 x 2, bungalow 3 x 2, family 3 x 2, seeds 0..199) is byte-identical to the JavaScript's, and 4800 converted plans pass the
eight properties of `housecheck`. Differences from the JavaScript: door swings and double doors are not ported (the plan text has no
flags for them); the reachability test for stairs is brute force over the walls, not the game's grid search (the stairs match on the golden seeds, nothing more is claimed); the WFC has no propagation
because no pair of residential tiles is forbidden, so only the collapse is ported; `house_plan` retries seeds s .. s + 15 (16 tries) when a
plan falls back to one room or a family house has no stair that fits, and no seed of 0..1199 needed a retry. Timing (rustc, WSL, seeds 0..999):
one storey mean 0.02 to 0.04 ms, worst 2 ms; two storeys mean 0.9 ms, worst 3.9 ms; three mean 1.0 ms, worst 5.2 ms (`housecheck time`).

**Three storeys** are ours, not the original's: the upper floors are planned as the second one is, and one stair place is chosen that works on all of
them (`housestairs.rs`, `fits_above`). So the flights stand one right above the other, and each comes up through the hole that the next one stands in.
All of 1200 seeds have such a place, none after a retry.

## 2. The house in the world (worldlib)

- **The footprint does not change.** A plan is a grid of cells (24 or 36 across, 24 deep) stretched over the `HouseSpec`'s w and d. Walls have
  a fixed thickness (outer 12 units, inner 6). `HouseSpec`, the parked cars' test, the far stand-ins and the pads stay as they are.
- **Doors** are at least 40 units wide after stretching (the figure is 24 across, most zombies 26 to 38); widen the opening about its middle, keeping inside
  its wall. A house whose cells would be narrower than 13 units would stay closed; no lot
  is that small (the shallowest house is 320 deep).
- **Which plan:** one storey: a bungalow, 3 x 2 modules when w is 620 or more, else 2 x 2. Two or three storeys: a family house, 3 x 2. The seed is the lot's.
- **Near only.** Only chunks close to the camera (about 3) have interiors. The recommended way is a third variant of a chunk beside the detailed and
  the far one, built by the ordinary streaming within its budget, so that mesh and obstacles always come together. Never more than one house plan a frame: a two-storey
  plan can take tens of milliseconds in JavaScript.
- **Standing.** `World::stand(x, y, z)`: the highest floor, stair or ground not more than a step (24 units) above z. The figure and the zombies
  use it; cars, the aeroplane and the camera of free flight keep `footing`. The ground floor is at base + 18, with steps outside the door.
- **Walls** are thin oriented boxes in the chunk's obstacle list, with a bottom and a top, so that upstairs walls do not stop anyone downstairs. The roof and the floors
  stop the aeroplane and the camera.
- **Camera.** The boom shortens at walls and ceilings and the figure fades out when the camera is about to enter it. No view through a wall, ever.
- **Looks.** Plaster walls and ceilings, wooden floors, door frames with the leaf open, window openings with a frame and no glass, a stair in the house's own finish ([stairs.md](stairs.md)). Every surface has its `mat`.
- **Not now:** furniture, opening and closing doors (survival has them: "Doors that work").

## As built (part 2: walking)

The switch is `FANG_HOUSES=1` (`Game::enable_houses`). With it off no chunk, obstacle, frame or text differs from before.

**Files.** `worldlib/src/housewalk.rs` stretches a plan over the footprint into walls, holes, floors, stairs, rails, doorsteps and door leaves, and
answers what walkers and the camera ask. `interior.rs` draws the same lists. `town.rs` draws an open house in place of the closed one (same walls,
plinth, roof, chimney, porch), `chunk.rs` and `world.rs` hold the third chunk variant, the plans and the queries. The plans are `worldgen::houseplanner::house_plan`'s,
asked for in one place (`housewalk::make_plan`): 0.4 ms each on average, 2.4 ms at worst (rustc). `world/walkcheck` and `tools/check-walk.sh` check it.

**As the design says:** which houses open, the footprint, wall thicknesses, door widening, floors 18 above the base, stairs, steps
outside, plans by the lot's seed, interiors only near (3 chunks, kept to 5), at most one plan a frame, mesh and walls made together.

**Furniture** (`furnish.rs`, slice 5 of `look2.md`): the plan's slot in `World::plans` is furnished one room a frame after the plan is made (0.5 ms
on average, 1.9 at worst); the chunk is built with rooms when all of its houses are done (1.2 ms on average, 2.3 at worst). Pieces push walkers
before the walls do, so that a crowd is not pushed off a table into a wall. The planner's walls end on whole cells and stand on half ones:
`house_plan` ends each on the line of the wall it meets (`joined`).

**The front door** is known without a plan: the planner only ever puts it a quarter of the width from one end (two modules) or a twelfth beside
the middle (three). `HouseSpec::door` draws the side for the lot, `make_plan` mirrors the plan to it, and in the richer look the closed house and
the garden (`townprops.rs`: path, gate, mailbox) use the same place, so nothing moves when a house opens. The windows still do.

**How high a storey is.** `sites::storey(civic)` alone says it (`HouseSpec::level`, `top` and `storey_at` go by it): 100 units, 3.0 m, from floor to
floor, so 94 clear (2.82 m) and 99 under the roof. The towers (control tower, lookout) have 90. Until 2026-12-24 all had 90 and the walls ended at
`storeys * 90` above the base although the floors stand 18 up: 84 clear, and only 71 (2.13 m) on every top storey, so in every bungalow. The figure is
60 and the camera rests at 58 and keeps 8 from the ceiling. `tree.vert` and `farhouses.rs` repeat the numbers for the distant houses; a record without
a rise is a section of a tower, in the old 90s.

**Where it differs:**
- The walls are not in the chunk's obstacle list. They are lists of their own in the chunk, asked through `World`; walkers skip the box of an open
  house and cars, the aeroplane and the free-fly camera keep it. `cars.rs` rewrites the end of the obstacle list, and every obstacle query would
  have had to pass the walls of a whole neighbourhood.
- A door is widened between the crossing walls on either side of it, so a widened door may move off its middle.
- A stair comes in from any wall it runs along, by that wall's half thickness.
- A flight that stands over another (`Flight::hung`) is 14 thick with an open underside, so that one walks up under it: 100 from flight to flight less
  the 14 leaves 86 for a head at 40. All flights of a house come in from the walls by as much as the one that has to most. A landing has no rail
  where the next flight starts. In a fire lookout the flights take turns from side to side: none is hung.
- Without doors that work, an outer door's open leaf never stands before another doorway or so that nobody gets past its end (the double front door
  across a shallow hall): it takes another place, and if there is none it is left out.
- The camera: indoors the boom is 96 back, 16 right, 14 up from a pivot 44 above the feet (58 above the floor), eased in as the figure goes in.
  The right offset gives way where a wall or door post is in its way. It shortens 8 short of any wall, floor or ceiling, and the figure is not
  drawn (no fade) when the camera is within 28 of the pivot. Furniture stops it as walls do (its tall doors that stand open too: `leaf.rs`), and so do the frames and sills that stand out of
  the outer walls. The point it looks from is kept that far off all of them too (`HouseWalk::stand_off`): a body stands nearer to a sill than
  the camera may. What is beside the figure all the same (a sill or a frame, when one leans on the wall) the camera goes past, if it does not touch it,
  but does not come to rest there (`housewalk::Way`); before, it stopped at the first step and showed nothing but the wall. Beside a house the right
  offset gives way outdoors too. `survivalcheck lens` looks round from every place in and beside the houses near the start.
- What stops nobody but hides the view: a chunk keeps the broad triangles of signs, awnings, bands, eaves, wells and washing as it is drawn (`screens.rs`), and the
  cameras behind the figure and the car stay before them. The figure's camera does not come to rest in a post, a trunk, a fence, a shed or a rock either, and looks over
  a low one. The camera behind a car or a boat keeps 24 from the walls. `survivalcheck view` sends rays through the picture against what is drawn.
- "No view through a wall": the camera may follow the figure in at an outer door. While the figure is less than 40 inside that door, also when it
  stands there, the camera can be on the porch looking in through the doorway, with the front wall round it. Farther in, the doorway counts as shut
  for the camera and it comes in (eased).
- A figure left standing indoors by a camera that flew away, and found in a house without rooms, is held still until they are built.

**Doors that work** (`World::doors.worked`, which only `Game::enable_survival` sets; without it every door stands open in the chunk's mesh and a
closed house is drawn as ever). `worldlib/src/doors.rs` has the doors, `survival/src/door.rs` the rules, `worldlib/src/survive_doors.rs` the player and
the zombies.
- **State.** `World::doors` lists the doors that are not as they were made (shut and whole), by the house's lot and the door's number. It outlives the
  chunks. `HouseWalk::doors` are the doors of a house with rooms; `hang` reads the list. A new life empties it.
- **What a door stops.** Shut: the whole hole, for walkers, the camera and sight. Open: its leaf, only where that stands out into the room at an outer door.
  Broken: nothing. `sight_walls` ignores doors; the zombies' ways through a house are found with it, so they lead to a shut door, which is then beaten down.
- **Drawn every frame** (`World::draw_doors`, about 100 triangles a door near by) and not in the mesh, so that a door that moves rebuilds nothing.
- **The same from afar.** The front door is 42 wide (not the plan's double one) at `HouseSpec::door`, `HouseSpec::door_h` high, with its frame, steps and roof to
  match, in the closed house as in the open one; one left open or broken shows a dim hall in the closed house. `survivalcheck doors` compares the
  two houses' triangles for every house round the start, grid and organic, plain and richer look. The knob may change its side: the hinge is the plan's.

**Limits.** A house that comes within reach changes its windows and front door from the closed house's even spacing to the plan's (walls and roof
stay); in the plain look the glass panes go too. A plan's upper storey with no stair cannot be reached. A house of three storeys has up to 35000 triangles inside (two: 23000),
half of them furniture; the frame that makes a chunk with one takes 4.7 ms in the middle, with one of two storeys 3.4 (`walkcheck time`). Zombies find
their way over all storeys (`survival.md`, "Ways through houses"), but not always through a room full of furniture. In the richer look a room is lit through
its windows and doors, and has old finishes, furniture and litter ([bleak.md](bleak.md)).

## Tower, hangar and sheds

`worldlib/src/sites.rs`: with the houses on, an airfield's control tower, its hangar and the garden sheds have rooms too. Each is a `HouseWalk`,
so walking, sight, the camera, doors, zombies and loot ask it what they ask a house; `HouseSpec::civic` is `CONTROL`, `HANGAR` or `SHED`. With the
houses off nothing of this is built and the meshes are the old ones.
- **Control tower.** The fire lookout's plan (`civic.rs`) with ten storeys: nine flights that turn about, 24 m up to the cab. The cab is 48 wider than
  the shaft on every side (`HouseWalk::over`, `foot`), with its own walls, three windows a side and the floor round the stair, drawn by hand. A desk and chairs
  stand there, and the cab is lit by night. From afar its glass is dark; with the rooms there its windows are open holes, as a house's are.
  The richer look draws tower and barracks its own way over the same walls and floors (`oldbase.rs`; [bleak.md](bleak.md), "Tower and barracks").
- **Hangar.** One room under the open roof. The door is two leaves that slide apart along the outside of the front wall. The wall is 82 longer on each
  side than the shut leaves, so a leaf slides 165 and still covers its half of the old doorway: the way in is 330 wide. A workbench, shelves and a locker stand
  at the back. The aeroplane is not kept in it.
- **Sheds.** 88 by 66 inside, walls 4 thick, the door opening outwards. That is room for one person and a pace or two; the camera comes in close and the
  figure is mostly not drawn. A shed needs no plan, so it is not a lot: `Chunk::sheds` counts the ones drawn closed, so that `rooms_due` builds the chunk again
  close by. The towns place their sheds with the door to the back fence, half a metre from it; with the houses on such a shed is turned round to
  the garden, and one that an edit file placed keeps its turn. Where the ground rises more than 5 under a shed there is no level floor to stand on: it
  stays solid and shows no door.
- **Boxes.** Each keeps its box obstacle, now with the lot's name on it: walkers, sight and the camera skip it while the rooms are there, cars and the
  aeroplane never do. The aeroplane cannot be flown or taxied into the hangar, door open or not.
- **Zombies** go up and down several storeys one at a time. None lives in these buildings (`own_houses` leaves them out), so the numbers of zombies are as before.
- **Checks.** `walkcheck sites` walks up the tower and down, through the hangar and into the sheds of both kinds of town; `survivalcheck sites` works each
  door with E, compares it with the one seen from afar and has a hunter come in after the player; `aircheck` flies at the hangar and the tower with rooms.
- **Still closed:** the watchtowers of prisons and bases, the nuclear station's turbine hall and dome, and the water towers (`outposts.rs`).
