# Rolling land and lakes where the rain gathers

The owner, 2026-12-23: the world is slightly too flat, more gentle hills and slopes would go a long way, probably together with the
water, and the lakes should be less arbitrary. This takes over the island's rivers (`isle-rivers.md`): ground, lakes and rivers are one design.
**Status: a prototype behind `FANG_RIVERS=1`** (island with mountains, so Survival; off by default, `check-frames.sh` unchanged). The ground is in
the game with the switch on; the lakes and rivers are only on the maps (`rivercheck land SEED OUT`). The endless continent is not touched.

## Why it is flat

`rivercheck roll SEED`, main island without its mountains, six seeds (before):

- Half the ground slopes less than 2.4 to 3.1 %; within 1.2 km of the start less than 1.6 to 2.0 %. The hills of `upland.rs` are 0 on their
  valley floors, 33 to 53 % of that land, and round the start.
- **All water stands at height 0**, so the ground's long wave is pressed down to 0 within 240 m of every lake: 18 to 32 % of the land. More
  relief is not possible while that holds: a lake would lie in a pit.
- 133 to 251 lakes, one roll of the dice in each square of 240 m, 80 % of them 29 to 50 m in radius.

## What the prototype does

- **`upland::roll`**: rises and hollows 15 to 35 m apart in height, some 500 m from crest to crest, under everything, the start too (70 %).
  `upland::height` includes it, so towns, lots and sites judge it; `upland::plateau` is the old hills alone.
- **`basins.rs`**: the land without water is flooded from the sea on a 30 m grid. A hollow that rain reaches holds a lake just under its spill,
  lower where something has to stay dry; its shore is the land's own contour. A hollow that cannot fill is drained at its lowest place and
  looked at again, so a bowl between mountains has many lakes. Half a second an island. Nothing built depends on the lakes, so nothing is circular.
- **`relief.rs`**: where a mountain range was pinched to nearly nothing it was a bare wall of earth, 20 m high, 60 to 90 m wide and kilometres
  long (`dead-signal`, 230500 -22500; the owner found it on the map). It sinks into the rolling land now; ranges over 1,000 m wide keep their height.

| Six seeds | before | after |
|---|---|---|
| Slope, median | 2.4 to 3.1 % | 4.5 to 5.1 % |
| Slope within 1.2 km of the start, median | 1.6 to 2.0 % | 3.0 to 4.8 % |
| Lakes | 133 to 251 | 150 to 200 |
| Radius of a lake (a disc as large), 10 % to 90 % | 29 to 50 m | 54 to 210 m |
| Towns | 69 to 116 | 66 to 114 |
| Lots in the sampled chunks | | 4 to 15 % fewer |
| Airfields | 5 to 14 | 4 to 9 |

## What is not right yet

- **Rivers.** The courses of `islerivers.rs` were laid for lakes at height 0 and may cut 10 m at most: on this land 19 to 38 km of them are
  left (`islecheck`: "length 50 to 200 km" fails on all six seeds, "no long straight run" on one). The flood's own ways are 149 to 180 km,
  but 17 to 28 % of that would be cut deeper than 10 m, and they zigzag along the grid.
- **The small hills are not counted.** Lakes and rivers are laid on `altitude_at` + `relief::height`, but the ground of the game also has the
  hill layer of `relief_node` (`hills_raw`, up to 8 m): off the mountains it stands 2.1 to 2.8 m higher in the median and 6.2 to 6.4 m at the 99th
  percentile (`rivercheck over SEED`, six seeds). Drawn like this, lakes would lie in pits or under the ground, and cuts are deeper than counted.
- **The airfield at the start moves**: still 0.9 to 1.1 km from the start on all six seeds, but at another place. It was meant to stay put.
- **Airfields**: too few. A strip may cut or fill 6 m now, over a bank of 20 m, which is steep where it comes to that; wider banks would allow more.
- **Lots**: `LOT_SLOPE` empties 4 to 15 % more places than before.

## Slices, one after the other (`terrain.rs` is a hub)

1. **One ground, then rivers through the new lakes**: first the hill layer goes (the new rises do its work) or is counted; the start's airfield stays
   where it is; then the courses, widths and smoothing of `islerivers.rs` on the ways of `basins.rs`, each lake at its level;
   where the cut is too deep, a lake upstream or a lower saddle. `islecheck` passes again; new checks: no water above the land beside it, no lake on
   a road, lot, airfield, site or the start.
2. **Water at its own level**: `World::water(x, y)` for every user of `WATER_Y`; levels per node in the chunk; valleys and beds of rivers;
   causeways; lots and plants off the banks. Lakes need no digging. Then airfield banks and lots, and pictures to the owner.
3. **Far view and map**: the lake table of `farmap.rs` and `far.frag` holds lobes, one lake a region. In its place a level per texel (60 m)
   compared with the height map; river strips as `farroads.rs` draws roads. `check-pop`, the browser's shaders.
4. **Bridges.**
5. **On in Survival**: scripts, launcher, menu, browser; the whole matrix; flight timing.

From the rivers' session, still open: 1 to 12 pieces of river a seed fall steeper than 0.35 and need drawing as rapids; only the six tuned seeds were
ever checked, none with organic towns or airfields off; `cache.isle` keeps an old network after the switch goes off, so check the switch and key first.
The ground's formula is copied in `farmap.rs`, `farforest.rs`, `farhouses.rs`, `birds.rs` and the shore of `far.frag`: change them together.

Old tapes and reports play as they were recorded as long as the switch is off, which is what they have.
