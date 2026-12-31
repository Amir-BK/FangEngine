# The guide to the game

Keys, switches, and how each part works. The [main README](../README.md) has the overview, [README.md](README.md) here says what each crate is, and the designs are in
[docs/design](../docs/design).

| | |
|---|---|
| ![The forest floor](../docs/look-forest.jpg) | ![The sword memorial](../docs/look-memorial.jpg) |

- [Starting it](#starting-it), [the map](#the-map), [changing the world](#changing-the-world)
- [The generator](#the-generator), [towns](#organic-towns), [walk-in houses](#walk-in-houses)
- [Flying, the far view, the look, weather, the console](#flying-an-an-2-airfields-and-a-far-view)
- [Cars](#driving-cars-at-the-kerb), [bicycles](#bicycles), [gamepad](#gamepad)
- [Survival](#survival), [Onslaught](#onslaught), [Airlift](#airlift), [Squad](#squad)

## Starting it

| | |
|---|---|
| `tools\play.cmd`, on Linux `bash tools/play.sh` | the launcher and settings: mode, resolution, full screen, VSync, render scale (less is faster on a large screen), volume, sensitivity, graphics |
| `tools\survive.cmd` | straight into survival |
| `tools\royale.cmd`, `tools\zombie-royale.cmd` | the battle royales |
| `tools\fly.cmd`, `tools\airlift.cmd` | beside the aeroplane; supplies between colonies by helicopter |
| `tools\squad.cmd` | four against a walled base, in turns |
| `tools\world.cmd`, `tools\drive.cmd`, `tools\onslaught.cmd` | the world without survival; towns to drive in; the zombie horde |
| `tools\testmap.cmd` | every vehicle and item on a small island |
| `tools\web.cmd` | the browser build, served to this machine |
| `tools\server.cmd` | a multiplayer server of your own ([worldserver/README.md](worldserver/README.md)) |
| `tools\rattlib.cmd` | a list of every mode and every rattlib game; it runs what is on `master` and builds it first when it is out of date (`tools\install-start-menu.cmd` puts it in the Start Menu) |

In the window a click captures the mouse, **Esc** opens the menu and its settings ([docs/design/interface.md](../docs/design/interface.md)), **Alt+Enter** or **F11** switches full screen, and **Alt** held looks around without turning: the run,
the aim and the flight stick stay, and the view comes back when you let go. **F8** reports what is wrong, with a recording of the session.

The Vulkan game (`worldvk`) has everything without a switch. Some switches turn one part of it off with `=0`, for the checks, and `FANG_PLAIN=1` turns off all that are not set
to 1 ([fangvk/README.md](../fangvk/README.md), "The full game"). In the software renderer (`world`) they are off by default.

## The map

**M**, or `map` in the console, opens a map with the real roads, houses, lakes and runways on it. Drag with the left button, set a marker with the right one (again on it: gone), and
click a marker to name it. Markers stand in the world too, with name and distance (setting "Markers in the world"), and are kept in `fang-markers.txt`, each for its own world.
In the console `tp marker NAME` goes to one and `markers` lists them; `towns` and `tp town NAME` do the same for towns; `tp city` goes to the nearest of the island's two
large towns, with blocks of flats and towers ([docs/design/cities.md](../docs/design/cities.md)); `tp port`, `tower`, `memorial`, `village`, `ferry` or `lodge` goes to an
island's own places.

Each town has a Cyrillic name, from a composer of Russian and Czech word parts that knows what lies near (mountains, lakes, forests, an airfield, a power station, a paired town), blended with a
tiny trained fixed-point neural network (`worldgen/src/townname.rs`, `tools/train-townname-nn.py`). Signs at a town's entrance and exit carry it; the map is in English.

## Changing the world

Trees, things and houses are taken away or placed on top of the seed ([docs/design/edits.md](../docs/design/edits.md)), furniture in the houses too, the seed's own pieces included.

- `FANG_EDITS=FILE` applies a file of changes, in both renderers; `bash tools/edits.sh check FILE` says what a file does.
- While playing, the console changes them (`help edit`; `remove house`, `place house small|medium|large`), and so does aiming and clicking after **F2**: a thing is taken in the hand,
  placed, moved and removed. The map follows.

## The generator

A seeded world streamed in chunks around the camera: terrain, biomes (temperate, desert, swamp), mountains, lakes, roads with towns, forests and rocks. Survival plays on an island of it;
elsewhere it has no end, and **Enter** switches the seed.

The generator is a port of part of the world generator from ZombieGame, a private JavaScript and
three.js game by the same author, used here with permission.

- **Faithful ports**, checked value by value against the original JavaScript by
  `tools/golden/golden.mjs`: the integer hashes and seeded random streams, every value-noise
  variant, the height-field layers with their real constants, biome weights, town and road-lattice
  placement, building lots, lake placement and shape, tree kinds, and ground colouring. About
  31,000 samples agree exactly or to within 1e-12.
  (Since then a lake also keeps off the roads between towns, the grid streets and the building lots, which the original lets it
  cover: one that would lie on any slides to dry ground in its own region, or is left out: `tools/check-lakes.sh`;
  `tools/check-golden.sh` compares the lakes as the original rolls them. Roads are wider than the original's too:
  a lane is 3.9 m where it was 2.9 m, for a car of 2.7 m, and the houses of the grid towns stand 1 m farther back.)
- **Our own:** forests and rocks, houses, lake beds, water, mountains, airfields, islands and their roads.
- **Not ported:** swamp pools, the game's newer simplex-based terrain, caves and highways. (Organic towns and house interiors came
  later, see below. The original's river network is ported and checked, but not used ([docs/design/rivers.md](../docs/design/rivers.md)): the island has
  rivers of its own, [docs/design/rolling-land.md](../docs/design/rolling-land.md).) Because of the missing pools and a town rule, the full height
  function agrees with the original at 77 of 90 test points, and all 17 that are away from lakes.

Generation speed, same height-field workload (4 million samples, identical checksums), timed from
outside the process, best of three:

| Implementation | Seconds |
|---|---|
| Node.js, original JavaScript | 0.88 |
| `rustc -O` | 0.42 |
| Rattle, dev build | 0.41 |
| Rattle, `-O3` | 0.30 |

The golden check and the benchmark's JavaScript side import the original game's sources, so they
only run with access to that repository (`--root`). The Rattle side needs nothing from it.

The figure is a man or a woman built in code and dressed (`outfit`, `pack` and `hat` in the console, or the settings menu), on a 22-bone animation skeleton extended with 13 procedural bones for dynamic hair, brim, drawstrings, eyelids and brows. The clip is chosen
from ground speed and its playback rate follows the speed, so planted feet do not slide at steady speeds.

Skeleton and animations: Universal Animation Library (Standard) by Quaternius
(https://quaternius.com), CC0 1.0. The bones and the clips used are in the repository as a
generated table (`worldlib/src/rigdata.rs`, made by `tools/rig/export-rig.mjs`); see
`world/RIG-LICENSE.txt`.

Controls outside survival, on foot: up or W runs, down or S steps back, A/D or Q/E step
aside (the figure keeps facing ahead), left/right turn the camera, Shift walks, Space
sprints, X close-up, `.` swaps over-the-shoulder side, C switches to free-fly, - and + change the view distance, Enter next seed.
Free-fly: arrows move and turn, A/D go sideways, Shift rises, X descends, Space goes fast.

## Organic towns

Every town has streets grown as curves. In the endless world the straight country roads lead into them; Survival's island has its own curved
ones. The grid towns of the original are still in the code, for the checks that compare with it and for sessions recorded while there was a choice.

- **Street layout.** `worldgen/organic_streets.rs` is an exact port of the street-growing algorithm
  of the game the world came from: roads from outside flow in as main streets and side streets
  grow from them under local rules. `tools/check-organic.sh` runs the original JavaScript in node
  and the port on 60 cases and compares every street point: the output is identical, with `rustc`
  and with Rattle. To get there the port carries its own `sin`, `cos`, `atan2` (after fdlibm, with
  Sun's notice) and `hypot` (computed the way V8 does), because the system maths library differs
  from the browser's in the last digit.
- **The rest is new here.** Roads between towns are cut at the town's edge and become its gates.
  Street pieces of any angle are cut along the terrain mesh like the grid roads, in three layers
  (kerb band, asphalt, lane dashes) that each have one colour and one height, so overlapping pieces
  at bends and junctions cannot flicker. Lots are stepped along the street sides, houses face the
  street and get a flattened pad. Districts, parks, farms and highways of the original are left out.
- **Cost.** Laying out a town takes 2.5 to 8 ms once (measured with the `rustc` build) and is
  cached (a town as large as the grid's was, which all are now, up to 12 ms); the software renderer walked through a town of the smaller kind at
  about 256 frames/s against 300 in a grid town.
- A scripted run with a horde on the curved streets gives the same final frame in the dev, -O3, proved and `rustc` builds.

## Airlift

In the launcher, `tools\airlift.cmd`, or `airlift` in the console (F1). You fly a helicopter between eight colonies: airfields, and bases, prisons and laboratories behind walls, one of them across the water.
Their stores run down, and a colony without any is lost. With half of them lost, or no helicopter left (two are spare), it is over; **Enter** flies again.

- **A job.** Land at a colony, or hover low and slowly in it, and take one of its jobs with **1**, **2** or **3**: bring a crate to another colony, fetch one from a town, or lead the dead away from
  walls. **4** gives it up. The way is marked, and drawn on the map (**M**) with the circle that the tank reaches.
- **Fuel** (at the top) goes faster with a crate on the line. Every colony fills the tank while you stand in it, from its own store of fuel; a crate of fuel fills that. With an empty tank you come down where you are.
- **The hook.** **R** lets 20 m of line out and takes it in. Bring the hook to the crate slowly and it takes it; the small plan beside the middle shows where the crate is, seen from above. **B** hovers.
  A crate swings when you fly hard, and breaks when it comes down faster than 7 m/s. Set it down inside the walls; **Space** lets go.
- **The dead** come to the rotor when you are low, and fill some towns by the thousand. A crate with a crowd round it cannot be lifted, and on the ground among them they pull you out. Lead them away: they
  follow you, and go rather to a siren (**T**), which howls for a minute.

How it works: [docs/design/airlift.md](../docs/design/airlift.md).

## Squad

In the launcher, `tools\squad.cmd`, or `squad` in the console (F1). Major Krol and ten men hold the island's walled base, and with them Linnet, a radio engineer, tied up in the north barracks. You send four
people in, seen from above: cut Linnet loose and bring them back to the truck. The gate in the south is open, and there is a gap in the wall in the north. It ends when Linnet is back or dead, or nobody is left to go on.

You walk freely until somebody sees somebody. Then it goes in turns, and everything takes from the points on a person's card. After two rounds without anybody in sight you walk freely again.

- **Equip:** **I** on the briefing, or its button, opens each one's bag beside the truck's stores: guns, sights, suppressors, rounds, grenades, a helmet. **Tab**, **1** to **4** or a click on a card goes to the next one, **I** is done. A
  part goes onto the gun in the hands by a drag or a double click.
- **Buttons:** the row at the foot of the picture has everything the chosen one can do, with its key and its price in points; what cannot be done now is dim. A click is as good as the key.
- **Whom:** **1** to **5** or a click on somebody or their card; **Space** the next one.
- **Go:** click the ground. In a turn the line on the ground is how far one gets, and the pointer says what the way costs. Outside a turn **Shift** and a click sends all of them.
- **Shoot:** click an enemy. The pointer says how likely it is to hit and what it costs. **Right click** aims better, for more points; **F** is for a burst, **R** loads. Distance, what hides the target, and what stands in the way all
  count, and a round that misses flies on.
- **C** crouches: harder to see and to hit behind a rock or a car, a little steadier, slower. **G** and a click throws a grenade. **B** bandages whoever is chosen, or somebody hurt that you click; an open wound bleeds each turn.
- **Linnet:** click them, and whoever is chosen goes there and cuts them loose. After that you lead them like the others, without a weapon.
- **Enter** ends the turn. Whoever has points left may get to act in the other side's turn, when an enemy comes into sight; so may they in yours.
- **Look:** **W A S D** or the edge of the picture, **Q** and **E** turn it, the wheel goes nearer. **V** takes all roofs off; those over people you see are off anyway.

How it works: [docs/design/squad.md](../docs/design/squad.md).

## Onslaught

In the launcher, `tools\onslaught.cmd`, or `onslaught` in the console (F1). A town, a pistol, and zombies from all sides until they have you; fifteen minutes is
holding out. The gun fires by itself at the nearest one. Hold the left button to fire where you look.

| Key | |
|---|---|
| WASD, Shift, Space | move, sprint, jump |
| Left button | fire where you look: walls, cars and petrol pumps break as in survival |
| 1, 2, 3 | take one of the three cards at each new level; the world waits |
| R | with cards on the screen: three others (twice a run); otherwise reload |
| Enter | after death: again, in another town |

Cards bring better guns, more damage, speed, health and armour, and grenades, fire bottles and air strikes, which are thrown by themselves. The horde beats
down doors, fences and walls that stand in its way, and houses with them. How it works: [docs/design/onslaught.md](../docs/design/onslaught.md).

## The plain crowd: a skeletal mesh instancing test

Press `O` in the world (either renderer) and zombies converge on the character, who fires
automatically at the nearest one. Press `O` again to end it. It is off by default and changes
nothing while off. The rules follow the onslaught mode of the game the world came from: a spawn
curve that climbs from 9 zombies at ten seconds to 3,000 at fifteen minutes, walkers, runners and
brutes, experience and levels that upgrade the weapon from pistol to machine gun. Bosses, co-op and
level-up choices are left out. Zombies chase in a straight line, push each other apart and slide
along buildings, trees and rocks.

The point is the drawing. Zombies use the character's rig with a recoloured body (1,240 triangles,
324 in the distant variant). Each frame a small set of shared poses is skinned once (up to 31:
walk, jog, attack and death phases) and every zombie is an instance of one of them, with its own
position, facing, scale and tint. On Vulkan that is one instanced draw per pose from a persistent
buffer. The rig has no attack or death clip, so those are improvised from the idle and sprint clips
plus a lean in the instance transform.

- **Vulkan, RTX 5080, in a window:** 3,000 zombies at about 220 to 410 frames/s depending on the
  view (up to 320,000 triangles); posing costs about 0.1 to 0.5 ms and the simulation 0.5 ms.
- **Software renderer:** capped at 400 zombies; 90 frames/s with 200 and 62 with 400 packed around
  the character at 640x360. There, filling triangles is the cost, so sharing poses buys nothing.
- `FANG_HORDE=n` starts with n zombies at once and keeps the player alive, for measuring.
- A scripted run gives the same final frame in the dev, -O3, proved and `rustc` builds, and the
  mode passes the memory-safety proof with no annotations.

## Flying: an An-2, airfields and a far view

Every village or larger town has a 600 by 40 m grass airstrip outside it, with an apron, a hangar, a
31 m control tower (white and orange, in the richer look grey with a worn red and white band, to find the field by from the air), a windsock and a dirt track to
the nearest road. Press `G` to go to the nearest one. An Antonov An-2
biplane stands on the apron: walk up, press `F` to board, and fly.

- **The plane** (`world/flightlib/`) is built in code: 1,704 triangles, with moving rudder,
  elevators, ailerons, flaps and propeller. The flight model is a rigid body with wings, tail,
  propeller and sprung wheels, tuned by feel to the published figures: it is plausible, not
  calibrated. `tools/check-flight.sh` runs 20 checks (six of them the keyboard player: taxi, turns, take-off roll; take-off, cruise, stall behaviour, a turn, a
  landing, crashes, energy, frame-rate independence) and requires the printed numbers to be
  identical in the `rustc`, Rattle and Rattle -O3 builds.
- **Controls aboard:** up/down (or `W`/`S`) pitch (down/`S` pulls), left/right (or `A`/`D`) roll, `Q`/`E` rudder,
  throttle up with Left Shift, PageUp or the mouse wheel up, down with Left Ctrl, PageDown or the wheel down (`X` still works),
  Space brakes, `R` flaps, `V` camera (chase, cockpit, fly-by), `B` assist, `F` to get out once stopped. The mouse moves a
  virtual stick. With assist on (the default) the stick asks for a climb angle and a bank angle, so the keyboard is enough.
  On the ground the rudder keys are the whole pedal (the tail wheel and the inside main wheel brake: the plane turns on the
  spot or in a circle of about 17 m at taxi power); the parking brake is on when you board and lets go on the first press of a
  throttle key (or a tap of Space); the first 30 percent of the lever ask for a taxi speed (about 10, 17 and 24 km/h at 10, 20
  and 30 percent), and with assist on the plane keeps the heading it has when you let go of the pedal. Flying into a building,
  a tree or the water ends the flight; `F` puts a fresh plane back on the apron.
- **Jumping out:** off the ground, hold `F` for half a second (a parachute is at every seat of both aircraft). In free fall the mouse looks, `W` tips head
  down (faster, and farther ahead), `S` spreads out (slower), `A`/`D` slide aside, **Space** opens the parachute. Under it `A`/`D` turn, `W` dives, `S`
  brakes; `S` pulled just before the ground is the flare, and one lands unhurt. In survival the landing can hurt and a fall without a canopy kills; in
  Survival Arcade, and outside survival, it opens by itself at 150 m. One can land on a roof, or in water and swim. The aircraft flies on alone until it
  is down; ten minutes after a crash a new one stands on the apron, once you are 150 m from the spot ([docs/design/vehicles.md](../docs/design/vehicles.md)).
  On a pad hold Y to jump; under way the left stick is W A S D and A opens the parachute. To try it without flying: `FANG_DIVE=600` starts you out in the
  air 600 m up, and the console's `jump 600` does the same at any time on foot.
- **In the world** (`worldlib/src/flight.rs`): the flight model stands on the same ground the
  character walks on, and `tools/check-air.sh` drives the real game on six seeds: the scripted
  take-off stays within 4 m of the centre line and lifts off after about 290 m, a full left-hand
  circuit lands back on the same strip every time, and a parked plane does not move. The text is
  again identical across the three builds. `FANG_AUTOPILOT=takeoff|circuit` flies it by itself.
- **Far view** (Vulkan only): the view distance now goes to 48 chunks (1.4 km) each way,
  `FANG_VK_MAXVIEW` up to 64. Chunks beyond 16 are built as a lighter variant without trees and
  small objects, chunk building is spread over frames, and mesh memory comes from pooled blocks.
  At 48 chunks that is 9,409 chunks and 2.2 million triangles loaded, about 600,000 drawn after
  culling; flying across it on an RTX 5080 through dzn took 3.7 to 4.1 ms a frame on average.
- **Collision:** buildings, tree trunks and rocks stop the character and the zombies, which slide
  along them. The obstacles are made from the same specifications as the meshes.
- **Relief** (`FANG_RELIEF`; `worldgen/src/relief.rs`): a mountain layer for the
  world. Ranges are added to the ground as a pure function of the seed and the point, like
  everything else. They have a sharp crest line with spurs and side valleys running down from it,
  and they differ in width: broad massifs with the highest peaks (about 1,000 m, 1,300 m at the
  most), narrow ridges, and gaps and passes between. Flanks are 20 to 30% steep on the median,
  about 100% at the 99th percentile, 250% at the single worst place in a 4,000-chunk square, and
  fall into a long foot that leaves the ground with zero slope. About a tenth of the land is under
  a range. They are rock-coloured with banding on steep ground, snow above a noisy snow line on
  the gentler slopes, and the trees stop at a tree line that depends on height and slope (the
  chunks and the distant terrain use one rule). Towns, roads, lakes and airfields are never placed
  in or next to a range, so they keep their flat ground (`tools/check-relief.sh` samples the world
  with the layer off and on for three seeds and fails if a town, road, lake, airfield or lot that
  is kept lies on lifted ground or within 18 m of it; the layer drops about 12 to 18% of the
  towns, 17 to 24% of the connector roads, 12 to 19% of the lakes and 22 to 27% of the airfields).
  The area within 7.2 km of the start is exactly the world without the layer (ranges grow in
  from there). With the switch off every frame is exactly what it was. In the software renderer
  the mountains come into view only at the edge of the view distance; the Vulkan build can draw
  them much farther out (next item). A chunk in a range takes about 270 us to build against
  135 us without the layer; elsewhere the layer costs 3 us.
- **Distant terrain** (`FANG_VK_FAR` in `worldvk`; `world/worldlib/src/farmap.rs`,
  `fangvk/shaders/far.frag`): beyond the chunks, the ground is not meshed at all. The CPU bakes a
  2048 x 2048 height map and colour map of the world round the camera (60 m texels, 123 km wide, from
  the same height and colour functions the chunks use, about 3 s for the first map; the height
  has one game unit, 3 cm, to a step and reaches 1,960 m; the hills are held down round roads and
  lots as the chunks hold them, airfields excepted), and a full-screen fragment shader marches
  a ray through that height field for every pixel, with sun shadows cast by the mountains (faded in
  outside the chunk view, where nothing casts them), the chunks' own ground patches near the join, a
  second, finer height map for the mountains within 2.6 km (7.5 m texels, `world/worldlib/src/fardetail.rs`:
  60 m texels cut up to 19 m off a crest, which grew when its chunks came) with their strata, a little fine noise,
  in the richer look a wide band in which the chunks' ground gives way to this one (no line where they end), the same fog as the chunks and a fade into the sky at 42 km. The pass
  turns the sun down to 27 degrees above the horizon in the
  west-south-west, so that the ranges have a lit and a shaded side and cast shadows (with the pass
  off the light is the usual one). When the camera has moved an eighth of the map's width from its
  centre, the next map is baked in the background, four rows a frame (2.1 ms on average, 3 ms at
  the worst), and swapped in. With it on, ranges stand on the horizon from the ground and from
  the air. Lakes and ponds are there too, with the lobed outlines the chunks will give them (all but the
  ripple of the shore, some 9 m): the shader is given the lobes of each lake and works out the shore at
  every pixel, so it does not depend on the 60 m texels.
  It costs about 0.07 ms a frame at 1280x720 and 0.18 ms at 1920x1080 (one 12 s run each, a still
  camera, view 48) on the RTX 5080 through dzn. It lives in the Vulkan
  back end only; with it off every frame is exactly what it was.
- **The richer look** (`FANG_VK_LOOK`; `fangvk/shaders/look.frag`, `fangvk/src/gpu/look.rs`):
  the sun casts shadows, the sky lights the shaded sides and has clouds that shade the ground (`FANG_VK_CLOUDS`: volumetric ones to fly through), and
  every surface has a pattern (boards, bricks, shingles, corrugated tiles, asphalt, grass, bark) worked out
  in the shader from its place in the world, so there are still no texture files. The ground is
  shaded smoothly, and houses get eaves, chimneys, framed windows on all four sides and a porch. They have stood empty for years:
  walls weathered outside, rooms with old paper, paint and furniture and a few things left behind, lit by day through their windows
  ([docs/design/bleak.md](../docs/design/bleak.md)). Near the camera
  dense grass, flowers, ferns, reeds and dry tufts stand on the ground and sway in the wind, the trees have roots, ragged
  crowns and drooping pine tiers, and bushes grow among them (`world/worldlib/src/groundcover.rs`, `foliage.rs`). With it off every
  frame is exactly what it was, and the software renderer does not have it.
- **Forests** (part of the richer look): the trees have real branches, thousands of leaves and their natural
  size, 12 to 20 m and up to 30 m in the high woods of bare trunks, and stand close: Scots pine, birch, oak, spruce, alder and aspen, each where it would grow in Eastern Europe.
  Some have dried out or died; young trees, bushes, ferns, bilberries and fallen trunks stand and lie on a floor of needles ([picture](../docs/look-forest.jpg)). After the method of EZ-Tree ([THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md),
  [docs/design/forest.md](../docs/design/forest.md)). To try it: `tools\fly.cmd`, then `tp 1862500 28500` in the console.
- **Sound** (worldvk with `FANG_VK_SOUND=1`; the two launch scripts set it; heard on Windows): the car's engine and tyres, the aeroplanes, the
  wind and footsteps, with weather the rain, the gale and a thunder after each strike, and in survival shots, blows, doors, hands and the zombies' voices, synthesised from the text files in `sounds/`, each heard from where it is ([docs/design/audio.md](../docs/design/audio.md)).
- **The console** (worldvk's window, with or without the look; `world/worldvk/src/console.rs`): F1 or the key left of 1 opens a line for
  commands: `tp town` (`tp town 2`: the second nearest), `tp airfield` (beside the plane, which comes along), `tp car` (beside the nearest parked car), `tp spawn`, `tp X Y`, `tp back`,
  `towns`, `where`, `time 21:30`, `help`. Opening it lists every command there is in this mode.
  Under the line stands what the command takes and how the word could go on, with a note to each choice; **Tab** completes it, and pressed again takes the next choice. A word is
  also found by its middle or by the name on the thing (`give dot`, `give canned`). `help WORD` explains one command, `clear` empties the console, Escape closes it. The words are one table,
  `world/worldlib/src/commands.rs`: a new command gets its row there. `FANG_CMD="tp town; time 21:00"` runs commands at the start, also offscreen, and there `FANG_FAST="30 300 900"` makes 30 steps of the game for each picture from the 300th to the 900th.
  Streets have raised kerbs, pavements, worn asphalt, manholes, stop lines and crossings (`world/worldlib/src/street.rs`); rocks are cut
  stone; the player is a dressed person and every zombie an individual (`world/worldlib/src/people.rs`).
  After the scene it darkens corners (ambient occlusion), lets the sun glow and tones the greens down (the menu
  switches each off). The screen shows a short key hint and, in the car and the plane,
  instrument dials (speed, revs and gear; airspeed, horizon, height, climb, heading, throttle, flaps; without them, in the menu, the
  plain numbers); **Tab** adds the numbers of the debug text at the top left, under whatever window is open.
- **Scenes and films** ([docs/design/scenes.md](../docs/design/scenes.md)): a text file says which island, who and what is on it (people, vehicles, zombies), what they are to do and when,
  and how a camera with a focal length, an aperture and a focus films them, on splines or riding along. `FANG_SCENE=world/scenes/pickup.scene` plays one, `bash tools/film.sh world/scenes/pickup.scene` makes a film of it.
- **Time of day** (in the richer look; `FANG_TIME=HH:MM`, `FANG_DAY=MINUTES`, the `.` key; `world/worldvk/src/daylight.rs`,
  `fangvk/shaders/night.glsl`): `FANG_TIME` sets the hour, `.` steps it on by one (with Shift back; tap it, Shift also climbs while
  flying) and `FANG_DAY=20` lets a whole day pass in 20 minutes of play: dawn, noon, dusk and a blue moonlit night with stars in which
  one still sees where one walks. At night street lamps light the road below them, windows and porch lamps are warm, the rooms with
  somebody at home are lit in an open house too, and the car one drives has headlamps. With none of the three every picture is as before.
- **Weather** (in the richer look; on in every way to play; `FANG_WEATHER=clear`, `mist`, `windy`, `rain`, `storm`, `snow`, `blizzard` or `off`; the console's `weather WORD`;
  `world/worldgen/src/weather.rs`, `world/worldlib/src/skies.rs`, `world/worldvk/src/weather.rs`, `docs/design/weather.md`): the
  world's own spells, a function of its seed, or one that is held. Rain wets the ground and fills puddles, snow settles and thaws, clouds
  close, a storm brings lightning (`FANG_REDUCE_FLASHES=1`: a soft glow), and grass, bushes and trees bow in its gusts; above the clouds the sun shines. Rain hides and drowns out the
  player in survival. On a server everybody has the same weather. While it snows, while snow lies and up on the white summits one sees people breathe, faster after a sprint; zombies do not.
- **Distant trees** (with the distant terrain; `FANG_VK_TREES_KM`, default
  24, at most 32; `world/worldlib/src/farforest.rs`, `world/worldvk/src/trees.rs`,
  `fangvk/shaders/tree.vert`): beyond the chunks with real trees the forest goes on as stand-ins, two
  stacked cones of 10 triangles, drawn as instances (12 bytes each) standing on the far terrain's
  height. They sit on the very cells the real scatter uses (the same hash, the same forest odds, no
  trees in lakes, above the tree line or on steep ground; the desert's saguaros too, in the same loose groves, as thin cones
  as tall as the chunks' and in their green, out to 6 km: farther they are under a pixel), so the
  density is the same at the seam, and they thin out with distance (a keep share of 1, 0.7, 0.5,
  0.35, 0.25 and 0.18, the last five from 1.5, 2.5, 4, 6 and 9 km, the kept ones grown 1.18 to 2.3 times to hold the cover). Tiles of
  8 x 8 chunks are built two a frame (a fixed count, not a clock, so a run is the same on every
  build), kept, and dropped when out of range; the wanted set is looked at again when the camera has
  moved 15 m or crossed a chunk line. The tiles of a block of 4 x 4 share one instance buffer and one
  draw call (a draw a tile cost the host more than the trees cost the GPU), and a block more than
  3 km away is drawn as one three-sided cone of 3 triangles. The far pass writes the depth of the
  ground it finds (only outside the chunk square), so ridges hide the stand-ins behind them and the
  real scenery covers them; a tree stand-in whose chunk is built is left out by the vertex shader.
  Every chunk of the view carries its own trees. Beyond the detail radius (16 chunks, 480 m) a chunk
  is its far variant, built so that the swap is hard to see: the same trees and rocks in the same
  places, each shape with the silhouette and the mean lit colour of the full one (a pine is the
  stand-in's two cones, a broadleaf tree or cypress a ten-sided double pyramid on a three-sided
  trunk, a rock a four-sided pyramid), and the airfields complete, door, markings, tower and windsock
  included. The tiles keep the stand-ins off roads and lot pads by the chunks' own rules
  (`scatter.rs`), in towns and beside airfields too. In the nearest band (the tiles within 1.5 km)
  water and the tree line are decided on the chunk's own mesh, worked out under the spot from the real
  lake shapes. What still differs, only farther out: lake shores and the mountains' tree line (the far
  map stands in for the chunks' ground, about 1 stand-in in 100 near water and 3 in 100 on a mountain
  side are not the chunks' trees), and organic towns farther than 4 km have no stand-in trees inside
  their circle. `world/treecheck` counts the differences. Measured on the RTX 5080 through dzn at 1280x720 (4x MSAA, view 24, `tools/flight-timing.sh` with
  the horizon full, two runs each, back to back): mean frame 3.50 and 3.75 ms with a tree radius of
  12 km before the blocks and the light shape, 3.45 and 3.91 ms with 24 km after (1.58 million
  stand-ins live instead of 390,000, about 400 draw calls for the trees). A full 24 km is 31,800
  tiles: at two a frame and 60 frames a second the horizon takes 4.4 minutes to fill, nearest first
  (12 km: 1.1 minutes); in cruise about 94 tiles a second are wanted of the 120 there are.
- **Real trees and landmarks beyond the chunks** (the same switch, with the richer look): the branching trees keep their leaves and
  their shadows to 1.5 km, and the sites' statue, towers and walls are drawn to 12 km (`world/worldvk/src/landmarks.rs`; `docs/design/forest.md`).
- **Buildings out to 3 km** (`FANG_VK_HOUSE_KM=k` is the radius, default 3, at most 6, 0 turns it off): beyond
  the chunks every building keeps its own model, with its windows, doors, chimneys and parapets: houses, shops, blocks of flats,
  barns, and the airfields' hangars, towers and huts. For each chunk with buildings `world/worldvk/src/housemesh.rs` draws one mesh
  made by the chunk's own code (`world/worldlib/src/farbuildings.rs`) while the chunk itself is not drawn, a few chunks a frame,
  and leaves out that chunk's boxes (below). Only beyond the radius is a building a box. Garden sheds and the things in the
  yards that are not buildings (parked aircraft, fences, park furniture) still appear with their chunk at 720 m.
- **Distant houses** (the same, out to 12 km, or to
  `FANG_VK_TREES_KM` up to 16 if that is set; `world/worldlib/src/farhouses.rs`, the
  same tile bookkeeping in `world/worldvk/src/trees.rs`, the house mode of
  `fangvk/shaders/tree.vert`): beyond the chunks the towns' houses and the airfields' hangars and control towers go on
  as stand-ins, a box with a gable roof drawn by the trees' pipeline as 12-byte instances. They are
  the real ones: the same lots (the grid's lattice lots, with the organic-town and airfield filters of
  a chunk, and the organic towns' own), the same footprint (rounded to 32 units, 1 m), turn, storeys,
  wall and roof colours and floor height (no plinth, door or windows; a flat roof is a gable 6 units
  high). The floor is the chunk's, not the far map's: the far ground keeps the hills that the chunks
  flatten round lots, roads and airfields and lies 3 to 6 m above a town, so the house mode takes each
  house's depth (only its depth) from a copy shrunk towards the eye by up to 15%, which keeps that
  ground from covering it; the price is that a stand-in tree or ridge standing that little way in
  front of a house is drawn behind it. `world/farhousecheck` compares stand-ins with the chunks'
  houses, and `tools/check-pop.sh` measures the swap. With the far pass on, `worldvk` starts at view
  24 (720 m) instead of 8 unless `FANG_VK_VIEW` is given. A stand-in is left out exactly while the
  chunk that draws its real house is drawn (the tile is uploaded again without it), so the two are
  never drawn together and there is no gap; the depth pull stops at the edge of the chunk view, so
  that a house beyond it cannot show over a real one before it.
- **Distant roads** (the same; `world/worldlib/src/farroads.rs`, the same tile bookkeeping in `world/worldvk/src/trees.rs`, the road mode of `fangvk/shaders/tree.vert` with `fangvk/shaders/road.frag`): beyond the chunks the roads, runways and aprons go on as flat strips lying on the far ground, one more kind of instance like the trees' (12-byte records, one quad each, in a copy of their pipeline that blends). Runways, aprons and airfield tracks are drawn out to the trees' full radius (12 km by default), a runway's centre dashes and threshold bars, the lattice's country roads, the towns' streets (grid lattice and organic towns alike, with their gate stubs and junction discs) out to 6 km. They are the real surfaces: the same lattice lines, plans and airfield layout as the chunks use, cut at the chunk lines so that a strip is dropped while its middle's chunk is drawn (no double road, no gap where the chunks end; the cells of a runway or an apron lie askew across those lines, so one stays until every chunk it reaches into is drawn and overlaps the chunks' own tarmac there; and as the chunks level an airfield and the far map does not, the cells next to the chunks are drawn a second time at the level height, which hides the green step between the two), asphalt the mean of the chunks' two asphalt colours, runway, apron and track in the palette's own. Each strip is a quad with its own slope, taken from the far map (60 m texels, so a road follows the far ground, not the chunk's exact height). The strips are not lifted off the far ground. The far pass writes one depth for a pixel, that of its centre, while a strip is depth-tested at each of the four samples, so a strip lying on the ground would lose half of them in a dither; instead the road vertex stage gives a strip the depth of a point about a pixel of ground nearer the eye. A strip that would be under 1.2 pixels wide on screen (most are, a few kilometres off, and much more so where a road runs across the view) is widened to 1.2 pixels and blended over the ground by the share of it that is real, but never below 30% for a street or track and 60% for a piece of a runway or apron, so that far roads stay faint solid lines rather than dotted or invisible ones (among the strips the apron is 6 units above the runway, the asphalt 3 above the track). The distant forest keeps clear of an airfield's runway, apron and track by the chunks' own rule (500 units), so stand-in trees no longer grow on them; roads and pads are still not avoided. About 41,000 strips are live at the defaults and 14,000 drawn on average; building them cost 0.08 ms a frame on average (a few frames over 8 ms while an airfield's layout is first computed).

- **Birds** (`FANG_VK_BIRDS=n` in `worldvk`, off by default, at most 16,384; `world/worldvk/src/birds.rs`, `fangvk/shaders/birds.*`, `fangvk/src/compute.rs`): flocks of boids simulated in a compute shader and drawn from its buffer as flapping V shapes, one flock over a town or lake in each 600 m cell, the eight nearest to the camera. They keep off the ground and away from the aircraft. The simulation steps by the frame's dt and reads no clock.

## Driving: cars at the kerb

With `FANG_CARS` (both renderers; on in the Vulkan one) ten kinds of car, from a hatchback to a truck and an ambulance,
stand along the streets of the towns, grid and organic. Walk up to one, press `F`, drive it, and get out.

- **Ported from ZombieGame:** the undamaged sedan, pickup and police car (`worldlib/src/carmodel.rs`)
  and the driving step (`cardrive.rs`). `tools/golden/cars.mjs` compares the 744 numbers of the three
  models and a scripted 20 s drive (6,000 numbers) with the original JavaScript: all identical to the
  last bit.
- **In the world** (`parkedcars.rs`, `cars.rs`): where cars are parked depends on the seed and the
  chunk only (about 25 in the 390 m square round the start of the default seed). The
  console's `car <type> [0-7]` puts any kind beside you. A car follows the
  ground, and outside survival stops dead at a house, a tree, a rock, the hangar, the aeroplane, another car or water.
  Standing cars stop walkers and zombies, and a car you leave stays there as long as the program runs.
  `tools/check-cars.sh` checks the parked cars of six seeds, and in the real game the walk to a car,
  getting in and out, the street, the stop at a house, a parked car and a lake, and that a car left
  behind is still there; the text is the same from the `rustc`, Rattle and Rattle -O3 builds.
- **Controls:** `F` near a car gets in (the plane keeps `F` when it is nearer); up/down or `W`/`S`
  drive and brake, then reverse; left/right or `A`/`D` steer; Space is the handbrake; the mouse looks
  around; `F` gets out once slower than 9 km/h. Top speed is 65 km/h. In survival `T` turns the radio on and off (`docs/design/landmarks.md`, "The signal").
- **Police cars** also stand at the kerb before the police stations, one or two to each, wherever there are public
  buildings (survival, or `FANG_CIVIC=1`).
- **Damage** is part of [survival](#survival): there cars crumple, burn and go through walls. There is no fuel to find.

## Bicycles

Where the full game has cars (`FANG_BIKES=0` takes the bicycles away again; `FANG_PLAIN=1 FANG_CARS=1` and the software `world` have none), a bicycle leans here and there against the front of a house: about one house in seven in
towns and one in four in villages and at farms, and a few at a school, a police station and the ferry's landing. **F** beside one gets on,
**F** when it is slow gets off and leaves it standing. **W** pedals, **S** brakes and then walks it back, **A**/**D** steer,
**Shift** pedals hard, the mouse looks round, the **left mouse button** rings the bell (standing too; in survival zombies hear it as far as one
of their own cries). 10 m/s on a road (14 hard), faster than one runs also on grass, slower on sand, and it stops at water. It leans into a
turn only when it is fast. Riding into something faster than 8 m/s throws the rider off. Nothing can be shot, struck or used while riding; **E** and the bag work when it stands.
In survival hard pedalling costs breath, coming off costs health, and a bicycle is heard much less far than steps. The console word `bike`
puts one beside you. `tools/check-bikes.sh` checks all of this. The numbers: [docs/design/vehicles.md](../docs/design/vehicles.md), V2.

## Survival

Run `tools\testmap.cmd`, or pick Test Map in the launcher, for a small island with every vehicle and item laid out and no zombies ([docs/design/modes.md](../docs/design/modes.md)).
Run `tools\royale.cmd`, or pick Battle Royale in the launcher, to jump out of an aeroplane over a small island with 19 bots, a new island each round, find a weapon and stay in the closing circle: the last one alive wins. `tools\zombie-royale.cmd`, or Zombie Royale, is the same with zombies: every shot calls them.
In both, **Q** and **E** held lean out to the left and the right, to look and shoot past a corner; what leans out can be hit there. Aiming they always lean. Otherwise **E** still takes and opens what the screen offers, and leans where
it offers nothing, and **Q** tapped is the torch. One wears one backpack: a larger one takes over what is in the old, which stays on the ground. Every new kind of weapon, bandages and medkits get the next free key of the hotbar.
Three rifles turn up in houses: the Mosin-Nagant (bolt action), the M1 Garand (semi-automatic) and the Winchester (lever action). **R** loads, the right mouse button held aims, the left one fires once per click.

**The inventory** (**I**; a searched container opens it too): left what lies near (the open container or a garment opened where it lies, and the
things within reach: on the ground, on furniture, and in cupboards that stand open), in the middle your figure with the places on the body and the hands, right the grids of all you wear.
**Mouse:** a click takes what lies near (on a garment on the ground with room inside it opens it); a double click uses, wears or takes in hand; a drag moves a
thing to a cell, a place, a key of the hotbar or, outside the window or onto the vicinity, to the ground; a white cell takes it, a white rim changes places, and red says it
cannot go there. **R** turns what you drag, **Ctrl** takes half a stack; the wheel scrolls a long column. **Keys:**
the arrows (or WASD) move the mark, **Enter** takes or uses it, **M** picks it up and puts it down (as a click then does), **X** drops it, **E** takes all of an open
container or garment, **I** closes. With a gamepad: the table under [Gamepad](#gamepad).

**The dead:** what you see on a zombie you can take off its body: its hat or helmet, backpack, vest, sunglasses or bandana. Few have a backpack. Its clothes are rags.

**Parts for guns** (on in the full game; `FANG_ARMS=0` turns them off): with a gun in your hands, a row under it has its places: muzzle, sight, rail, magazine. Drag a
part there or onto the gun, or double click it; click what is fitted, or drag it off, to take it off. A suppressor, one of scrap (made at a
bench from 2 scrap and 1 tape), a red dot, a rifle scope, a foregrip, a bipod and an extended magazine; which gun takes which is in
[docs/design/arms.md](../docs/design/arms.md). A part belongs to the kind of gun: every pistol you carry has what one has. What is fitted is seen,
on the gun in your hands and down the sights (a red dot shows its dot, a scope on an AK or a Mosin works as the hunting rifle's). Testers: `fit red_dot`
in the console puts a new part on the gun in the hands, `fit none` takes them all off into the bag.

The **submachine gun** fires as long as the button is held: 30 rounds, on the pistol's 9 mm. Some police stations and
army bases have one, and so does the first supply crate. In the console (F1): `give smg` and `give ammo9 60`.
In the full game there are nine more weapons with rounds of their own: an AK-47 and a service rifle that fire while the button is held (army
bases), a revolver, a sawn-off shotgun, an all but silent crossbow whose bolts mostly lie there again, and a machete, a fire axe, a crowbar
and a sledgehammer. Police stations, barns, sheds, the fire station, watch posts and other places have them now and then
([docs/design/arms.md](../docs/design/arms.md)); `FANG_ARMS=0` takes them away. In the console: `give ak`, `give ammo762 90`, `give crossbow`, `give bolts 12`.
With a gun in hand the **right mouse button** has two uses. **Held**, it aims over the shoulder. **Tapped** (let go within 0.2 s), it looks
down the gun's sights, and stays there without a button until the next press; running, another weapon, a window, water, a vehicle, a
wardrobe and death lower the sights too, and a reload lowers them while it lasts. In them one walks, and **C** still crouches. The hunting
rifle's **scope** magnifies 4, 6 or 8 times, chosen with the wheel. In the window it is `FANG_SIGHTS` (on; `0` turns it off).

**Close to a wall** a gun needs room: it comes back to the hip and still shoots, but one does not look down its sights; closer still it goes upright. Out of a
window or past a door post it shoots all the same. With the wall itself before it, it does not, and the screen says so; the click then shoves off whoever is close.
Step back, or take a shorter gun.
A bat, an axe or a knife is held closer there, and a blow that meets the wall stops and bounces back; it wears the wall, or hits who is before it, as ever.

**Advanced ballistics**, on in Hardcore Survival and off in Arcade, make bullets take time, drop, lose force and drift in the wind (three times as
much as real ones, since nobody is farther than about 100 m). Then a gun climbs with every shot, and one aims better through its sights than over the shoulder.
**Page Up** and **Page Down** set the sights to the next farther and nearer distance, which the screen shows beside the weapon. "Advanced ballistics" in the
menu (Settings, Game) or `FANG_BALLISTICS=0|1` turns them on or off in either mode.

**A gun that is aimed wanders**, with ballistics or without: a little down the sights, two and a half times as much over the shoulder, less crouched or in
Arcade, more walking or tired. **Shift** held while aiming and standing still holds the breath for up to four seconds, which costs stamina.

**Z** lies down, and gets up again; **C** gets up to a crouch and **Space** stands up (on a gamepad: hold **B**). On foot, **Space** jumps, vaults low fences and obstacles, or leaps out of an open window; it also climbs in from outside, on the ground floor, as long as there are no boards on the window and no furniture right behind it. Lying one is hard to see and to hear, a gun wanders
a quarter as much, and one crawls, slowly. There is no lying down against a wall, on a steep slope or in deep water; a click with anything that is no gun, a blow,
a ladder or a car gets one up. (`FANG_ARMS=0` takes all this back: then a gun wanders only with ballistics and only down the sights, and **Z** sets the sights'
distance.)

**Things break.** With a hatchet or a bat the left button goes through fences, hedges, sheds, street lamps, trees, rocks, parked cars, furniture, doors and, piece by piece, the walls and windows of buildings; bullets
go through walls and trees in time. What is broken leaves wood, nails or scrap, and is loud. A hole in a wall is a way in, for zombies too.
**Zombies want in.** A crowd round the house you are in spreads over its doors, windows and holes, those behind push, and what gives way calls the others there. If every way in is well barred they beat through wood in half a minute and plaster in a minute; brick stops all but brutes, concrete everybody.
They beat down garden fences too, and their beating brings others from nearby.
In arcade a horde or a night's pack that finds you indoors, in a house you built too, **lays siege**: they gather, try the doors, then storm the house up to three times, with a lull between to mend things in. Hold out and a supply crate comes down.
**A felled tree falls**, away from your blow, so get out of its way: it kills the zombies under it, costs you more than half your health, and goes through fences and the top of a wooden wall. The log stays where it comes
down. You and the zombies clamber over it slowly, cars do not get past, and it stops low shots. Its wood is in the log: chop it up length by length. A tall one often breaks where it strikes the ground or a roof.
On a house a tall tree breaks the wall under it and tears the roof open, down into the rooms, and then it rains in; a small house may come down under it, and a brick one hardly ever. What goes up on a roof opens it too.
**A house comes down** when enough of the outer walls of its ground floor are gone: about four pieces in ten. It groans and cracks first, for a few seconds: get out. Whoever is inside or close beside it is badly hurt or killed. The rubble can be walked on, holds what was in the
house and gives wood and scrap. Concrete buildings stand. In a new life the houses stand again, except near something you built.
**Trees and street lamps fly** when a car hits them at 32 km/h or more, and lie where they come to rest; a slower car pushes them over. Wild bushes and saplings burst into leaves under any car. The wire fence round an airfield can be run down or cut open as well. An aircraft flown into a house ploughs on through its walls, blows up inside, sets it alight and stays there as a black wreck. Blows, shots and crashes all take from the one condition of a car, which a bar shows while you drive a harmed one.
**Cars go through walls** if they are fast and heavy enough: a common car through wood from about 45 km/h, a truck from 30, brick only at full speed, concrete never. It costs the car: it crumples, then smokes and loses power, at last the engine dies and it burns, so get out (**F**);
what is left is a black shell. Stopping dead from more than some 50 km/h hurts you too.
**Some things go up.** Hold **G** to see where a grenade, a pipe bomb or a fire bottle will land, and let go to throw it (a tap throws at once); the wheel takes the next kind in the bag, the right button puts it back. A demolition charge is laid the same way, on a wall too, and a gas bottle set down: shoot it
when somebody stands beside it. A grenade opens a wooden wall but none of brick, a charge tears a wide hole into either, and four of them, two at each end, bring a house down. Grenades lie in barracks and police stations and on dead soldiers, charges in an airfield's store, gas bottles in kitchens and behind shops; a pipe bomb is
made at a table from scrap, tape and shells, and zombies run to it (not in Hardcore, where all of these are rarer). Petrol pumps go up when they are shot, or a little over two seconds after a car has crashed into one, and in Arcade a car does, five seconds after it catches fire. Whatever goes up is heard very far.
`FANG_REDUCE_FLASHES=1` takes the flash away and keeps the picture still; a gun's shot then has a small star at its muzzle that lights nothing.
**Fire spreads** (not in the battle royales). What a fire bottle, burning petrol, an explosion of gas or petrol, a burning car or a campfire a metre away sets alight burns on, and lights what is beside it: fences, hedges, trees, logs, sheds, your own cubes, crates and boards, and
houses, room by room and from one to the next, faster and farther with the wind. A wooden house is all in flames after two minutes, comes down after a little over three and goes on burning in its rubble; of a brick one only the inside burns. Smoke fills the rooms and chokes who stands upright
in it: sneak, or get out. **E** with a bottle or canteen of water puts out what burns before you, and rain puts out what is under the open sky. Zombies that burn carry the fire on, and others come to see what burns.

**Voxel Build Mode:** you can build with cubes in Survival Arcade (in Hardcore Survival only with `FANG_VOXEL_BUILD=1`; `FANG_VOXEL_BUILD=0` turns it off). Press **T** with wood or scrap in the bag: a frame shows where the next block goes. The left button places it, the right one takes one back, the
wheel changes between wooden blocks, stairs and metal blocks, and **T** ends it. At something broken of a house you built yourself, **T** mends that instead (below). Close a doorway with two, or make a tower with stairs. Zombies beat on what is in their way.
What you build stays: after you die, and when you start the game again (`fang-base.txt` beside the settings file; delete it for an untouched world).

**Making a house fast:** stand inside before a window, a hole in a wall or a shut door and press **T** (in arcade, where T is for the cubes, click a row under Build beside the open bag). That plans boards or a metal plate over the window, a patch over the hole, or
a beam behind the door, and costs nothing; T again takes the plan back. **E** brings the wood, nails, scrap and tape you have, and holding it hammers, which is heard. Holding E at a finished piece takes it down again. For a door's beam use **B** instead: held it builds, pressed it puts the
beam in place, and E lifts it (in your next life, and when you start the game again, it is lifted). Where a door was beaten down, hold **B** in the doorway to board it up. What you make stays, as blocks do. It is worth it: zombies climb, very slowly, through a window that has no boards; **V** shoves one out again.
**A house of your own** (single player): press **T** in the open, or click Floor, Wall, Doorway, Window wall, Stairs or Roof beside the open bag. A see-through piece shows where it goes; the left button plans it, the wheel changes the piece, the right button drops a plan, and **T** ends planning. Then **E** brings the
materials and, held, builds: studs first, then planks, and a door in a doorway. **T** at a wall plans metal on it, at a window wall boards. In arcade **T** is for mending only: at a broken piece, or at the hole it left, it plans the piece as it was, and **E** puts it back, also in your next life and when you start the game again, even if nothing is left of the house. **E** opens and shuts your door, **B** bars it from inside; in your next life, and when you start the game again, the bars are off, so that you get in. Zombies walk in where it is open, and beat on the weakest place where it is not. To take a piece down, press **T**
away from it, as if to plan another, and then hold the right button on it. Whatever rested on it falls and breaks, so begin at the top. When zombies or fire are at the last walls that hold up a floor or the roof, the screen warns you while you are inside; when you break them yourself it does not. It burns as any wooden house does, but for walls with metal on them, and a blast opens it.
Look up while planning and a floor or roof goes on top of the walls, nearer the higher you look. Stairs need four tiles in a row, and bring the floor tile at their top with them: keep **E** held. Under a roof with walls all round you are indoors, and it stays dry. Mind the walls below: when nothing holds a floor up any more it comes down, and zombies who cannot reach you upstairs see to that.
**A camp:** the list beside the open bag (**I**) also has a storage crate, a rain barrel, a campfire, spikes, a workbench and a work light. Click one, then **E** brings what it takes and, held, builds it. **E** opens the crate, which keeps what you put in it even after you die, and drinks from the
barrel, which fills when it rains, or fills an empty bottle or canteen there. Hold **B** to take one down again. A fire is seen from afar at night, by zombies too.
"Blueprint building" in the menu (Settings, Game) or `FANG_BLUEPRINT_BUILD=0` turns building off.

**Other people** (on in the full game; `FANG_NPCS=0` turns them off): you are not the only one alive. Scavengers go from house to house, builders board one up and live in it, bandits go about in bands. Some greet you, some warn you and shoot
if you come nearer all the same, and bandits shoot on sight. They are players without a person behind them: they see and hear only so far, tire, bleed, run out of rounds, and zombies hunt them too. What one takes out of a house is gone, and a
dead one can be searched. In Survival Arcade somebody comes by when you have been alone for a few minutes, and a band comes looking for you now and then, from a quarter of an hour into a life, two at first and up to five after a week; the screen says from where. They are of four levels, from rookie to elite, and better ones turn up the more
nights you have lived through. In the console `npc bandit veteran 3`, `npc scavenger friendly`, `npc raid`, `npc list` and `npc clear` put them there and take them away ([docs/design/npcs.md](../docs/design/npcs.md): how to tune them, how to try them
against each other, and how to let a model drive one).

A helicopter and an An-2 stand side by side on the apron of the airfield nearest the start, in survival and in flight; **F** takes the one
you stand beside, and the other stays where it was left. In survival that airfield is about 1 km north-east of the first start.
In the F1 console, `heli` or `plane` puts both back on the nearest apron and takes you to that one. **F** boards or exits on the ground.
The engine stands until you ask for power: hold **Shift**. A rotor needs 8 seconds before it lifts, the An-2 3.5 before it idles; left behind, they wind down, and whoever gets in again starts from there. **Shift** climbs, **Ctrl** descends, **WASD** moves, **Q/E** turn and **V** changes view.
The lift lever stays where it is let go: a tap moves it a little, holding moves it faster. Its notch in the middle (the lamp LEVEL) holds the height, and
the lever stops there on the way. To land, slow down and tap **Ctrl**: below 25 m the helicopter lets itself down gently and stops its drift, unless it
drops fast. Holding **F** in the air jumps out ([Flying](#flying-an-an-2-airfields-and-a-far-view)). **B** stops and hovers (the lamp HOVER), and **B** again flies on as before it, climbing, sinking or level, by where the lift lever was. If you changed the height with **Shift** or **Ctrl** while hovering, it holds the new one (LEVEL). The plane climbs at about 9 m/s with full power and the stick held back (S), one metre up for four forward. After a crash, **F** resets the aircraft.

With `FANG_SURVIVAL=1` (off by default, and then every frame is as before) the town becomes a single-player survival game:
search houses for food, water and weapons by day, and live through the pack that comes for you every night. The rules are ported
from ZombieGame and compared with its JavaScript. That is **Survival Arcade**; with `FANG_HARDCORE=1` beside it, or picked in the launcher, it is **Hardcore Survival**: slow and quiet, nobody is sent after
you by day or night, no supply crates, no brutes ([docs/design/modes.md](../docs/design/modes.md)). `tools\survive.cmd` starts it on Windows; `tools/check-survival.sh` plays a whole
life by script with three compilers' builds and compares the text. Whoever is shot, clubbed or run over falls as a ragdoll
(`worldlib/src/ragdoll.rs`). Things lie in the houses where they would (on tables, desks, beds and floors, or
behind the doors of wardrobes, fridges and cupboards): `E` takes the thing looked at, or opens and shuts what is in front. Towns have a police station, a school, a fire station and a power station; every town and larger village has a church, its steeple seen from afar, and one climbs from its nave by ladders to the organ loft and the bell ([docs/design/church.md](../docs/design/church.md)); and the country has bases,
prisons, laboratories, fire lookouts, water towers, a rare nuclear station and one sword memorial; towns have a square and a playground too; `FANG_CIVIC=1` shows them without the game, and
`tools/check-civic.sh` finds and builds each kind. Island mode (`worldgen/src/island.rs`, 10 km radius by default, with up to six small islands round it) surrounds the map
with bays, cliffs, beaches, lagoons and endless ocean, and gives it hills of up to 130 m (`worldgen/src/upland.rs`) and no desert (what would be desert is temperate country); `FANG_ISLAND_KM=k` resizes it, `FANG_ISLAND=0` brings back the endless continent and
`FANG_ISLAND=1` turns it on outside survival. `FANG_RIVERS` (with the mountains; `FANG_RIVERS=0` takes it back)
gives the island rolling land, lakes at their own height, rivers and bridges ([docs/design/rolling-land.md](../docs/design/rolling-land.md)); `FANG_FLOW` lets them run, with rapids and small waterfalls ([docs/design/flow.md](../docs/design/flow.md)). `FANG_ROADS`
(`FANG_ROADS=0` takes it back) joins its towns, airfields and landmarks by one network of curved highways, country roads, gravel roads and dirt tracks ([docs/design/roads.md](../docs/design/roads.md)). `FANG_LARGE_TOWNS`
(`FANG_LARGE_TOWNS=0` takes it back) makes one or two of the towns large, with a centre of blocks of flats and towers ([docs/design/cities.md](../docs/design/cities.md)). `FANG_SEA`
(`FANG_SEA=0` takes it back) makes the sea deep and all water clear, with surf, swimming and boats ([docs/design/water.md](../docs/design/water.md)). An island's summits
are white, and in its mountains stands a ski lodge one can walk into, with a cable car that has not run for years ([docs/design/mountains.md](../docs/design/mountains.md)), and somewhere a bunker under a hut ([docs/design/bunker.md](../docs/design/bunker.md)). With `FANG_CIVIC` it has a radio tower, a park before the sword
memorial, a port, a fishing village and a ferry, one of each ([docs/design/landmarks.md](../docs/design/landmarks.md)). Design, keys and what is missing: [docs/design/survival.md](../docs/design/survival.md).

## Gamepad

Windows only, for Xbox pads and others that work through XInput; it needs no setting and can be plugged in while the game runs.
A pad presses the keyboard's keys and moves the mouse, so every rule and replay stays as it is. Looking and flying are analog;
walking and steering a car are on or off, as with keys.

| Control | On foot (survival) | Bag open | Bicycle | Car | Plane, helicopter | Menu |
|---|---|---|---|---|---|---|
| Left stick | walk; press it to run | choose | pedal, brake, steer; press: hard | steer | fly | choose |
| Right stick | look; press it to jump, vault or climb through a window | | look | look | press: view | |
| RT / LT | attack / LT held: aim, tapped: down the sights | - / LT held: half a stack | pedal / brake | drive / brake, reverse | power up / down | |
| RB / LB | next / previous weapon; aiming in a battle royale: lean right / left | drop / turn | RB: bell | | rudder right / left | other column / - |
| A | use | take or use | use (standing) | handbrake | wheel brakes | select |
| X | reload | take all |  | radio | flaps | |
| Y | get in | pick up, put down | get off | get out | get out | |
| B | sneak; held: lie down | close |  | | assist | back |
| Cross | hotbar 1 to 4 | choose | eat, drink 1 to 4 | eat, drink 1 to 4 | eat, drink 1 to 4 | choose |
| Back | bag | close | bag (standing) | | | |

Start opens the settings menu. After death A begins again. Outside survival A (or the left stick pressed) runs and Back switches to
the free camera, where RT and LT go up and down. `FANG_PAD=0` turns pads off. The prompts on the screen still name the keyboard's keys.

## Walk-in houses

With `FANG_HOUSES` (both renderers; on in the Vulkan one) the houses
within about 90 m of the camera have rooms, all of them, up to three storeys. One can walk in at the
front door, through the rooms and up the stairs; windows are open holes one sees through, doors stand open (in the
survival game they are shut at first: `E` opens and shuts them, and zombies beat them down), the
camera comes in close and stays inside the walls, and zombies collide with the walls as the figure
does. The rooms are furnished (`worldgen/src/furnish.rs` places the pieces, `worldlib/src/furniture.rs`
draws them), always with a free way from door to door. Cars, the aeroplane and the free-fly camera
treat a house as solid, as before.
The plans come from ZombieGame's house planner (`worldgen/src/houseplanner.rs`), one for every
lot and always the same one. `tools/check-walk.sh` walks through 24 houses and checks walls,
floors and the camera in every frame.

An airfield's control tower (nine flights up to the cab), its hangar and the garden sheds can be walked into
too (`worldlib/src/sites.rs`).

Shops, diners, schools, blocks of flats, police and fire stations have a ladder to the roof, and a barn one to its hay loft: walk into it to
climb, forward goes up and back goes down, and from the roof walk out at it to go down. Zombies climb after you ([docs/design/ladders.md](../docs/design/ladders.md)).
