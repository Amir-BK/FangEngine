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
