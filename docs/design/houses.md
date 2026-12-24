# Walk-in houses

`FANG_HOUSES=1` (both renderers, off by default, and then every frame, obstacle and text is as before): houses of one and two storeys can
be walked into, with rooms, doors, windows and stairs. Houses of three storeys stay closed.

Two pieces that meet at `examples/worldgen/src/houseplan.rs` (the format, already there):

## 1. The planner (worldgen, pure)

A port of ZombieGame's own house planner: `planHouse` (floorplan.js) with what it needs of wfc.js, room-program.js, building-types.js,
stairs.js, stairs-reach.js; the walls and windows of `planTemplate` (plan-walls.js, windows.js); the stair of `planStairs`. Same draws of the same generator in the same
order, so a golden comparison with the JavaScript is exact: whole plans, every seed, no tolerance. Then `house_plan(...)` turns the result
into `HousePlan`. No furniture yet.

Built (`examples/worldgen/src/house*.rs`, `houseplanner.rs` has `house_plan`; `tools/check-houses.sh` checks it): the golden text of 600 plans
(bungalow 2 x 2, bungalow 3 x 2, family 3 x 2, seeds 0..199) is byte-identical to the JavaScript's, and 3600 converted plans pass the
eight properties of `housecheck`. Differences from the JavaScript: door swings and double doors are not ported (the plan text has no
flags for them); the reachability test for stairs is brute force over the walls, not the game's grid search (the stairs match on the golden seeds, nothing more is claimed); the WFC has no propagation
because no pair of residential tiles is forbidden, so only the collapse is ported; `house_plan` retries seeds s .. s + 15 (16 tries) when a
plan falls back to one room or a family house has no stair that fits, and no seed of 0..1199 needed a retry. Timing (rustc, WSL, seeds 0..999):
one storey mean 0.02 to 0.04 ms, worst 2 ms; two storeys mean 3.7 ms, worst 17 ms.

## 2. The house in the world (worldlib)

- **The footprint does not change.** A plan is a grid of cells (24 or 36 across, 24 deep) stretched over the `HouseSpec`'s w and d. Walls have
  a fixed thickness (outer 12 units, inner 6). `HouseSpec`, the parked cars' test, the far stand-ins and the pads stay as they are.
- **Doors** are at least 40 units wide after stretching (the figure is 24 across, most zombies 26 to 38); widen the opening about its middle, keeping inside
  its wall. A house whose cells would be narrower than 14 units stays closed.
- **Which plan:** one storey: a bungalow, 3 x 2 modules when w is 620 or more, else 2 x 2. Two storeys: a family house, 3 x 2. The seed is the lot's.
- **Near only.** Only chunks close to the camera (about 3) have interiors. The recommended way is a third variant of a chunk beside the detailed and
  the far one, built by the ordinary streaming within its budget, so that mesh and obstacles always come together. Never more than one house plan a frame: a two-storey
  plan can take tens of milliseconds in JavaScript.
- **Standing.** `World::stand(x, y, z)`: the highest floor, stair or ground not more than a step (24 units) above z. The figure and the zombies
  use it; cars, the aeroplane and the camera of free flight keep `footing`. The ground floor is at base + 18, with steps outside the door.
- **Walls** are thin oriented boxes in the chunk's obstacle list, with a bottom and a top, so that upstairs walls do not stop anyone downstairs. The roof and the floors
  stop the aeroplane and the camera.
- **Camera.** The boom shortens at walls and ceilings and the figure fades out when the camera is about to enter it. No view through a wall, ever.
- **Looks.** Plaster walls and ceilings, wooden floors, door frames with the leaf open, window openings with a frame and no glass, a stair with treads and a rail. Every surface has its `mat`.
- **Not now:** furniture, opening and closing doors (survival has them: "Doors that work"), three storeys, zombies that find their way through a house.

## As built (part 2: walking)

The switch is `FANG_HOUSES=1` (`Game::enable_houses`). With it off no chunk, obstacle, frame or text differs from before.

**Files.** `worldlib/src/housewalk.rs` stretches a plan over the footprint into walls, holes, floors, stairs, rails, doorsteps and door leaves, and
answers what walkers and the camera ask. `interior.rs` draws the same lists. `town.rs` draws an open house in place of the closed one (same walls,
plinth, roof, chimney, porch), `chunk.rs` and `world.rs` hold the third chunk variant, the plans and the queries. The plans are `worldgen::houseplanner::house_plan`'s,
asked for in one place (`housewalk::make_plan`): 0.4 ms each on average, 2.4 ms at worst (rustc). `examples/walkcheck` and `tools/check-walk.sh` check it.

**As the design says:** which houses open, the footprint, wall thicknesses, door widening, floors 18 above the base and 90 apart, stairs, steps
outside, plans by the lot's seed, interiors only near (3 chunks, kept to 5), at most one plan a frame, mesh and walls made together.

**Furniture** (`furnish.rs`, slice 5 of `look2.md`): the plan's slot in `World::plans` is furnished one room a frame after the plan is made (0.5 ms
on average, 1.9 at worst); the chunk is built with rooms when all of its houses are done (1.2 ms on average, 2.3 at worst). Pieces push walkers
before the walls do, so that a crowd is not pushed off a table into a wall. The planner's walls end on whole cells and stand on half ones:
`house_plan` ends each on the line of the wall it meets (`joined`).

**The front door** is known without a plan: the planner only ever puts it a quarter of the width from one end (two modules) or a twelfth beside
the middle (three). `HouseSpec::door` draws the side for the lot, `make_plan` mirrors the plan to it, and in the richer look the closed house and
the garden (`townprops.rs`: path, gate, mailbox) use the same place, so nothing moves when a house opens. The windows still do.

**Where it differs:**
- The walls are not in the chunk's obstacle list. They are lists of their own in the chunk, asked through `World`; walkers skip the box of an open
  house and cars, the aeroplane and the free-fly camera keep it. `cars.rs` rewrites the end of the obstacle list, and every obstacle query would
  have had to pass the walls of a whole neighbourhood.
- A door is widened between the crossing walls on either side of it, so a widened door may move off its middle.
- A stair comes in from any wall it runs along, by that wall's half thickness.
- The camera: indoors the boom is 96 back, 16 right, 14 up from a pivot 44 above the feet (58 above the floor), eased in as the figure goes in.
  The right offset gives way where a wall or door post is in its way. It shortens 8 short of any wall, floor or ceiling, and the figure is not
  drawn (no fade) when the camera is within 28 of the pivot. Furniture stops it as walls do, and so do the frames and sills that stand out of
  the outer walls. The point it looks from is kept that far off all of them too (`HouseWalk::stand_off`): a body stands nearer to a sill than
  the camera may. `survivalcheck lens` looks round from every place in and beside the houses near the start.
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
stay); in the plain look the glass panes go too. A plan's upper storey with no stair cannot be reached. Zombies do not find their way through a house,
and their blows and the figure's shots do not stop at walls. The richer look has no light of its own indoors: rooms are dim and ceilings darkest.

