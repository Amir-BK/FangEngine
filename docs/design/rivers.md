# Rivers in the world (for the lead to decide)

The network is ported (`examples/worldgen/src/rivers*.rs`, `bash tools/check-rivers.sh`): the game's second pass, identical to the last
bit to `public/rivers.js` with grid towns (`ZG_ORGANIC_TOWNS=0`; the game ships organic towns on, so its own world differs where towns
do). Nothing in our world reads it. Map: `bash tools/check-rivers.sh --map`. Scale: 33 units a metre, so a brook is 1.5 m wide, a stream
3 m, a river 8.4 m, a wide river 15.6 m; a network region (8,000) is 240 m.

## The finding that decides the design

Our ground cannot hold these rivers. `bash tools/check-rivers.sh --fit` (dead-signal, ashfall, mirelands, 80 km square): the water
stands **above** our ground at 46 to 49 % of river points and more than 3 m below it at 22 to 25 %; within 270 m of the spawn, where we
flatten the ground to 0, it stands above at 92 to 100 % (by 4 to 8 m in the median). Levels run from 74 to 474 (2 to 14 m). The game
solved this by making the land's long wave the drainage potential (`hydrology.md`, "Water has a level", question 1: yes), and we never
ported its graded field. So:

**With rivers on, the base of our ground is the network's `bare(x, y)`** (potential plus two waves), instead of the altitude layer, the
spawn flattening and the fall to 0 within 8,000 of a lake. A level is the running minimum of (bare - cut), so on that base water never
stands above the land beside it (the original's rule; slice 2 must measure it on our mesh). Lot pads, roads and airfields take their
heights from the ground, so they follow. The hill layer stays and fades to 0 near a river, as it does near a road.

## Ground, water, lakes

- **Valley and bed** (the original's shape, on our 100-unit nodes): bed at level - 12 at the water's edge, level - 45 in the middle;
  bank up to level + 15 within 60; then blended into the natural land out to the class's valley half width (400 stream, 900 river,
  1,200 wide). Every piece whose valley holds a point digs (`river_all`), so two rivers leave no step.
- **Levels**: `level_of(hit)`, per point of the piece, sloping at most 0.12 into lakes and junctions.
- **Lakes**: the network's (tree ends, on rivers, the spawn lake) replace `zones::lake_for_region`, as HYD-4 does in the game, each at
  its own level. Our `water.rs` shapes them; inflow bays later.
- **Mesh and surface**: the chunk's water quads get a level per corner instead of the plane `WATER_Y`; the shader's "distance into the
  water" is half width minus distance. A stream is one cell wide: dig to half width + 50 so that a node always falls inside.
- **One function replaces `WATER_Y`**: `world.water_level(x, y)` (the constant when off). Users: `chunk.rs`, `character.rs`, `cars.rs`,
  `cardrive.rs`, `flight.rs`, `scatter.rs` (`too_wet`), `groundcover.rs` (`h < 0.0`), the far maps.
- **Far view**: the far map bakes `bare` where it baked altitude (one coast distance and three noises a texel). A river is thinner than
  a 60 m texel: draw flat water strips, as `farroads.rs` draws roads, to 5 km (beyond, a wide river is under 3 pixels). Network lakes go into the
  lake table within the same 5 km; none farther (computing them for the whole 120 km map is hopeless).

## What keeps off, and what the water does

- **Roads**: causeways first, as the game's rule: no water and no digging within 330 of a road's centreline (measured with
  `Ctx::road_reach`, so organic streets count too). The ground there comes down to just above the water, sides steep. Bridges later.
- **Lots** on a river go (bank 100, brook 30: `river-water.js riverOnLot`). **Towns** stay; the network already routes by them.
- **Airfields** the network does not know: a candidate whose rectangle meets water is refused (so some airfields move when rivers are on).
- **Mountains** (`FANG_RELIEF`): the network ignores them. First version: rivers and relief exclude each other; later massifs keep off
  rivers as they keep off lakes.
- **The sea**: the network has one 3.45 km west of spawn (x < -115,000) and we do not. Rivers would run into nothing. Proposal: beyond
  the shore line the ground drops and water stands at 0, nothing else (no beach, surf or bays). Owner's eye needed.
- **Trees, plants, props**: off water and banks (half width + 60).
- **Walkers** wade, as in our lakes; **cars** stop at water; **the plane** crashes into it: all existing behaviour once the level is per
  point. The game's rule that deep water blocks walkers and zombies (owner, 2026-11-17) is not in our lakes either: a later slice.

## Switch

`FANG_RIVERS=1`, off by default, `world.rivers`; the network sits in `terrain::Cache` like the airfields (`air.on`). Off, no code path
changes: `check-frames.sh` must give the same hashes, byte for byte.

## Cost (rivercheck, one core, rustc -O; `--time`)

| What | Time |
|---|---|
| First query of a new network | 52 to 60 ms median, 100 worst |
| A fresh region next to warm ones | median 0.05 ms, 95 % 15 to 20 ms, worst 25 ms |
| Cached `river_at` | 0.17 us |
| Once a seed: spawn lake, stream, brook | 1, 6, 21 to 28 ms (the brook is one indivisible call) |
| Largest single step when warmed bottom up | 9 to 15 ms (a path search at the shore); flow 4 ms; all others under 0.5 ms; 95 % under 0.4 ms |

**Spreading (2 ms a frame).** Once-a-seed work goes in world loading. Then a warmer, stepped by count like `FarBaker`, goes ahead of the
camera bottom up: path searches, flows, chains by depth, reaches, profiles, levels by depth, lakes, pieces (the order `--time` uses; to
build pieces for a square of regions it needs reaches 3 further out and flows 11 to 12 further). A chunk is built only when its regions
are warm. A new row of regions is 8 s of driving at 30 m/s, so there is time. **Memory** is never freed: 30 MB with 2 km square warm,
74 MB after 2,200 searches. It needs eviction (simplest: rebuild the whole network past a count, then re-warm) before long drives.

## Slices

| # | Slice | Size |
|---|---|---|
| 1 | Network in the cache, the warmer, `water_level`; no change to the picture | S |
| 2 | Ground: bare base, valleys, beds, network lakes; a check that no water stands above its banks | L |
| 3 | Water mesh and shader; every `WATER_Y` user; trees and plants off the banks | M |
| 4 | Causeways, lots, airfields, the shore line in the west | M |
| 5 | Far map base, far lakes and river strips; a pop check | M |

**Risks.** Slice 2 changes the whole landscape when on (no flat spawn, towns on slopes): look at pictures before 3. Lot pads and roads
on a steeper base may show steps. The 100-unit mesh draws a 3 m stream roughly. `lake_for_region` has several callers (zones, far
forest, far houses), easy to miss one. None of this has been compiled with Rattle (`KeyMap` and the `Rivers` struct of Vecs are new
shapes of code for it).

**Leave out first:** brooks and dry valleys (narrower than a mesh cell), bridges and fords, inflow bays, river mouths beyond the flat
shore, organic-highway crossings beyond the causeway rule, mountains, zombie blocking, flow streaks.
