# Rivers that run: rapids, falls, a current one sees

The owner, 2026-12-25: "we already have water, but it's not flowing, it would be good if it could flow, and also have some features such as rapids and small
waterfalls". **Status: built** and on by default. What is not done is at the end.

**The switch** is `FANG_FLOW` (`World::set_flow`, `Seed::flow`), one of the ten of the full game; it counts only where there are rivers. Off, the rivers, the ground and
the pictures are the ones before (a tape or report that does not name it plays so).

## What we do not do

**No simulated water.** The network (`islerivers.rs`) already knows where every river runs, how wide it is and how high its water stands at each point, and it is the
same in every program and on every machine. What was missing is what that says about movement. So nothing is simulated, saved or sent: the current, the falls and the
white water are functions of the network and the time.

## Where a river falls (`steps`, `brinks`)

The courses came down evenly: 12 to 16 % of the water was steeper than 5 %, as smooth ramps. With the switch:

- **A fall gathers.** From a point where the river begins to come down, up to 6 pieces ahead are looked at; if they come down 2 to 4.8 m (a throw of the dice says how much)
  at 4 % or more, the points between are lowered to the level at the end, and the whole descent happens in the first piece. Below it is a level pool. 30 % of the places are left
  as they are: **rapids**. No bed is dug deeper than the 10 m that hold for the network, and no level rises anywhere: only the points between two that stay are lowered.
- **The brink** (`Seg::lip`, `lc`, `ld`) is where in its piece the water drops, by 90 % of what the piece comes down and at most 6.3 m. There is none in or
  by a lake or the sea, beside another river, or where the land beside it is too low to hold the upper water. No road crosses on a brink.
- `Seg::level(t)` is the water's level with that step; everything asks it.

`rivercheck slopes SEED` lists them: 115 to 272 falls an island on the four seeds looked at.

## The ground and the ledge (`shape`, `worldlib/falls.rs`)

The ground's nodes stand 100 (3 m) apart, so a bed can only step down over a whole cell. It does that *above* the lip, and a **ledge** of rock covers it: columns 36 wide across the
river and 70 into each bank, with a ragged lip and two steps in the face. Under the fall the bed is dug into a pool up to 2 m deeper, deep enough to swim in at nearly every fall
(the rest of a river is waded). Boulders lie in the banks beside it, and in white water.

- One stands on the ledge's exact top (`falls::top` in `World::base`), and the water has its two levels there (`falls::level` in `World::water`), not a slope between nodes.
- Nobody gets up the face: a wall stands in it that ends 60 under the upper water, so whoever comes down the river goes over. Its middle lies behind the edge, so it pushes
  who has stepped off it on, not back.
- The water's squares are cut along the lip (`split`), and the sheet hangs between the two edges. Each column belongs to the chunk its middle lies in, so neighbours fit.
- **No creases across the banks** (report R5). The bank is held above all water near it. A higher piece of river used to be heard in full up to 150 units away and then not at all,
  so where a river came down its bank dropped at once, every piece anew. Now its say dwindles with how much farther than the nearest piece it is (`shape`, with the switch).
- Near a river the ground's normals are taken from the real ground beyond the chunk's edge too (`Fresh::beyond`): without it the banks showed the chunks' borders.

## What one sees

`islerivers::flow(x, y)` is the current at a point (units a second, at most 130, 3.9 m/s: faster in the middle, where it is steep and in wide rivers) and how white
the water is. It is packed into the water's vertices, which have no other use for these bytes:

| Byte | What |
|---|---|
| normal y | the current to the east, 127 = `FASTEST` |
| normal z | 0 the sea and 127 fresh water, both still; else 1 to 126 the current to the south (63.5 none), its sign fresh (+) or at the sea's height (-) |
| blue | from 31 (a lake) up by 200: white water |

`water.frag` moves the ripples along the current in two layers that take turns every 2 s, so that a bend never stretches them for long; adds streaks along the current, foam where the
water is white, and falling threads on the sheets. Water that stands still takes the old path. Without the clear sea (`FANG_SEA=0`, the plain look, the software renderer) the water is cut at the lips too and the sheets
are pale and opaque, but nothing moves.

**Heard**: `sounds/river.patch` (inputs `rapid`, `fall`, `wide`), at the three loudest pieces of river within 260 m (`sounding.rs`, `rivers`).

## Checks

- `rivercheck shores SEED`: no water above the land beside it, the banks of falling rivers have no creases, the current goes downstream, is none beside the river and equal in neighbouring chunks.
- `rivercheck islecheck` (`tools/check-islerivers.sh`): the network's own rules with the falls too, the same with Rattle.
- `survivalcheck flow`: over a sixth of the falls and not up them, the ledge shallow, a pool below, two levels, and none with the switch off.
- `survivalcheck swim`: out of the pools below a fifth of the falls, at the banks and down the river.
- The world's stamp (`walker::stamp`) has the falls, so a client without them is refused by a server that has them.
- `tools/check-web.mjs falls`: a fall in the browser against the native picture. `tools/hear-world.sh river`: loud at a fall, silent far from water.

## Left

1. **The current carries nobody**: not swimmers, boats, things afloat or bodies. The player's step is shared with the multiplayer server and proved there, so it belongs there first.
2. The far view and the map show rivers without falls.
3. No spray in the air: the water's pass keeps only the nearest surface.
4. The bank right beside a ledge rises by the whole fall over one cell of the ground, up to 70 degrees, and one can run up it.
5. Zombies do not know a fall: they walk over it, and one that follows the player up the river stands at the ledge until it finds a way round.

**Cost**: looking at rapids that fill much of the picture, 2.2 ms more a frame at 4096x4096 (RTX 5080, shared with other work; waiting and presenting together, middle of the frames, two runs each:
17.5 ms before, 17.5 and 17.8 with `FANG_FLOW=0`, 19.8 and 19.7 with it), so by the number of pixels about 0.3 ms at 1920x1080 and 1.1 ms at 3840x2160. Whole frame times say nothing on a busy computer.
The processor: 0.2 % more instructions in the survival check's rivers part, the same in the other replays (`tools/count.sh`).
