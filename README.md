Hey Claude, make a game engine using Anthropic's new Rattle programming language, make no mistakes

# FangEngine

Fang is a small game engine written for [Rattle](https://github.com/anthropics/rattle), Anthropic's
Rust-like, dependently-typed language: a software 3D rasterizer, a Vulkan backend, and an endless
procedural world to walk, drive and fly through. It was built by AI agents, so everything in it can be
run from a script and checked from text, without anybody looking at a screen.

**Nearly all of it is Rust source that the Rattle compiler also accepts, and the Windows program is built by
`rustc`, not by Rattle:** see [Is it Rattle or Rust?](#is-it-rattle-or-rust)

![Driving down a street of a generated town](docs/top-street.jpg)
![The helicopter over the forest beside an airfield](docs/top-flight.jpg)
![The An-2 on its circuit at dusk](docs/top-dusk.jpg)

| | |
|---|---|
| ![The forest floor](docs/look-forest.jpg) | ![A town, its airfield and a mountain from the air](docs/look-air.jpg) |
| ![Rain at night, with headlamps and lit windows](docs/look-night.jpg) | ![The first night of the survival game](docs/look-survival.jpg) |
| ![The sword memorial of the survival world](docs/look-memorial.jpg) | ![A police station](docs/look-civic.jpg) |
| ![The island from the sea](docs/look-coast.jpg) | ![The map](docs/look-map.jpg) |

These are frames of the engine as it is now, drawn by the Vulkan backend with no texture files.

## Is it Rattle or Rust?

Both. Rattle has two dialects, and this repository is almost entirely in the one that is also Rust:

- **The Rust dialect (`.rs` files): about 320 files, all of the engine and the games.** This is ordinary Rust, kept to
  what both compilers take. Rattle can prove such a file memory-safe, but the file cannot hold a contract.
- **Plain Rattle (`.rt` files, with proofs in `.antt` files): [`examples/rules/`](#proved-gameplay-rules-examplesrules), and the
  [multiplayer server](world/worldserver/README.md).** This is the language with contracts and proofs of behaviour, and `rustc` cannot build it. The server walks its players by the engine's `.rs` code.

What you run depends on the compiler that built it:

| Program | Built by | Proof |
|---|---|---|
| Linux, `tools/prove.sh` | Rattle | Memory safety: the engine, the libraries and the programs that script lists |
| Linux, `tools/build-server.sh` | Rattle | The multiplayer server: memory safety, and what its crates promise |
| Linux, `tools/build.sh` and `tools/build-vk.sh` | Rattle | None checked in these builds |
| Linux, `tools/build-rustc.sh` and `tools/build-vk-rustc.sh` | `rustc` | None |
| **Windows**, `tools/build-vk-win.sh` (what `tools\play.cmd` and `tools\survive.cmd` start) | **`rustc`** | **None** |

- **Why Windows is `rustc`.** The official Rattle compiler only targets x86-64 Linux. A proof is about the program that Rattle
  builds, so it does not carry over to the Windows program, though most of the source is the same.
- **Never proved:** the Vulkan backend (`fangvk/`), the sound output (`fangsound/`), the network client (`fangnet/`), `rattlib-vk/`, the programs that open a
  window with them (`worldvk`, `rollervk`, `picturesvk`, `starlanevk`), and a few development tools (`civiccheck`, `reliefcheck`, `farhousecheck`,
  `furnishview`, `tourscript`). The Rattle compiler does build all of these for Linux.
- **Not accepted by Rattle as they are:** the four Windows-only files (`fangvk/src/window_win.rs`, `fangvk/src/win32.rs`,
  `fangsound/src/winmm.rs` and `fangnet/src/winhttp.rs`, about 2,200 lines). They use `extern "system"`, `#[link]` and `read_volatile`, which the compiler
  refuses at the commit we use. On Linux `#[cfg(windows)]` leaves them out, so Rattle never sees them.

## What it does now

- **One source, two compilers.** Apart from those four Windows files and the plain Rattle, the Rattle compiler and `rustc`
  build the same code unchanged and give byte-identical frames on scripted runs.
- **Proved, on Linux.** Rattle proves the engine, the world and the game rules memory-safe with no annotations; the Vulkan
  and sound code and the Windows program are not proved.
  Two pieces go further, with contracts: gameplay rules ([below](#proved-gameplay-rules-examplesrules)) and the
  [multiplayer server](world/worldserver/README.md).
- **An endless world from a seed:** terrain, three biomes, lakes, towns on a road network, mountain
  ranges, airfields. Much of the generator is ported from a JavaScript game, and the ported parts are
  checked value by value against it; the mountains and airfields are new.
- **Seeded Slavic town names, Cyrillic signs and an English map:** each town gets a deterministic
  Cyrillic name from a feature-aware Russian/Czech morpheme composer (mountains, lakes, forests,
  swamps, deserts, airfields, power/industrial sites and paired neighbor towns) blended with a tiny
  trained fixed-point neural network (`world/worldgen/src/townname.rs`,
  `tools/train-townname-nn.py`). With the richer look, towns get 3D vector-stroke Cyrillic
  entrance/exit signs (`world/worldlib/src/townsign.rs`, red diagonal slash on the back) and an
  map with the real roads, houses, lakes and runways on it (`M`, or console `map`; also `towns`, `tp town <name>`). The mouse has a pointer on it: drag with the left button, set a marker with the right one (again on it: gone), click a marker to name it; markers stand in the world too, with name and distance (setting "Markers in World"); `tp marker NAME` goes there, `markers` lists them; `tp port`, `tower`, `memorial`, `village`, `ferry` or `lodge` goes to an island's own places. They are kept in `fang-markers.txt`, each for its own world.
- **A long view:** real geometry to 720 m, then ray-marched terrain to 42 km with stand-in forests to
  24 km, houses to 12 km, roads and runways ([Flying](#flying-an-an-2-airfields-and-a-far-view)).
- **A look without texture files:** sun shadows, surface patterns computed in shaders, forests of six East European species with real
  branches and leaves, swaying grass, kerbs and crossings, volumetric clouds, and a day that runs into a night with
  street lamps and lit windows.
- **Weather:** rain that wets the ground, storms with lightning, snow that settles and thaws, seen and heard; each world
  has its own spells.
- **Things to do:** fly an Antonov An-2 with a flight model that stalls, or a helicopter; drive ten kinds of vehicle,
  from a hatchback to an ambulance; walk into furnished houses, control towers and hangars; or stand against 3,000 animated
  zombies drawn as instances.
- **A survival game** ([Survival](#survival)): search houses by day and hold out by night, with food, water, a bag, guns,
  doors that zombies beat down, sneaking, packs that call each other, public buildings to search, town squares, a 90 m sword memorial, and a map. It plays on an
  island with beaches, cliffs and an ocean, rolling land, lakes, rivers and bridges. One swims in the sea and the lakes, and rowing boats and motor
  boats lie at the shore ([docs/design/water.md](docs/design/water.md)). Every island has a radio tower that still transmits, a port, a fishing
  village and a ferry to its largest islet ([docs/design/landmarks.md](docs/design/landmarks.md)).
- **Together on one island, a beginning:** in the launcher's mode "Online" one picks a server from a list, and players from browsers and from Windows walk about on one server, see each other in the clothes each has chosen, open doors and meet in houses. They drive cars with others in the seats beside and behind them, ride bicycles, row and steer boats, cross on the ferry, fly the airfields' aircraft and jump out of them with a parachute. The server remembers players, doors, vehicles, what was taken and what was dropped. Its zombies are the same for everybody and come after whoever they notice: until there are real fights, one punch kills them, and whom they catch wakes somewhere else on the island with everything still in the bag
  ([docs/design/multiplayer.md](docs/design/multiplayer.md)).
- **Dress the character:** clothes, hair, a hat and a backpack, from the settings menu or the console (`outfit`, `pack`, `hat`).
- **Sound without recordings:** motors, tyres, steps, weather, guns and voices are synthesised from short text files in `sounds/`,
  each heard from where it is ([docs/design/audio.md](docs/design/audio.md)).
- **A world that can be edited:** trees, things and houses are taken away or placed on top of the seed, from a file, in the
  console or by aiming and clicking while playing ([docs/design/edits.md](docs/design/edits.md)).
- **On the GPU:** Vulkan through Rattle's C interface with hand-written bindings, GLSL or HLSL shaders,
  and compute shaders (flocks of up to 16,384 birds). A native Windows build opens its own window and takes a [gamepad](#gamepad).
- **In a browser:** the same world and its modes through WebAssembly and WebGPU (`tools/build-web.sh`), and as a zip for
  itch.io (`node tools/pack-itch.mjs`).
- **Small games on rattlib** ([below](#rattlib-a-small-game-library-rattlib)): bricks, roller, skyhop, snake, invaders, jumper,
  gallery, and Starlane, a 3D space shooter that also runs on Vulkan.
- **Other examples:** 3D asteroids playable in a browser, and 2D lighting with radiance cascades.

The Vulkan game (`worldvk`) has all of it without a switch: the richer look, clouds, mountains, the land beyond the chunks, cars, houses with
rooms, and the island's sea, rivers and roads. Ten switches turn one of them off with `=0`, for the checks, and `FANG_PLAIN=1` all that are not set
to 1 ([fangvk/README.md](fangvk/README.md), "The full game"). In the software renderer (`world`) they are off by default. To open the **launcher & settings menu** (mode, resolution, fullscreen, VSync, volume, sensitivity, graphics): `tools\play.cmd` on Windows or `bash tools/play.sh` on Linux (`Esc` opens the in-game settings menu). `tools\rattlib.cmd` lists every mode and every rattlib game in a console; it always runs what is on `master` and builds it first when it is out of date (`tools\install-start-menu.cmd` puts it in the Start Menu). To jump straight into survival on Windows: `tools\survive.cmd` ([Survival](#survival)). `tools\world.cmd`, `tools\drive.cmd` and `tools\onslaught.cmd` open the world without it, organic towns for driving, and the zombie horde. `tools\fly.cmd` starts beside the aeroplane. `FANG_EDITS=FILE` (both renderers) applies hand-made changes on top of the seed, trees taken away, things placed, and the console (`` ` `` or F1, `help edit`) changes them while playing, as does aiming and clicking after F2 ([World edits](docs/design/edits.md)). Houses too: `remove house`, `place house small|medium|large`, and in edit mode one is aimed at, taken in the hand, placed, moved and removed like any thing, and the map on M follows. The furniture in them too, the seed's pieces included. `bash tools/edits.sh check FILE` says what a file does.

## Built by agents, checked without eyes

The project is also a test of how agents build software together.

- **Every run can be a script.** Offscreen, a game never reads a clock: a list of key presses always gives
  the same frames, with either compiler, so an agent can replay any moment and compare.
- **Checks instead of looking.** Popping at the edge of the view, frame times in flight, take-offs
  and landings on six seeds, parked cars, walks through 24 houses: each has a shell script that answers
  in text, with a verdict or with numbers to compare. `tools/check-all.sh` runs the standard set (builds,
  proofs, flight, the server, default pictures) in about twenty minutes, once a day; `--branch` is the three-minute part.
- **Sessions that can be played again.** A session in the window is recorded as a tape and replays exactly. F8 files a report
  with that tape; `tools/report.sh` then replays it, searches the commits for the one that broke it, shortens it to what
  matters, and makes a clip of before and after ([docs/design/feedback.md](docs/design/feedback.md)).
- **Agents in parallel.** Each agent works in its own checkout with its own build folder, nothing
  opens a visible window, and shared resources queue behind locks ([AGENTS.md](AGENTS.md)).
- **rattlib** ([rattlib/README.md](rattlib/README.md)) is the same idea as a library, in raylib's
  spirit, for a program that cannot see the screen: you draw by name, play from a script, and read
  text that says what is on the screen and what looks wrong.

Earlier pictures, from the software renderer:

![Title screen](docs/title.png)
![Gameplay](docs/gameplay.png)
![Procedural world](docs/world-town.png)

## Status: no mistakes (so far)

**Everything here except the four Windows-only files compiles with the Rattle compiler, for Linux, and the engine, the
libraries and most of the examples are proved memory-safe by it.** [Is it Rattle or Rust?](#is-it-rattle-or-rust) lists what
is not.

- **Compiles unchanged.** The code was first developed against ordinary `rustc`, as plain `.rs`
  files in Rattle's Rust dialect. The first Rattle build needed no source changes. Built with the
  fully bootstrapped compiler at commit `3237c14` of the Rattle repository.
- **Same output as `rustc`.** For every example, the Rattle dev build, the Rattle `-O3` build and
  the `rustc -O` build produce byte-identical frames at the end of multi-thousand-frame scripted
  runs (and at every 250th frame of a 9,000-frame asteroids run).
- **Proved.** `tools/prove.sh` runs Rattle's normal verified build through Bazel. With no contracts
  or annotations from us, Rattle generates and checks a proof for the engine, the world generator
  and every example that script lists (not the Vulkan programs), and emits verified executables. That takes about two minutes cold (mostly
  Rattle's own standard library) and under 30 seconds warm.
- **What the proof covers.** It is the Rust dialect's automatic safety proof: no undefined
  behaviour, so no out-of-bounds writes or use-after-free. It does not rule out panics (a bad index
  or an integer overflow aborts the program instead), and it says nothing about drawing the right
  picture. Functional correctness would need hand-written contracts.
- **Speed.** Headless at 640x360 on a Ryzen 9 9950X3D under WSL, asteroids runs at about 550
  frames/s as a Rattle dev build, 640 at `-O3` and 640 under `rustc -O`. The world example runs at
  about 240, 290 and 280 while flying fast. A small program builds in about 0.4 seconds including
  Rattle's standard library; an example with the engine takes about 5.

## How it works

Rattle only targets x86-64 Linux, and a plain Rattle program has no libc, so no window and no
WebAssembly. Fang's core therefore rasterizes on the CPU and talks to a host over stdin/stdout
(the optional Vulkan backend below links a C image and reads its frames back into the same protocol):

```
browser canvas  <--WebSocket-->  Node bridge  <--stdin/stdout-->  game (Linux executable)
```

The protocol ("FANG v2") is lockstep. The game writes a 10-byte header (`FANG`, version, width and
height as little-endian u16). Then for every 20-byte input record it receives (frame time in
milliseconds, mouse buttons, wheel, relative mouse motion, a 64-bit key mask) it advances one frame
and writes the frame back. The game never reads a clock, so a script of inputs always gives the
same frames. The mouse looks around: click the browser page to capture it, or hold the right button
in the Vulkan window. `bridge/README.md` has the record layout, the key table and the script format.

## The engine (`fang/`, about 2,400 lines)

A library crate with no dependencies beyond Rattle's `core` and `std`.

| Module | Contents |
|---|---|
| `math` | `Vec3`, `Quat`, column-major `Mat4`, and its own `sin`/`cos`/`tan`/`atan2` (Rattle's floats have no plain trig methods) |
| `mesh` | Indexed triangle meshes; generators for a cube, icosphere, lumpy rock and ship |
| `render` | Z-buffered, flat-shaded triangle rasterizer with backface culling, near-plane clipping, frustum rejection and distance fog; depth-tested 3D lines and points; constant-alpha blended skinned meshes (depth tested, not written) |
| `anim` | Skeletons, looping clips, cross-fading and forward kinematics |
| `skin` | Rigidly skinned meshes (one bone per vertex), drawn with `Renderer::draw_skinned` |
| `camera` | Quaternion-oriented perspective camera |
| `frame` | RGBA framebuffer with depth, 2D pixels, rectangles and lines |
| `font` | Built-in 5x7 bitmap font and number drawing (no `format!` needed) |
| `rng` | Deterministic xorshift generator |
| `host` | The stdin/stdout frame protocol |

![Engine demo scene](docs/engine-demo.png)

`examples/demo/` is the scene above.

## Example: asteroids (`examples/asteroids/`, about 1,200 lines)

Asteroids in 3D: a Newtonian ship with a chase camera, wrap-around space centred on the ship, rocks
that split into smaller rocks, particles, waves, three lives, a radar and an arrow pointing at the
nearest rock. Gameplay constants live in `examples/asteroids/src/game/tune.rs`.

Controls: arrows or WASD steer, Shift thrusts, Space fires, X brakes, Enter restarts.

## The world (`world/`)

The game made with Fang has its own folder; [world/README.md](world/README.md) says what each crate in it is.

An endless, seeded world streamed in chunks around the camera: terrain, biomes (temperate, desert,
swamp), lakes, a road network with towns, houses, three kinds of tree, and rocks. Fly or walk through
it; Enter switches seed. A third-person character runs through it, with a skeleton, four animation
clips and a boom camera, all drawn by the same software rasterizer.

![Character running through a town](docs/character-run.gif)

![Town from the air](docs/world-town.png)
![Street level](docs/world-street.png)
![Lake](docs/world-lake.png)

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
- **Simplified or original to this example:** tree and rock scatter rules, house shapes, lake beds,
  water shading, and roads draped on the terrain instead of cut into it.
- **Not ported:** swamp pools, the game's newer simplex-based terrain, caves and highways. (Organic towns and house interiors came
  later, see below; the river network is ported and checked, but the world does not use it yet:
  [docs/design/rivers.md](docs/design/rivers.md).) Because of the missing pools and a town rule, the full height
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

The character is a code-generated low-poly body (the generator is ported from ZombieGame) rigidly
skinned to a 22-bone skeleton. The clip is chosen from ground speed and its playback rate follows
the speed, so planted feet do not slide at steady speeds. The engine side is generic: `fang::anim`
(skeleton, clips, cross-fading) and `fang::skin` with `Renderer::draw_skinned`.

Skeleton and animations: Universal Animation Library (Standard) by Quaternius
(https://quaternius.com), CC0 1.0. Only the 22 bones and eight clips are in the repository, as a
generated table (`world/worldlib/src/rigdata.rs`, made by `tools/rig/export-rig.mjs`); see
`world/world/RIG-LICENSE.txt`.

View distance is adjustable while running, from 2 to 14 chunks each way (the fog and far plane
follow). Headless at `-O3`: about 300 frames/s at the default 6 chunks with the character, and roughly
135 to 155 frames/s at 14 chunks (841 chunks loaded, 55,000 to 67,000 triangles in view). In the browser the
page shows the displayed rate, which the bridge caps at 60, and the time the game itself takes per
frame.

Controls, character mode: up or W runs, down or S steps back, A/D or Q/E step
aside (the figure keeps facing ahead), left/right turn the camera, Shift walks, Space
sprints, X close-up, C switches to free-fly, - and + change the view distance, Enter next seed.
Free-fly: arrows move and turn, A/D go sideways, Shift rises, X descends, Space goes fast.

Houses, trees and rocks stop the character.

## Vulkan backend (`fangvk/`, `world/worldvk/`)

The same world, character and controls drawn through Vulkan 1.0 instead of the software
rasterizer: 1280x720, 4x multisampling, lighting and fog per fragment, and a sky pass.

![The world through Vulkan](docs/world-vulkan.png)
![Town from the air through Vulkan](docs/world-vulkan-air.png)

- **How it reaches Vulkan.** With the official compiler and its documented C interface: `extern "C"`
  declarations in Rattle, and a link step that joins the program to a small C-linked image that
  pulls in `libvulkan.so.1`. No compiler fork. The bindings (61 structs) are hand-written and a
  script checks every size, offset and constant against the system Vulkan header.
- **Window or browser.** `worldvk --window` opens a window (xcb bindings, also hand-written),
  presents through a swapchain and reads the keyboard from the window; the HUD is drawn on the GPU.
  Without `--window` each frame is rendered offscreen, read back and sent through the same protocol
  and bridge as everything else.
- **Checked.** The Khronos validation layers report no errors or warnings over scripted runs and a
  6,500-frame soak. Rattle dev, Rattle `-O3` and `rustc` builds give byte-identical frames. The
  software world example is bit-for-bit unchanged.
- **On a real GPU.** Tested on an RTX 5080 through Mesa's Vulkan-on-D3D12 driver in WSL (built
  from source; experimental and not conformant) and on Mesa's CPU driver, llvmpipe. 1280x720, 4x
  multisampling, vsync off, on a Ryzen 9 9950X3D:

  | | RTX 5080 | llvmpipe (CPU) |
  |---|---|---|
  | Window, default view (35,000 triangles) | about 210 frames/s | about 110 |
  | Window, maximum view (97,000 triangles) | 185 to 215 | about 50 |
  | Browser bridge, default view | 80 | 84 |
  | Browser bridge, maximum view | 67 | 62 |

  In the window, the GPU's frame is mostly the present call (3 to 4 ms through WSLg's compositor;
  one run in several it drops to 0.4 ms and the rate passes 700). Through the bridge, reading the
  frame back (5 ms) and the pipe (4 ms) cost more than rendering. Validation is clean on both
  drivers, including forced swapchain rebuilds. The software rasterizer does 322 and 185 at 640x360.
  The real keyboard and the window's close button were exercised only with synthetic X events.
- **Not proved.** A verified build refuses the 92 foreign functions (75 Vulkan, 17 xcb) until each is given a contract
  in Rattle's proof language, and fangvk's own pointer code would then need proofs too. The
  unverified build works. The engine and the world it draws are still proved on their own; `worldvk` as a whole is not.
- **Shaders are GLSL**, compiled to SPIR-V by `tools/shaders.sh` and committed as a generated table.

Build with `bash tools/build-vk.sh -O3` (needs `libvulkan.so.1`, `libxcb.so.1` and a C compiler).
Add `--headless` to run the windowed path without showing a window (for tests).
Run `bash tools/run-worldvk.sh --window` for a window (`--gpu` selects the D3D12 driver in WSL), or
run the `worldvk` binary through the bridge like the others. See `fangvk/README.md`.
On Windows without WSLg: `bash tools/build-vk-win.sh` in the WSL distro cross-compiles `build/worldvk.exe` (rustc, its own Win32 window,
the GPU's `vulkan-1.dll`), and `tools\fly.cmd` opens the flight demo in a window; click in it to capture the mouse, Esc releases it, Alt+Enter or F11 switches full screen.
Hold Alt to look around without turning: the run, the aim and the flight stick stay, and the view comes back when you let go.
See "Native Windows build" in `fangvk/README.md`.
In a browser with WebGPU: `bash tools/wsl.sh tools/build-web.sh`, then `tools\web.cmd`, opens the launcher and plays every mode in the page
(rustc for WebAssembly, the same renderer over WebGPU, not proved). See "In a browser" in `fangvk/README.md`.

Prior art: [RattleSnake](https://github.com/SamG-Coder/RattleSnake) runs Vulkan and DirectX 12
natively on Windows by way of a forked compiler that lowers Rattle to C, and
[rattle-vulkan](https://github.com/Raikzer/rattle-vulkan) showed the official C interface reaching
a Vulkan device. No code from either is used here.

### Organic towns

Every town has streets grown as curves. In the endless world the straight country roads lead into them; Survival's island has its own curved
ones. The grid towns of the original are still in the code, for the checks that compare with it and for sessions recorded while there was a choice.

![An organic town on the Vulkan backend](docs/organic-town.png)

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

![A bend](docs/organic-bend.png)

### Onslaught: a skeletal mesh instancing test

Press `O` in the world (either renderer) and zombies converge on the character, who fires
automatically at the nearest one. Press `O` again to end it. It is off by default and changes
nothing while off. The rules follow the onslaught mode of the game the world came from: a spawn
curve that climbs from 9 zombies at ten seconds to 3,000 at fifteen minutes, walkers, runners and
brutes, experience and levels that upgrade the weapon from pistol to machine gun. Bosses, co-op and
level-up choices are left out. Zombies chase in a straight line, push each other apart and slide
along buildings, trees and rocks.

![700 zombies close in, in the richer look](docs/look-horde.jpg)
![3,000 zombies on the Vulkan backend, in the plain look](docs/horde-vulkan.png)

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

### Flying: an An-2, airfields and a far view

Every village or larger town has a 600 by 40 m grass airstrip outside it, with an apron, a hangar, a
31 m control tower (white and orange, in the richer look grey with a worn red and white band, to find the field by from the air), a windsock and a dirt track to
the nearest road. Press `G` to go to the nearest one. An Antonov An-2
biplane stands on the apron: walk up, press `F` to board, and fly.

![The An-2 over the procedural world on the Vulkan backend](docs/an2-flight.jpg)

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
  is down; ten minutes after a crash a new one stands on the apron, once you are 150 m from the spot ([docs/design/vehicles.md](docs/design/vehicles.md)).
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
  From high up you can see where the trees stop.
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
  ([docs/design/bleak.md](docs/design/bleak.md)). Near the camera
  dense grass, flowers, ferns, reeds and dry tufts stand on the ground and sway in the wind, the trees have roots, ragged
  crowns and drooping pine tiers, and bushes grow among them (`world/worldlib/src/groundcover.rs`, `foliage.rs`). With it off every
  frame is exactly what it was, and the software renderer does not have it. Pictures: [a street](docs/top-street.jpg),
  [night](docs/look-night.jpg), [the crowd](docs/look-people.png), [from the air](docs/look-air.jpg), [clouds at sunset](docs/look-clouds.png).
- **Forests** (part of the richer look): the trees have real branches, thousands of leaves and their natural
  size, 12 to 20 m and up to 30 m in the high woods of bare trunks, and stand close: Scots pine, birch, oak, spruce, alder and aspen, each where it would grow in Eastern Europe.
  Some have dried out or died; young trees, bushes, ferns, bilberries and fallen trunks stand and lie on a floor of needles ([picture](docs/look-forest.jpg)). After the method of EZ-Tree ([THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md),
  [docs/design/forest.md](docs/design/forest.md)). To try it: `tools\fly.cmd`, then `tp 1862500 28500` in the console.
- **Sound** (worldvk with `FANG_VK_SOUND=1`; the two launch scripts set it; heard on Windows): the car's engine and tyres, the aeroplanes, the
  wind and footsteps, with weather the rain, the gale and a thunder after each strike, and in survival shots, blows, doors, hands and the zombies' voices, synthesised from the text files in `sounds/`, each heard from where it is ([docs/design/audio.md](docs/design/audio.md)).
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
- **Scenes and films** ([docs/design/scenes.md](docs/design/scenes.md)): a text file says which island, who and what is on it (people, vehicles, zombies), what they are to do and when,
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
  player in survival. On a server everybody has the same weather.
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

![A range seen from 300 m up with the distant terrain on, in the low sun: crest, spurs, snow, and the shadow of one ridge on the next](docs/far-terrain.png)

![A 48-chunk view from the air](docs/far-view.png)

### Driving: cars at the kerb

![An ambulance, one of the ten kinds of vehicle](docs/look-drive.jpg)

With `FANG_CARS` (both renderers; on in the Vulkan one) sedans and pickups
stand along the streets of the towns, grid and organic. Walk up to one, press `F`, drive it, and get out.

- **Ported from ZombieGame:** the undamaged sedan, pickup and police car (`worldlib/src/carmodel.rs`)
  and the driving step (`cardrive.rs`). `tools/golden/cars.mjs` compares the 744 numbers of the three
  models and a scripted 20 s drive (6,000 numbers) with the original JavaScript: all identical to the
  last bit.
- **In the world** (`parkedcars.rs`, `cars.rs`): where cars are parked depends on the seed and the
  chunk only (about 25 in the 390 m square round the start of the default seed). In addition to the
  sedan, pickup and police car, Fang adds a sports coupe, 4x4 SUV, box truck and ambulance (all seven
  spawn at the kerbs with distinct meshes and handling, and police cars now spawn at kerbs too; the
  console command `car <type> [0-7]` spawns any vehicle directly). A car follows the
  ground, and stops dead at a house, a tree, a rock, the hangar, the aeroplane, another car or water.
  Standing cars stop walkers and zombies, and a car you leave stays there as long as the program runs.
  `tools/check-cars.sh` checks the parked cars of six seeds, and in the real game the walk to a car,
  getting in and out, the street, the stop at a house, a parked car and a lake, and that a car left
  behind is still there; the text is the same from the `rustc`, Rattle and Rattle -O3 builds.
- **Controls:** `F` near a car gets in (the plane keeps `F` when it is nearer); up/down or `W`/`S`
  drive and brake, then reverse; left/right or `A`/`D` steer; Space is the handbrake; the mouse looks
  around; `F` gets out once slower than 9 km/h. Top speed is 65 km/h. In survival `T` turns the radio on and off (`docs/design/landmarks.md`, "The signal").
- **Police cars** also stand at the kerb before the police stations, one or two to each, wherever there are public
  buildings (survival, or `FANG_CIVIC=1`).
- **Not there:** damage, fuel and the other vehicles of the original. Zombies can still reach a driver, and the driven car
  does them no harm. Cars are kept and drawn within 7 chunks (210 m) of the camera.

### Bicycles

Where the full game has cars (`FANG_BIKES=0` takes the bicycles away again; `FANG_PLAIN=1 FANG_CARS=1` and the software `world` have none), a bicycle leans here and there against the front of a house: about one house in seven in
towns and one in four in villages and at farms, and a few at a school, a police station and the ferry's landing. **F** beside one gets on,
**F** when it is slow gets off and leaves it standing. **W** pedals, **S** brakes and then walks it back, **A**/**D** steer,
**Shift** pedals hard, the mouse looks round, the **left mouse button** rings the bell (standing too; in survival zombies hear it as far as one
of their own cries). 10 m/s on a road (14 hard), faster than one runs also on grass, slower on sand, and it stops at water. It leans into a
turn only when it is fast. Riding into something faster than 8 m/s throws the rider off. Nothing can be shot, struck or used while riding; **E** and the bag work when it stands.
In survival hard pedalling costs breath, coming off costs health, and a bicycle is heard much less far than steps. The console word `bike`
puts one beside you. `tools/check-bikes.sh` checks all of this. The numbers: [docs/design/vehicles.md](docs/design/vehicles.md), V2.

### Survival

Run `tools\testmap.cmd`, or pick Test Map in the launcher, for a small island with every vehicle and item laid out and no zombies ([docs/design/modes.md](docs/design/modes.md)).
Run `tools\royale.cmd`, or pick Battle Royale in the launcher, to jump out of an aeroplane over a small island with 19 bots, a new island each round, find a weapon and stay in the closing circle: the last one alive wins. `tools\zombie-royale.cmd`, or Zombie Royale, is the same with zombies: every shot calls them.
Run `tools\airlift.cmd` for a flight and rifle demo in survival. It starts you beside a helicopter with 40 shared rifle rounds.
Use **1** for the Mosin-Nagant (bolt action), **2** for the M1 Garand (semi-automatic) or **3** for the Winchester (lever action).
Press **R** to load, hold the right mouse button to aim and click the left button once per shot. The rifles also turn up in houses.

**The inventory** (**I**; a searched container opens it too): left what lies near (the open container or a garment opened where it lies, and the
things within reach: on the ground, on furniture, and in cupboards that stand open), in the middle your figure with the places on the body and the hands, right the grids of all you wear.
**Mouse:** a click takes what lies near (on a garment on the ground with room inside it opens it); a double click uses, wears or takes in hand; a drag moves a
thing to a cell, a place, a key of the hotbar or, outside the window or onto the vicinity, to the ground; green, yellow and red say whether it
fits, changes places or cannot go there. **R** turns what you drag, **Ctrl** takes half a stack; the wheel scrolls a long column. **Keys:**
the arrows (or WASD) move the mark, **Enter** takes or uses it, **M** picks it up and puts it down (as a click then does), **X** drops it, **E** takes all of an open
container or garment, **I** closes. With a gamepad: the table under [Gamepad](#gamepad).

**Parts for guns** (on in the full game; `FANG_ARMS=0` turns them off): with a gun in your hands, a row under it has its places: muzzle, sight, rail, magazine. Drag a
part there or onto the gun, or double click it; click what is fitted, or drag it off, to take it off. A suppressor, one of scrap (made at a
bench from 2 scrap and 1 tape), a red dot, a rifle scope, a foregrip, a bipod and an extended magazine; which gun takes which is in
[docs/design/arms.md](docs/design/arms.md). A part belongs to the kind of gun: every pistol you carry has what one has. What is fitted is seen,
on the gun in your hands and down the sights (a red dot shows its dot, a scope on an AK or a Mosin works as the hunting rifle's). Testers: `fit red_dot`
in the console puts a new part on the gun in the hands, `fit none` takes them all off into the bag.

The **submachine gun** fires as long as the button is held: 30 rounds, on the pistol's 9 mm. Some police stations and
army bases have one, and so does the first supply crate. In the console (F1): `give smg` and `give ammo9 60`.
In the full game there are nine more weapons with rounds of their own: an AK-47 and a service rifle that fire while the button is held (army
bases), a revolver, a sawn-off shotgun, an all but silent crossbow whose bolts mostly lie there again, and a machete, a fire axe, a crowbar
and a sledgehammer. Police stations, barns, sheds, the fire station, watch posts and other places have them now and then
([docs/design/arms.md](docs/design/arms.md)); `FANG_ARMS=0` takes them away. In the console: `give ak`, `give ammo762 90`, `give crossbow`, `give bolts 12`.
With a gun in hand the **right mouse button** has two uses. **Held**, it aims over the shoulder. **Tapped** (let go within 0.2 s), it looks
down the gun's sights, and stays there without a button until the next press; running, another weapon, a window, water, a vehicle, a
wardrobe and death lower the sights too, and a reload lowers them while it lasts. In them one walks, and **C** still crouches. The hunting
rifle's **scope** magnifies 4, 6 or 8 times, chosen with the wheel. In the window it is `FANG_SIGHTS` (on; `0` turns it off).

**Advanced ballistics**, on in Hardcore Survival and off in Arcade, make bullets take time, drop, lose force and drift in the wind (three times as
much as real ones, since nobody is farther than about 100 m). Then a gun climbs with every shot, and one aims better through its sights than over the shoulder.
**Page Up** and **Page Down** set the sights to the next farther and nearer distance, which the screen shows beside the weapon. "Advanced Ballistics" in the
menu (Audio & HUD) or `FANG_BALLISTICS=0|1` turns them on or off in either mode.

**A gun that is aimed wanders**, with ballistics or without: a little down the sights, two and a half times as much over the shoulder, less crouched or in
Arcade, more walking or tired. **Shift** held while aiming and standing still holds the breath for up to four seconds, which costs stamina.

**Z** lies down, and gets up again; **C** gets up to a crouch and **Space** stands up (on a gamepad: hold **B**). Lying one is hard to see and to hear, a gun wanders
a quarter as much, and one crawls, slowly. There is no lying down against a wall, on a steep slope or in deep water; a click with anything that is no gun, a blow,
a ladder or a car gets one up. (`FANG_ARMS=0` takes all this back: then a gun wanders only with ballistics and only down the sights, and **Z** sets the sights'
distance.)

**Things break.** With a hatchet or a bat the left button goes through fences, hedges, sheds, street lamps, trees, rocks, parked cars, furniture, doors and, piece by piece, the walls and windows of buildings; bullets
go through walls and trees in time. What is broken leaves wood, nails or scrap, and is loud. A hole in a wall is a way in, for zombies too.
**Zombies want in.** A crowd round the house you are in spreads over its doors, windows and holes, those behind push, and what gives way calls the others there. If every way in is well barred they beat through wood in half a minute and plaster in a minute; brick stops all but brutes, concrete everybody.
They beat down garden fences too, and their beating brings others from nearby.
In arcade a horde or a night's pack that finds you indoors **lays siege**: they gather, try the doors, then storm the house up to three times, with a lull between to mend things in. Hold out and a supply crate comes down.
**A felled tree falls**, away from your blow, so get out of its way: it kills the zombies under it, costs you more than half your health, and goes through fences and the top of a wooden wall. The log stays where it comes
down. You and the zombies clamber over it slowly, cars do not get past, and it stops low shots. Its wood is in the log: chop it up length by length. A tall one often breaks where it strikes the ground or a roof.
On a house a tall tree breaks the wall under it and tears the roof open, down into the rooms, and then it rains in; a small house may come down under it, and a brick one hardly ever. What goes up on a roof opens it too.
**A house comes down** when enough of the outer walls of its ground floor are gone: about four pieces in ten. It groans and cracks first, for a few seconds: get out. Whoever is inside or close beside it is badly hurt or killed. The rubble can be walked on, holds what was in the
house and gives wood and scrap. Concrete buildings stand. In a new life the houses stand again, except near something you built.
**Trees and street lamps fly** when a car hits them at 32 km/h or more, and lie where they come to rest; a slower car pushes them over. The wire fence round an airfield can be run down or cut open as well. An aircraft flown into a house ploughs on through its walls, blows up inside, sets it alight and stays there as a black wreck. Blows, shots and crashes all take from the one condition of a car, which a bar shows while you drive a harmed one.
**Cars go through walls** if they are fast and heavy enough: a common car through wood from about 45 km/h, a truck from 30, brick only at full speed, concrete never. It costs the car: it crumples, then smokes and loses power, at last the engine dies and it burns, so get out (**F**);
what is left is a black shell. Stopping dead from more than some 50 km/h hurts you too.
**Some things go up.** Hold **G** to see where a grenade, a pipe bomb or a fire bottle will land, and let go to throw it (a tap throws at once); the wheel takes the next kind in the bag, the right button puts it back. A demolition charge is laid the same way, on a wall too, and a gas bottle set down: shoot it
when somebody stands beside it. A grenade opens a wooden wall but none of brick, a charge tears a wide hole into either, and four of them, two at each end, bring a house down. Grenades lie in barracks and police stations and on dead soldiers, charges in an airfield's store, gas bottles in kitchens and behind shops; a pipe bomb is
made at a table from scrap, tape and shells, and zombies run to it (not in Hardcore, where all of these are rarer). Petrol pumps go up when they are shot, and in Arcade a car does, five seconds after it catches fire. Whatever goes up is heard very far.
`FANG_REDUCE_FLASHES=1` takes the flash away and keeps the picture still.
**Fire spreads** (not in the battle royales). What a fire bottle, burning petrol, an explosion of gas or petrol, a burning car or a campfire a metre away sets alight burns on, and lights what is beside it: fences, hedges, trees, logs, sheds, your own cubes, crates and boards, and
houses, room by room and from one to the next, faster and farther with the wind. A wooden house is all in flames after two minutes, comes down after a little over three and goes on burning in its rubble; of a brick one only the inside burns. Smoke fills the rooms and chokes who stands upright
in it: sneak, or get out. **E** with a bottle or canteen of water puts out what burns before you, and rain puts out what is under the open sky. Zombies that burn carry the fire on, and others come to see what burns.

**Voxel Build Mode:** you can build with cubes in Survival Arcade (in Hardcore Survival only with `FANG_VOXEL_BUILD=1`; `FANG_VOXEL_BUILD=0` turns it off). Press **T** with wood or scrap in the bag: a frame shows where the next block goes. The left button places it, the right one takes one back, the
wheel changes between wooden blocks, stairs and metal blocks, and **T** ends it. Close a doorway with two, or make a tower with stairs. Zombies beat on what is in their way.
What you build stays: after you die, and when you start the game again (`fang-base.txt` beside the settings file; delete it for an untouched world).

**Making a house fast:** stand inside before a window, a hole in a wall or a shut door and press **T** (in arcade, where T is for the cubes, click a row of BUILD beside the open bag). That plans boards or a metal plate over the window, a patch over the hole, or
a beam behind the door, and costs nothing; T again takes the plan back. **E** brings the wood, nails, scrap and tape you have, and holding it hammers, which is heard. Holding E at a finished piece takes it down again. For a door's beam use **B** instead: held it builds, pressed it puts the
beam in place, and E lifts it. Where a door was beaten down, hold **B** in the doorway to board it up. What you make stays, as blocks do. It is worth it: zombies climb, very slowly, through a window that has no boards; **V** shoves one out again.
**A house of your own** (single player): press **T** in the open, or click Floor, Wall, Doorway, Window wall, Stairs or Roof beside the open bag. A see-through piece shows where it goes; the left button plans it, the wheel changes the piece, the right button drops a plan, and **T** ends planning. Then **E** brings the
materials and, held, builds: studs first, then planks, and a door in a doorway. **T** at a wall plans metal on it, at a window wall boards. **E** opens and shuts your door, **B** bars it from inside. Zombies walk in where it is open, and beat on the weakest place where it is not. To take a piece down, press **T**
away from it, as if to plan another, and then hold the right button on it. It burns as any wooden house does, but for walls with metal on them, and a blast opens it.
Look up while planning and a floor or roof goes on top of the walls, nearer the higher you look. Stairs need four tiles in a row, and bring the floor tile at their top with them: keep **E** held. Under a roof with walls all round you are indoors, and it stays dry. Mind the walls below: when nothing holds a floor up any more it comes down, and zombies who cannot reach you upstairs see to that.
**A camp:** the list beside the open bag (**I**) also has a storage crate, a rain barrel, a campfire, spikes, a workbench and a work light. Click one, then **E** brings what it takes and, held, builds it. **E** opens the crate, which keeps what you put in it even after you die, and drinks from the
barrel, which fills when it rains, or fills an empty bottle or canteen there. Hold **B** to take one down again. A fire is seen from afar at night, by zombies too.
"Blueprint Building" in the menu (Audio & HUD) or `FANG_BLUEPRINT_BUILD=0` turns building off.

**Other people** (on in the full game; `FANG_NPCS=0` turns them off): you are not the only one alive. Scavengers go from house to house, builders board one up and live in it, bandits go about in bands. Some greet you, some warn you and shoot
if you come nearer all the same, and bandits shoot on sight. They are players without a person behind them: they see and hear only so far, tire, bleed, run out of rounds, and zombies hunt them too. What one takes out of a house is gone, and a
dead one can be searched. In Survival Arcade somebody comes by when you have been alone for a few minutes, and a band comes looking for you now and then, from a quarter of an hour into a life, two at first and up to five after a week; the screen says from where. They are of four levels, from rookie to elite, and better ones turn up the more
nights you have lived through. In the console `npc bandit veteran 3`, `npc scavenger friendly`, `npc raid`, `npc list` and `npc clear` put them there and take them away ([docs/design/npcs.md](docs/design/npcs.md): how to tune them, how to try them
against each other, and how to let a model drive one).

A helicopter and an An-2 stand side by side on the apron of the airfield nearest the start, in survival and in flight; **F** takes the one
you stand beside, and the other stays where it was left. In survival that airfield is about 1 km north-east of the first start.
In the F1 console, `heli` or `plane` puts both back on the nearest apron and takes you to that one. **F** boards or exits on the ground.
The engine stands until you ask for power: hold **Shift**. A rotor needs 8 seconds before it lifts, the An-2 3.5 before it idles; left behind, they wind down, and whoever gets in again starts from there. **Shift** climbs, **Ctrl** descends, **WASD** moves, **Q/E** turn and **V** changes view.
The lift lever stays where it is let go: a tap moves it a little, holding moves it faster. Its notch in the middle (the lamp LEVEL) holds the height, and
the lever stops there on the way. To land, slow down and tap **Ctrl**: below 25 m the helicopter lets itself down gently and stops its drift, unless it
drops fast. Holding **F** in the air jumps out ([Flying](#flying-an-an-2-airfields-and-a-far-view)). **B** stops and hovers. The plane climbs at about 9 m/s with full power and the stick held back (S), one metre up for four forward. After a crash, **F** resets the aircraft.

With `FANG_SURVIVAL=1` (off by default, and then every frame is as before) the town becomes a single-player survival game:
search houses for food, water and weapons by day, and live through the pack that comes for you every night. The rules are ported
from ZombieGame and compared with its JavaScript. That is **Survival Arcade**; with `FANG_HARDCORE=1` beside it, or picked in the launcher, it is **Hardcore Survival**: slow and quiet, nobody is sent after
you by day or night, no supply crates, no brutes ([docs/design/modes.md](docs/design/modes.md)). `tools\survive.cmd` starts it on Windows; `tools/check-survival.sh` plays a whole
life by script with three compilers' builds and compares the text. Whoever is shot, clubbed or run over falls as a ragdoll
(`worldlib/src/ragdoll.rs`). Things lie in the houses where they would (on tables, desks, beds and floors, or
behind the doors of wardrobes, fridges and cupboards): `E` takes the thing looked at, or opens and shuts what is in front. Towns have a police station, a school, a fire station and a power station, and the country has bases,
prisons, laboratories, fire lookouts, water towers, a rare nuclear station and one sword memorial; towns have a square and a playground too; `FANG_CIVIC=1` shows them without the game, and
`tools/check-civic.sh` finds and builds each kind. Island mode (`worldgen/src/island.rs`, 10 km radius by default, with up to six small islands round it) surrounds the map
with bays, cliffs, beaches, lagoons and endless ocean, and gives it hills of up to 130 m (`worldgen/src/upland.rs`) and no desert (what would be desert is temperate country); `FANG_ISLAND_KM=k` resizes it, `FANG_ISLAND=0` brings back the endless continent and
`FANG_ISLAND=1` turns it on outside survival. `FANG_RIVERS` (with the mountains; `FANG_RIVERS=0` takes it back)
gives the island rolling land, lakes at their own height, rivers and bridges ([docs/design/rolling-land.md](docs/design/rolling-land.md)); `FANG_FLOW` lets them run, with rapids and small waterfalls ([docs/design/flow.md](docs/design/flow.md)). `FANG_ROADS`
(`FANG_ROADS=0` takes it back) joins its towns, airfields and landmarks by one network of curved highways, country roads, gravel roads and dirt tracks ([docs/design/roads.md](docs/design/roads.md)). `FANG_SEA`
(`FANG_SEA=0` takes it back) makes the sea deep and all water clear, with surf, swimming and boats ([docs/design/water.md](docs/design/water.md)). An island's summits
are white, and in its mountains stands a ski lodge one can walk into, with a cable car that has not run for years ([docs/design/mountains.md](docs/design/mountains.md)), and somewhere a bunker under a hut ([docs/design/bunker.md](docs/design/bunker.md)). With `FANG_CIVIC` it has a radio tower, a park before the sword
memorial, a port, a fishing village and a ferry, one of each ([docs/design/landmarks.md](docs/design/landmarks.md)). Design, keys and what is missing: [docs/design/survival.md](docs/design/survival.md).

### Gamepad

Windows only, for Xbox pads and others that work through XInput; it needs no setting and can be plugged in while the game runs.
A pad presses the keyboard's keys and moves the mouse, so every rule and replay stays as it is. Looking and flying are analog;
walking and steering a car are on or off, as with keys.

| Control | On foot (survival) | Bag open | Bicycle | Car | Plane, helicopter | Menu |
|---|---|---|---|---|---|---|
| Left stick | walk; press it to run | choose | pedal, brake, steer; press: hard | steer | fly | choose |
| Right stick | look | | look | look | press: view | |
| RT / LT | attack / LT held: aim, tapped: down the sights | - / LT held: half a stack | pedal / brake | drive / brake, reverse | power up / down | |
| RB / LB | next / previous weapon | drop / turn | RB: bell | | rudder right / left | next page / - |
| A | use | take or use | use (standing) | handbrake | wheel brakes | select |
| X | reload | take all |  | radio | flaps | |
| Y | get in | pick up, put down | get off | get out | get out | |
| B | sneak; held: lie down | close |  | | assist | back |
| Cross | hotbar 1 to 4 | choose | eat, drink 1 to 4 | eat, drink 1 to 4 | eat, drink 1 to 4 | choose |
| Back | bag | close | bag (standing) | | | |

Start opens the settings menu. After death A begins again. Outside survival A (or the left stick pressed) runs and Back switches to
the free camera, where RT and LT go up and down. `FANG_PAD=0` turns pads off. The prompts on the screen still name the keyboard's keys.

### Walk-in houses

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
climb, forward goes up and back goes down, and from the roof walk out at it to go down. Zombies climb after you ([docs/design/ladders.md](docs/design/ladders.md)).

## Example: 2D lights (`examples/radiance/`, about 700 lines)

A top-down room with walls, coloured lights and a patch of fog. You move a box around and switch
its lamp on and off. Light, soft shadows and colour mixing are solved for the whole 256 x 128 grid
every frame.

![2D lights](docs/radiance.gif)

The lighting method is reciprocal holographic radiance cascades, by Orion Reed:
[write-up and interactive demo](https://orionreed.github.io/radiance/reciprocal-hrc/),
[announcement](https://x.com/OrionReedOne/status/2134462440645808482). It builds on radiance
cascades (Alexander Sannikov) and holographic radiance cascades (Freeman, Sannikov and Margel).
`hrc.rs` is an independent implementation written from Reed's description and short PyTorch
listing. His listing gets the light by differentiating an energy with automatic differentiation;
Rattle has none, so this version runs the transposed merge by hand.

- **Checked against its own definition, not against Reed's code.** `check.rs` confirms on a random
  16 x 16 scene that the result equals the derivative of the energy (finite differences, agreement
  to 5e-7) and that light from p to q equals light from q to p. It has not been compared number for
  number with the original.
- **Direct light only.** Walls block and fog absorbs, but nothing bounces.
- **Speed.** About 14 ms a frame (about 70 frames/s headless) with the two families of lines on two
  threads; Rattle `-O3` and `rustc -O` are level, and the Rattle dev build takes about 22 ms.
- **Proved.** It is in `tools/prove.sh` with the other examples, threads included.
- **Same output everywhere.** Rattle dev, Rattle `-O3` and `rustc` give the same final frame on a
  scripted run through all three rooms, threads included.

Controls: arrows move, Space switches
the lamp, Enter the next room.

## rattlib: a small game library (`rattlib/`)

A library in raylib's spirit for programs written by agents, which cannot see the screen: every run can be played from a script of key
presses, repeats exactly, and says in text what is on the screen by name and what looks wrong. It draws in software or, with one changed
line, on Vulkan (`rattlib-vk/`). Small games use it: `examples/bricks/`, `roller/`, `skyhop/`, `snake/`, `invaders/`, `jumper/`, `gallery/` (a hovercraft against the clock) and `starlane/` (a 3D space trench shooter, also on Vulkan). To write one, read
[rattlib/README.md](rattlib/README.md); `bash tools/check-rattlib.sh` checks the library. A game on Vulkan is also a Windows program with sound: `bash tools/wsl.sh TARGET=rollervk tools/build-vk-win.sh` writes `build/rollervk.exe` (and `TARGET=starlanevk` writes `build/starlanevk.exe`).

## Proved gameplay rules (`examples/rules/`)

Everything above uses only Rattle's automatic memory-safety proof. This crate is the first to use
the language's contracts. It is the integer bookkeeping of the onslaught mode (hit points, kills,
experience and levels, the alive cap, spawning, the weapon for a level), written in native Rattle
(`.rt`) with stated guarantees that the compiler proves for every possible input:

- a `Run` always has 0 to 100 hit points, a level from 1 to 99, less experience than its level
  needs, no more zombies alive than the cap, and is over exactly when hit points are 0;
- every operation, and `step` over any event, never panics, terminates and returns a valid `Run`;
- no addition or subtraction can overflow; spawning makes exactly `min(budget, cap - alive)`;
  the weapon never gets worse as the level rises.

About 165 lines of code, 45 of contracts and 60 of hand-written proof (table facts and one loop
invariant); the rest is discharged automatically. A re-proof after an edit takes 2 to 8 seconds.
Planting an off-by-one on the cap, an underflow at zero, or a levelling loop that stops early is
refused at build time with a concrete counterexample. `bash tools/prove-rules.sh build` proves it;
`examples/rules/README.md` explains the files.

The costs: a `.rs` file cannot carry a contract, so proved code leaves the "also compiles with
`rustc`" subset, and the game does not call this crate yet. Floats are outside what the automatic
prover handles, so movement and physics are not candidates.

## The language subset, and why it was unnecessary

The engine and examples avoid closures, iterator adapters, user-defined traits and generics, `dyn`,
`Box`, string formatting, `unsafe`, and all float methods beyond `sqrt`, `abs`, `floor`, `min` and
`max`. Fang even carries its own `sin` and `cos`. That caution came from reading Rattle's sources
before a compiler existed.

It turned out not to be needed. `probes/` holds 26 small programs covering 116 everyday Rust
features: closures, iterator chains, traits and generics, trait objects, `format!` and `println!`,
the usual derives, `HashMap` and friends, slice helpers, float math, `?` and `let else`, `Rc<RefCell>`,
threads and channels. All 26 compile and run under Rattle, and 25 match `rustc` exactly. The one
difference is deliberate: integer overflow aborts in Rattle where `rustc -O` wraps. See
[probes/RESULTS.md](probes/RESULTS.md) for the table and for what was not tested (async, complex
macros, file and network I/O).

## Building and running

You need x86-64 Linux (WSL works) and Node.js. The Rattle scripts and the bridge's default command
assume a WSL distro named `rattle` with this repository at `D:\Rattlesnake`; adjust them for your
machine.

Rattle has no prebuilt compiler, so bootstrap it once, then build:

```sh
bash tools/bootstrap-rattle.sh     # clones and bootstraps the Rattle compiler; takes hours
bash tools/build.sh                # writes build/<example> for every example; add -O3 for a release build
bash tools/prove.sh                # verified build of everything with Bazel; writes build/<example>-proved
```

`build.sh` compiles Rattle's standard library from source alongside Fang, so it doesn't need Bazel.
It uses the bootstrap's final compiler if it exists and the stage-2 compiler otherwise.

Optional cross-check with `rustc`:

```sh
bash tools/build-rustc.sh          # writes build/<example>-rustc
```

Play in a browser:

```sh
cd bridge && npm install
node server.mjs -- wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids   # or build/world
# then open http://localhost:8787
```

Headless screenshot:

```sh
node bridge/snapshot.mjs --frames 120 --keys 0x10 --out shot.png -- <game command>
```

## Known gaps

- The proofs of the engine and the games cover memory safety only; the one crate with hand-written contracts
  (`examples/rules/`) is not used by the game yet.
- Asteroids: clearing a wave has never been observed in testing, collisions are sphere-only, and
  there is no sound.
- World: no level of detail beyond fog and the chunk ring (the Vulkan build has the distant-terrain pass for the ground and stand-in trees out to 24 km, houses out to 12 km and roads, runways and aprons as flat strips out to 6 and 12 km, and lakes with their lobes, though the ripple of their shores only comes with the chunks), relief is gentle, and roads draped on the terrain show faint
  streaks where they fight with the ground for depth.
- Without the Vulkan backend it is a CPU rasterizer streaming raw frames to a canvas. That will not compete with a GPU renderer;
  the interesting results are the build, generation and proof numbers.

## Is Rattle useful for games?

Not today, and not because of the language. It compiled ordinary Rust unchanged, matched `rustc`
for speed and proved everything but the GPU and sound code memory-safe with no annotations. What rules it out is where its
programs can run:

- **x86-64 Linux only.** No browsers, Windows, macOS, consoles or phones.
- **A GPU is reachable, with caveats.** An earlier version of this page said there was no route to
  a GPU. That was wrong: Rattle's C interface reaches the Vulkan loader (see the Vulkan backend
  above). But that code is outside the proofs, the window needed hand-written X11 bindings, and on WSL
  the GPU is only reachable through an experimental driver.
- **No ecosystem.** No package manager and no windowing, audio, input or physics libraries.
- **Everything here but `examples/rules/` also compiles with plain Rust**, which has all of this without the caveats, and safe Rust
  already gives nearly the same memory-safety guarantee.
- **Its real selling point is barely tested here.** Proving behaviour (chunk borders always meet, a
  generator is a pure function of its seed) needs hand-written contracts, which this project has only
  for one small crate of integer game rules.

Where it could matter: game servers and world generation, deterministic simulation, parsers of
untrusted input (packets, saves, mods), and offline tools. Rattle is a research preview and was
never pitched for games; this was an off-label test.

## How this was made

Written by Claude (Anthropic's AI model) with Claude Code. A lead session did the design and review
and delegated the engine, the examples, the bridge and the language probes to cheaper subagents.

## Licence

MIT. See [LICENSE](LICENSE). Code adapted from other projects: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
