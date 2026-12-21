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
- **Not now:** furniture, opening and closing doors, three storeys, zombies that find their way through a house.
