# The world

The game made with Fang: an endless procedural world to walk, drive, fly and survive in. The engine is `fang/`, `fangvk/`, `fangsound/`,
`fangsynth/` and `rattlib/`, and never uses anything from here (`tools/check-engine.sh` checks that). What the world does, its keys, its switches and
how to run it are in [the guide](GUIDE.md); the designs are in [docs/design](../docs/design).

Each folder is one crate, built by name with the scripts in `tools/` (`bash tools/wsl.sh EXAMPLES=walkcheck tools/build-rustc.sh`). A program
that uses a crate from here belongs here too, not in `examples/`.

| Libraries | |
|---|---|
| `worldgen` | the world from its seed, as numbers: terrain, towns, roads, houses, furniture. No drawing |
| `worldlib` | the game that does not draw: chunks and their geometry, the figure, cars, zombies, the state and its controls |
| | its modules are in layers, world, figure, vehicles, survival and game, and use only what is below them ([layers.txt](worldlib/layers.txt), `node tools/check-layers.mjs`) |
| `flightlib` | the An-2: its mesh and flight model ([README](flightlib/README.md)) |
| `survival` | the rules of the survival game: items, needs, weapons, zombies, loot |
| `gate` `wire` | plain Rattle, proved: the multiplayer server's connections, and its messages ([README](worldserver/README.md)) |
| `areas` | plain Rattle, proved: what a server's world remembers, as a file, and the book of doors |
| `minds` | plain Rattle, proved: whom a server's zombies are after, what they see and hear |
| `wire_rs` | `wire` for `rustc`, written by `tools/strip.sh` |

| Programs | |
|---|---|
| `world` | the world in the software renderer |
| `worldvk` | the world on Vulkan, in a window or offscreen: the one to play |
| `flightview` | the An-2 alone over a flat field |
| `furnishview` | pictures of furnished floors of any kind of building, and of single pieces |
| `roomview` | where to stand to see houses and each of their rooms; `tools/room-sheet.sh` takes the pictures |
| `itemview` | pictures of the things that lie about, and as they were; `tools/item-sheet.sh` runs it |
| `boatview` | pictures of the two boats from several sides |
| `posecheck` | the poses of the hands: checks every weapon at every pace and way of looking, and draws sheets of them (`tools/pose-sheet.sh`) |
| `worldserver` | the multiplayer server, plain Rattle, proved ([README](worldserver/README.md)) |
| `hear` | plays the patches of `sounds/` without a sound device, and measures them |
| `tourscript` | writes the input script of the ground tour |
| `worldbench` | the height-field benchmark |

| Checks (headless, PASS or FAIL) | of |
|---|---|
| `worldcheck` | `worldgen` against the original JavaScript |
| `flightcheck` `aircheck` | the flight model; the aeroplane in the world |
| `survivalcheck` | the survival game, played from a script |
| `editcheck` | the world's edit files |
| `stagecheck` | scenes ([docs/design/scenes.md](../docs/design/scenes.md)); the scenes themselves are in `scenes/` |
| `carcheck` `walkcheck` | driving, and a shared world's vehicles and aircraft as a client shows them; walking through houses |
| `bikecheck` | the bicycles |
| `manycheck` | a world that keeps chunks for several eyes (a server) against the one for one eye |
| `housecheck` `furnishcheck` | house plans; furniture |
| `roomcheck` | the rooms of every kind of building as a visitor finds them: windows clear, no floor shut off, all in reach |
| `cluttercheck` | what was left behind in the rooms: out of doorways, stairs, windows, furniture and loot, and inside its budget |
| `planecheck` | no two faces that look different share a plane: furniture, rooms, roads |
| `towncheck` `streetcheck` `civiccheck` | what stands in towns; streets; public buildings |
| `powercheck` | the power grid: where pylons, poles and yards stand, and how high the wires hang ([docs/design/power.md](../docs/design/power.md)) |
| `namecheck` | the names of towns and their signs, the same from both compilers |
| `plantcheck` `treecheck` `farhousecheck` | plants; distant trees and houses (boxes, and with `meshes` the buildings' own meshes) against the real ones |
| `eztreecheck` | the shapes of the branching trees |
| `netcheck` | the server's messages, hashes and saves |
| `reliefcheck` | mountains, and that nothing stands in a lake |
