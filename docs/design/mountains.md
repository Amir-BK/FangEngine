# Snow, a ski lodge and a dead cable car on the islands' mountains

The summits of an island are white, and on one of its mountains stands a ski lodge with a cable car behind it that has not run for years.
Snow is on every island with mountains (`FANG_ISLAND=1 FANG_RELIEF=1`). The lodge and the cable car need the island's own roads and the
civic lots as well (`FANG_ROADS=1 FANG_CIVIC=1`), which the survival game has. There is no switch of their own. The endless continent has neither;
its snow, on its much higher ranges, is as it was.

## Snow

- **One rule** (`worldgen/src/colour.rs`): `snow_of` has the numbers, `snow_cover` how much of the ground is white at a height, a steepness and
  two noises. An island's peaks are a few hundred metres high where the continent's ranges reach 1,000 m, so its line lies at about 255 m, ragged by
  39 m either way, and snow holds on ground up to 75% steep; cliffs stay bare. Six islands have 2.9 to 9.7 km² of it.
- **Near and far.** The chunks colour their nodes by it. The far map's texels are 60 m wide and the line is ragged on a scale of 24 m, so the
  map cannot hold it: the first version was a soft smear far off that broke up into patches as the chunks came. Now the map leaves an island's
  snow out (`far_snow_of`) and `far.frag` lays it, pixel by pixel, from the same noise at the same points. Beyond some kilometres, where that
  noise is smaller than a few pixels, it goes over to a wider, even fade. **`snow_of` and `far.frag` hold the same numbers: change both.**
- **What it does to the swap** at 720 m (`tools/check-pop.sh`, three views of the mountain with the lodge): 0.1% of the ring's pixels
  differed before there was snow, 11.3% with the first version, 1.1% now. What is left is a thin band along knife-edged crests, whose
  steepness the height map's texels of 7.5 m round off.

## Where the lodge stands

`worldgen/src/skilift.rs`, asked last by `isleroads.rs`, so no road, river, site or other lot moves for it. Every one of the nine seeds
tried has one, 240 to 305 m up.

- **The lodge:** the most level shoulder between 6,600 units (198 m: above the last trees and bushes) and 10,800, clear of roads, water, towns,
  airfields, sites and lots, from which a straight line climbs at least 57 m to a white summit. Its gable looks down the valley. Its pad reaches
  7 m out before the door, so that no boulder stands there.
- **The line:** 135 to 390 m long, a valley station 29 m behind the lodge, a summit station and three to six towers. The stations are level pads,
  the towers stand on the ground as it is. A line is taken only if both tracks keep clear of the ground all the way.
- The lot is the last of the island's list, `civic::LODGE`. No road leads to it: one walks up, or flies.
- `civiccheck lodge SEED` prints where all of it is. On the first seed the lodge is at 80000,183000 (`tp lodge` in the console), and the map names it.

## The lodge

`worldlib/src/lodge.rs`: two storeys of dark timber under a steep roof, 17 by 19 m, a balcony over the door, `ТУРБАЗА` (the climbers' lodge) on it. Downstairs a
hall with a fireplace, armchairs, dining tables and the stair, a kitchen, and a room with skis on the wall and lockers. Upstairs five bedrooms and
a bathroom off a landing. It is a house to everything else: its doors open, shut and break, the rooms hold supplies (the hall and the ski room
what a common room and lockers hold), a hunter follows somebody in, and from afar it has the houses' stand-in.

## The cable car

`worldlib/src/skilift.rs`. Nothing of it moves.

- **Stations** are sheds open at both ends, with the wheel of the pulling rope on a pillar; `КАНАТКА` on the lower one. **Towers** are lattices of steel on
  concrete, rusty from the foot up.
- **Two tracks.** On one a cabin hangs where it stopped, its door open and its panes gone. The other has parted in the same span: its ends
  hang from two towers and trail down the slope, and its cabin lies on its side below.
- **Solid** to walkers, shots, cars and aircraft: the stations' walls and roofs, the pillars, the towers and both cabins. One walks under the hanging cabin.
  The ropes are not, like the wires in the towns.
- **From afar** the same shapes stand beyond the chunks (`worldvk/src/landmarks.rs`), each station and tower a landmark of its own, because one floor
  would not do for a line up a mountain. The ropes and the towers' braces are left out there: they are thinner than a pixel.

## Checks

- `civiccheck` on six seeds: the lodge the only and the last lot, level, planned, furnished and stocked; the ways to both its doors no steeper than
  16 in 20; every stand on the ground and solid; the tracks and the hanging cabin clear of the slope; the far view's vertices the chunks' own; snow at
  the summit, none low down, none on a cliff.
- `walkcheck lodge`: a horde in it stays out of its walls; through every room and both storeys, out at the back, through the station, against its walls, its pillar and every tower,
  under one cabin and against the other. `survivalcheck lodge`: the doors, and a hunter in by the open and the shut door and out again.
- `aircheck roads`: a flight into the lodge, a tower and the hanging cabin is a crash, one over the lodge is none.
- `check-planes.sh lift`: no two faces that look different in one plane on the stations, the towers and the cabins, where they would flicker.
- `check-pop.sh` has the views `snow-lodge`, `snow-ridge` and `snow-line`.

Making the island takes about half a second longer than without civic lots, the barns included, of some five.
