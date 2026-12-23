# Rivers on the island

**Continued in `rolling-land.md`**, which changes the ground and the lakes these courses were laid for; its slices replace the ones below.

What Survival gets. The game's own network (`docs/design/rivers.md`, `rivers*.rs`) stays unused for now: it is made for the endless
continent, and `rivercheck fit SEED island` says how it sits on the island: 70 to 78 % of its water lies more than 3 m under the land
(18 to 48 m in the median) and round the start 92 to 100 % of it stands above the land. The island's rivers come from the island's
own ground instead (`world/worldgen/src/islerivers.rs`). Nothing else has to move for them: no new base of the ground, no sea in the
west, no change to the towns, the start or the airfields.

## Where they run (slice 1 done)

Every cell of a grid of 1,000 units finds its cheapest way to the sea: a step costs its length times its height over the sea times a noise
that makes the way wander, down a slope too (added instead of multiplied, the noise left 45-degree runs of kilometres). Two diagonal steps
never cross. The rain is added up along the ways; from 0.8 km2 a stream runs, from 6 a river, from 15 a wide one. Lakes lie on the way (the
land falls to 0 at each), so the water runs through them and on. Dry are the start (9,000), the towns (their circle and 900), and 300 round
every airfield's pads and every site's square (the sites count in every mode, so that the rivers do not differ between them). Listing the
airfields of the island costs 0.2 s, the sites 0.04 s.

- **Course**: the grid's way from a source or junction to the next junction, lake or the sea: its points moved off the grid, corners cut,
  a sideways swing of noise and regular bends that grows with the width and fades at junctions, lakes and mouths. One that would cross
  another or itself gets less of that, or swings to the other side; without any it carries no river. Pieces of at most 320 (a few are
  just under 200, where a mouth is cut off at the shore).
- **Width** (half): stream 60 to 100, river 130 to 220, wide 250 to 400, a continuous function of the rain (the classes meet in short ramps,
  5 to 6 and 14 to 15 km2), from 30 at a source by at most 0.15 a unit, never shrinking downstream.
- **Level**: taken from the land under the finished course and across its width, never rises downstream, at least 25 under that land,
  `WATER_Y` in lakes and at the sea, never more than 330 (10 m) under the middle. A way that would have to be cut deeper carries no river:
  what is upstream of it ends in its lake or is none, and a river begins beyond. At most 0.35 steep, except where the land falls so fast
  that the depth could not be held too: there the water is steeper (rapids and falls, 1 to 12 pieces a seed, up to 2.1 steep). Slice 2 has
  to draw those.
- **Kept** as segments (ends, half widths, levels, the next one downstream) with an index by chunk (`near`, `at`). One network per world,
  in its `Cache`, made while the world loads and kept when the cache is renewed for the same seed, island, town layout and airfields.
  A pure function of those.

`tools/check-islerivers.sh` checks all of this on six seeds, with rustc and with Rattle, which must print the same text. Measured (one
core, rustc; Rattle's unoptimised build takes 1.5 to 3 s):

| seed | km of water | mouths | time | under the land: median, 98 %, most | at the sea's height |
|---|---|---|---|---|---|
| dead-signal | 135 | 29 | 1.0 s | 60, 233, 330 | 63 % |
| ashfall | 87 | 31 | 0.9 s | 47, 261, 330 | 47 % |
| mirelands | 111 | 26 | 1.2 s | 52, 215, 330 | 53 % |
| hollow-creek | 144 | 38 | 1.2 s | 44, 252, 330 | 45 % |
| northwind | 140 | 36 | 1.0 s | 51, 267, 330 | 55 % |
| salt-and-iron | 139 | 39 | 1.7 s | 50, 239, 330 | 54 % |

`rivercheck isle SEED OUT.png` draws it.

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

1. Done. Courses, widths, levels, the switch, one network for all caches; `check-islerivers`. No picture changes.
2. Ground, water mesh, `World::water` and all its users, lots and plants off the banks, causeways. Pictures to the owner.
3. Far view and the map.
4. Bridges.
5. On in Survival: scripts, launcher, menu, browser; the whole matrix; flight timing.
