# The power grid

The island's nuclear station feeds its towns: lattice pylons over the hills, a yard with transformers at the edge of every large town, and from there
concrete poles beside the roads to the villages, each with a transformer on a pole where the road comes in. Dead for years: nothing hums, a few wires are
down, a few poles lean, a pylon lies in the forest. It is a landmark one can follow: every line leads from the station to a town.

Only on an island with its own roads and public buildings (`Seed::laid()`, `Seed::civic`). No switch of its own, as with the other places
([landmarks.md](landmarks.md)). It is placed last of all, after the bunker, so nothing else moves. The world's stamp changes: client and server go out together.

## What is real about it

The country's own ladder of voltages: 110 kV from the station, 10 kV to the villages, 380 V in the houses. Masts for 110 kV are 20 to 30 m high and
stand 150 to 250 m apart. The other measures are ordinary proportions, not taken from a standard. (33.33 units are a metre.)

| | 110 kV | 10 kV |
|---|---|---|
| Stands | steel lattice, 950 high, lowest arm at 633 (`TALL` more where the ground needs it) | concrete pole, 283 high |
| Apart | 5000 to 8300 | about 1700 |
| Wires | three, and an earth wire over the top | three: one on the pole's top, two on a cross-arm |
| Insulators | strings of discs: hanging on a plain pylon, along the wires where the line turns or ends | pins |
| Route | straight, with few turns, over anything; a swath of `SWATH` to each side through the forest | beside the road, on one side of it |
| Ends in | a yard with two transformers | a transformer on a pole at the village's first houses |

## Rules of the route

- The 110 kV lines are a tree: the station, then always the town that is nearest to what is joined already (cost, not only distance: slopes, high
  mountains, water). Class TOWN only, main island only. A town no line can reach is left out and the check says so.
- A stand is never in water, on a road or its shoulder, on a lot, a yard, a runway or under an approach (`headroom`), at the ski lift, on a place of `places.rs`
  or on the bunker's hut. Wires may cross roads, rivers and lakes, never a town, a lot or an airfield. They hang at least 233 (7 m) over the ground.
- 10 kV follows the road network from the nearest yard to each village and hamlet, farther from the road's edge than signs stand, and changes sides
  or leaves a pole out where something is in the way (a bridge, a junction, a farm).
- Same seed, same grid, to the bit: no floats from outside (`water::cos64`, `sin64`), no hash maps.

## What the years did

By the seed: about one 110 kV span in twelve has a parted wire that trails over the ground; one pylon of the island lies on its side, its wires with it; about one
pole in twelve leans, one in forty is broken off. A stork's nest on a pole near some villages. A plate on every pylon and transformer: НЕ ВЛЕЗАЙ, УБЬЁТ.

## Where it is

| File | What |
|---|---|
| `worldgen/src/power.rs` | where everything stands, and where each wire hangs: the one source for all below |
| `worldlib/src/powerline.rs` | pylons, poles, transformers, what stops people and vehicles |
| `worldvk/src/wires.rs`, `tree.vert` (wire mode) | the wires, near and far alike |
| `powercheck`, `tools/check-power.sh` | the check |

**Wires** are far thinner than a pixel from most places. They are drawn by one pass at every distance, never by the chunks, so nothing appears where the chunks end:
a wire narrower on screen than a pixel or so is widened to that and blended by how much of it is real, as the distant roads' strips are.
