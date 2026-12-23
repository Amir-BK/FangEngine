# Rivers on the island

What Survival gets. The game's own network (`docs/design/rivers.md`, `rivers*.rs`) stays unused for now: it is made for the endless
continent, and `rivercheck fit SEED island` says how it sits on the island: 70 to 78 % of its water lies more than 3 m under the land
(18 to 48 m in the median) and round the start 92 to 100 % of it stands above the land. The island's rivers come from the island's
own ground instead (`world/worldgen/src/islerivers.rs`). Nothing else has to move for them: no new base of the ground, no sea in the
west, no change to the towns, the start or the airfields.

## Where they run (prototype done)

The land is flooded inward from the sea over a grid of 1,000 units; every cell learns the neighbour it drains to, over the lowest pass
there is. The rain is added up; from 0.8 km2 a stream runs, from 6 a river, from 15 a wide one. Lakes lie on the way: the land falls to 0
at each, so the water runs through them and on to the sea. Dry are the start (9,000), the towns, the airfields and the sites. Three seeds,
one core: 0.3 s for the whole island, 120 to 132 km of water, 20 to 23 mouths, the water 83 units (2.5 m) under the land in the median, 235 to
366 at 90 %. `rivercheck isle SEED OUT.png` draws it.

- **Course**: the grid's steps become a smooth line with bends (a noise in the flooding, then corners cut, then a sideways swing that grows
  with the width and fades at junctions, lakes and mouths). It never crosses itself or another river except where they join.
- **Width** (half): stream 60 to 100, river 130 to 220, wide 250 to 400, growing with the rain, never shrinking downstream.
- **Level**: never rises downstream, at least 25 under the land it runs through, `WATER_Y` in lakes and at the sea, at most 0.35 steep.
- Kept as segments (ends, half widths, levels) with an index by chunk. One network per world, made once at loading and shared by all
  caches. A pure function of the seed and the island.

## The switch

`Seed::rivers`, set by `FANG_RIVERS=1`, only with `Seed::island` and `Seed::relief`. Off when unset, so that every old tape and report plays as it
was recorded and `check-frames.sh` gives the same hashes. The Survival start scripts, the launcher and the game's own menu set it, as they
set `FANG_RELIEF`.

## Ground and water

- `Ctx::relief_node` digs: bed 45 under the level in the middle and 12 at the water's edge; bank up to level + 15 within 60; from there a
  valley side that meets the natural land, no steeper than 1 : 2 where there is room, over at most the class's reach (400, 900, 1,200).
  Digs only, never fills. The hills fade towards the river as towards a road.
- `Chunk` keeps a water level per node (`wn`, `WATER_Y` where there is no river). The water quads take their corners from it, `water_data` its
  depth and distance from the shore. `World::water(x, y)` answers for everybody who reads `WATER_Y` now.
- A check that no water stands above the land beside it, on the mesh as drawn, and none hangs in the air at chunk borders.

## What meets a river

- **Roads** cross on a bridge: the road's height is kept, the river runs under a deck. Until there are bridges: a causeway, no digging within
  330 of the centreline. The flooding pays extra for a crossing, so there are few and they are square.
- **Lots** within half width + 200 stay empty. **Trees, plants, rocks, props** keep off half width + 60.
- **On foot** one wades in a stream; **cars** stall and **zombies** wade as they do in a lake.
- **Far view**: strips of water as `farroads.rs` draws roads, and the far map's ground dug where a river is wide enough to see. **Map (M)**: lines.

## Slices

1. Courses, widths, levels, the switch, one network for all caches; `check-islerivers`. No picture changes.
2. Ground, water mesh, `World::water` and all its users, lots and plants off the banks, causeways. Pictures to the owner.
3. Far view and the map.
4. Bridges.
5. On in Survival: scripts, launcher, menu, browser; the whole matrix; flight timing.
