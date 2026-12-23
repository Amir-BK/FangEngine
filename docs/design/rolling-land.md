# Rolling land and lakes where the rain gathers

The owner, 2026-12-23: the world is slightly too flat, more gentle hills and slopes would go a long way, probably together with the
water, and the lakes should be less arbitrary. This takes over the island's rivers (`isle-rivers.md`): ground, lakes and rivers are one design.
**Status: built, and on in Survival and Airlift** (island with mountains) since 2026-12-23: ground, lakes at their own
height, rivers between them, bridges, the distant view and the map. The endless continent is not touched. What is left is at the end.

**The switch** is `FANG_RIVERS=1`. `survive.cmd`, `survive.sh`, `play.cmd`, `play.sh` and `web/main.mjs` set it, not the program: without it every picture is
as before (`check-frames.sh`), and an old tape or report, which does not name it, plays on the old land. `FANG_RIVERS=0` given to a script turns it off.
An edit file does not say which land it was made on: what was placed by hand before may stand in water or on a slope now.

## Why it is flat

`rivercheck roll SEED`, main island without its mountains, six seeds (before):

- Half the ground slopes less than 2.4 to 3.1 %; within 1.2 km of the start less than 1.6 to 2.0 %. The hills of `upland.rs` are 0 on their
  valley floors, 33 to 53 % of that land, and round the start.
- **All water stands at height 0**, so the ground's long wave is pressed down to 0 within 240 m of every lake: 18 to 32 % of the land. More
  relief is not possible while that holds: a lake would lie in a pit.
- 133 to 251 lakes, one roll of the dice in each square of 240 m, 80 % of them 29 to 50 m in radius.

## The ground

- **`upland::roll`**: rises and hollows 15 to 35 m apart in height, some 500 m from crest to crest, under everything, the start too (70 %).
  `upland::height` includes it, so lots and sites judge it. Towns are judged by the old hills alone (`gentle_plateau`), so none moves.
- The old hill layer of `relief_node` is off here (`terrain::has_hills`): `land()` of `basins.rs` is the ground, off roads and pads.
- **`relief.rs`**: where a mountain range was pinched to nearly nothing it was a bare wall of earth, 20 m high, 60 to 90 m wide and kilometres
  long (`dead-signal`, 230500 -22500; the owner found it on the map). It sinks into the rolling land now; ranges over 1,000 m wide keep their height.
- **Airfields** keep today's place where the ground allows it, over a wider bank, else the town gets another place or none (`AirCache::rolled`).

| Nine seeds | before | after |
|---|---|---|
| Slope, median | 2.4 to 3.1 % | 4.2 to 4.9 % |
| Slope within 1.2 km of the start, median | 1.6 to 2.1 % | 2.6 to 4.7 % |
| Lakes | 133 to 251 (six seeds) | 144 to 203 |
| Rivers | none | 67 to 95 km |
| Bridges | none | 32 to 83 |
| Towns, airfields | 69 to 116, 5 to 22 | the same, the start's airfield at the same place |
| Lots in the sampled chunks | | 9 to 13 % fewer |

## The water

- **Lakes (`basins.rs`)**: the land is flooded from the sea on a 30 m grid. Towns, airfields, sites and the start are walls to it. A hollow that rain
  reaches holds a lake. Its level and shore come from the ground's own nodes, 3 m apart (`pool`): filled from the lowest place until the water would run
  out or touch something dry. So a lake cannot hang over a rim, and its shore is the land's contour. A hollow that cannot fill is drained by the
  cheapest wandering way (`way_out`) and looked at again.
- **Rivers (`islerivers.rs`)** run along the flood's ways from lake to lake. A lake keeps its level; a river never rises, is never lower than the next
  lake, is cut 10 m deep at most and raised over low land by 2 m at most. Where that cannot be, a lake has no outlet.
- **In a chunk (`terrain::Fresh`)**: the lakes' nodes, the rivers' beds, banks and valleys (`islerivers::shape`), and a water level at every node. Beside
  the water the surface passes just under the ground, so the two always meet. `World::water(x, y)` is the level for everybody who asked `WATER_Y`.
- **Bridges (`worldlib/bridge.rs`)**: the river is dug through under a road; the road is laid on `Chunk::rn`, the ground without the river.
  What stands on a road asks `World::footing`, or `World::base` for the two parts. No water crosses the last piece of a road that ends (`Basins::settle`).
- **From afar**: the lake table of `farmap.rs` holds a field of distances to the shore instead of lobes, one byte for 10 m (`IsleWater`; `far.frag`,
  `field_distance`). Rivers under 10 m wide are drawn 10 m wide there.

Checks: `rivercheck islecheck` (the network), `shores` (the water on the game's ground: chunks agree at their borders, no road or lot under water),
`bridges`, `places` (where to look), `roll` (the table above), `land SEED OUT` (maps before and after). `survivalcheck rivers` plays it.
`check-web.mjs` compares a view of them in the browser (`rivers`). Not looked at yet: `check-pop.sh --detail` and `--motion`.

## What is left

1. Making the network takes about 2 s when a world is loaded, in the browser too.
2. Water in a river is flat between its points and does not flow; the few pieces steeper than 0.35 are not drawn as rapids.
3. Under a bridge there is no way through: the ground has one height at a point.

From the rivers' session, still open: nothing was checked with airfields off (with organic towns: `rivercheck shores SEED+organic`, all pass on six seeds); `cache.isle` keeps an old network after the switch goes off, so check the switch and key first.
The ground's formula is copied in `farmap.rs`, `farforest.rs`, `farhouses.rs`, `birds.rs` and the shore of `far.frag`: change them together.

Old tapes and reports play as they were recorded: they do not have the switch.
