Hey Claude, make a game engine using Anthropic's new Rattle programming language, make no mistakes

# FangEngine

![The title of the showcase film: FANG ENGINE in letters on a runway at dawn](docs/film-title.jpg)

Fang is a game engine written for [Rattle](https://github.com/anthropics/rattle), Anthropic's Rust-like language whose compiler can
prove a program safe. It is a set of small modules: a software renderer, a Vulkan and WebGPU renderer, a synthesiser for sounds, a network client and a
library for small games. On top of them stands a large game: a procedural island to walk, drive, sail, fly and survive on, alone or together.
It was built by AI agents, so everything in it can be run from a script and checked from text, without anybody looking at a screen.

**Nearly all of it is Rust source that the Rattle compiler also accepts, and the Windows and browser programs are built by
`rustc`, not by Rattle:** see [Is it Rattle or Rust?](#is-it-rattle-or-rust)

| | |
|---|---|
| ![An An-2 biplane over the island's snowy mountains](docs/film-plane.jpg) | ![The port, with its crane, in the evening](docs/film-port.jpg) |
| ![A motor boat and its wake off the beach](docs/film-boat.jpg) | ![Four survivors on a street](docs/film-people.jpg) |
| ![A town in the rain at night, with puddles and lit windows](docs/film-rain.jpg) | ![A house burns after an aeroplane flew into it](docs/film-crash.jpg) |
| ![A charge blows the roof off a farmhouse](docs/film-blast.jpg) | ![Survival as it is played: a zombie has hold of the player before a police station](docs/play-survival.jpg) |

No texture files, no recorded sounds (but for the [warehouse](#fangray-high-fidelity-path-tracing-in-fang-engine), which is all about textures). The last picture is a frame of the game as it is played. The others are stills from a film of
[scenes](docs/design/scenes.md) that the engine plays from text files and renders offline, with more detail and blur than in play.

- [The modules](#the-modules): the engine, the world on top of it, and how they are kept apart
- [Gameplay prototypes](#gameplay-prototypes): six kinds of game on the same engine and the same island
- [Fangray](#fangray-high-fidelity-path-tracing-in-fang-engine): high fidelity path tracing, with textured models
- [The game](#the-game), and its [guide](world/GUIDE.md) with every key and switch
- [Is it Rattle or Rust?](#is-it-rattle-or-rust) and [what is proved](#what-is-proved)
- [Building and running](#building-and-running)
- [Built by agents, checked without eyes](#built-by-agents-checked-without-eyes)

## The modules

Every module is a crate in a folder of its own, with no dependencies but the ones shown here. Nothing is downloaded: where a good open source library had
what was needed, the part was adapted into the source ([THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)).

```
 programs      worldvk   world   worldserver   |   small games in examples/
 the world     worldlib, on worldgen   survival   flightlib
 --------------------------------------------------------------------------
 the engine    rattlib-vk
               fangray
               rattlib   fangvk   fangsynth   fangecho   fangsound   fangnet
               fang
```

A module uses only what stands below it; the line in the middle is the one between the engine and the game.

### The engine

| Module | What it does | Uses |
|---|---|---|
| [`fang`](fang/src) | The core: vectors and matrices, meshes, skeletons and clips, cameras, a software rasterizer, a bitmap font, the gamepad's mapping, and the frame protocol that makes every run repeatable | nothing |
| [`fangvk`](fangvk/README.md) | The GPU: a Vulkan 1.0 renderer with hand-written bindings, windows on Windows and Linux, compute shaders, shadows, clouds, water, and the same renderer over WebGPU in a browser | `fang` |
| [`fangray`](fangray/README.md) | One room as light makes it: textured, physically based models, and light followed on the card's ray cores. Windows, and a card that has them; [`examples/warehouse`](examples/warehouse/README.md) | `fang` `fangvk` |
| [`fangsynth`](docs/design/audio.md) | Sounds that follow the game, made from short text files ([`sounds/`](sounds)) and mixed in stereo. It touches no device | `fang` |
| [`fangecho`](fangecho/README.md) | What walls do to a sound, found by rays: echoes, how long a room rings, and the way a sound takes through a doorway or round a corner | `fang` |
| [`fangsound`](fangsound/src/lib.rs) | The sound device, on Windows and in a browser. On Linux it is silent | nothing |
| [`fangnet`](fangnet/src/lib.rs) | A WebSocket client that a frame loop can use without ever waiting: Windows, browser and Linux | nothing |
| [`rattlib`](rattlib/README.md) | A small game library in raylib's spirit for programs that cannot see the screen: draw by name, play from a script, read as text what is on the screen and what looks wrong | `fang` |
| [`rattlib-vk`](rattlib-vk/src/lib.rs) | Plays a rattlib program on Vulkan, in a window with sound, by changing one line of it | `fang` `fangvk` `fangsound` `rattlib` |

**The engine never uses anything of the game.** `tools/check-engine.sh` builds the engine and all of `examples/` from a copy that has no
`world/` in it, and fails if one of them asks for it.

### The world

The game's crates are in [`world/`](world/README.md), which also lists the programs and checks:

| Module | What it does | Uses |
|---|---|---|
| `worldgen` | The world from its seed, as numbers: terrain, islands, rivers, roads, towns, house plans, furniture, weather. No drawing | nothing |
| `survival` | The rules of survival: items, needs, weapons, zombies, loot, fire, collapse, other people. Plain values in and out, no world and no clock | `fang` `gamerules_rs` |
| [`flightlib`](world/flightlib/README.md) | An An-2 and a helicopter: their meshes and flight models | `fang` |
| `worldlib` | The game without a renderer: chunks and their geometry, figures, vehicles, the state and its controls | all of the above, and `fang` |
| `worldvk` | The game on Vulkan: the one to play | `worldlib` and the engine |
| `world` | The same world in the software renderer | `worldlib`, `fang` |
| [`worldserver`](world/worldserver/README.md) | The multiplayer server, with `wire`, `gate`, `areas`, `minds` and `gamerules`: plain Rattle, proved | `worldlib`, for the ground, the step on foot and the vehicles |

**`worldlib` is in layers.** It is by far the largest crate, some 250 files, and each of them belongs to one of six layers. A file may use its own layer
and those below it, never one above:

| Layer | What is in it |
|---|---|
| `game` | what puts it all together: the keys, the console, edit mode, scenes, modes such as battle royale |
| `survival` | the survival game's hold on the world: zombies, other people, loot, building, breaking, fire |
| `vehicles` | what one drives, rides, sails, flies and falls from |
| `figure` | a person's body: how it stands, moves, dresses and falls |
| `world` | what the seed has: ground, plants, roads, towns, buildings and their rooms |
| `base` | shapes, colours, numbers and models that know of no world |

[`world/worldlib/layers.txt`](world/worldlib/layers.txt) says which file is where, and `node tools/check-layers.mjs` fails on a new link that goes up.

**Not there yet.** The aim is that a part like the vehicles can be used without the survival game, and later an editor on top of such parts.
**[What stands alone, what needs Vulkan, and what can become a plugin](docs/design/plugins.md)** says how far each part is.

- About twenty links in `worldlib` still go up. They are listed in `layers.txt`, each with its reason, and there should only ever be fewer.
- The layers are kept apart by that check, not by crates: no program drives, sails and flies without the rest yet.
- `fangvk` still holds some passes and shaders that only this game needs: its far terrain, streets, trees and night.
- What can be edited today is a world, from inside the game ([docs/design/edits.md](docs/design/edits.md)).

### Small programs on the engine

- **On rattlib** (`examples/`): `bricks`, `snake`, `invaders`, `jumper`, `skyhop`, `roller`, `gallery` (a hovercraft against the clock) and
  `starlane` (a 3D space shooter). `roller` and `starlane` also run on Vulkan.
- **On `fang` alone:** `asteroids` in 3D, `demo`, and [`radiance`](examples/radiance/README.md): 2D light and soft shadows by radiance cascades.

![2D lights, solved for the whole picture every frame](docs/radiance.gif)

### A planet, in a repository of its own

[**FangPlanet**](https://github.com/Amir-BK/FangPlanet) is a ball of 6 km radius, made from one number while you fly round it, from orbit down to between the blades of grass, with a ship you can walk about in, a gas giant to
dive into and a second moon to land on. It draws with `fangvk` through shaders of its own, takes its trees, weather, rivers' method and figure from FangWorld, and builds by itself.

[![The ship between the gas giant and the planet](docs/fangplanet.jpg)](https://github.com/Amir-BK/FangPlanet)

## Gameplay prototypes

An engine is only shown to be one by the games it can carry, so there are several, each a proof of concept: a shooter from the shoulder, a flying game, a tactics game seen from above. They share
the island, the people, the zombies, the vehicles, the weapons and the fire; what is new in each is mostly its rules, its camera and its screen. None is a finished game.

https://github.com/user-attachments/assets/84f8b3fe-f89c-4e6d-9193-cf52b8f17de0

*Five of them in 1:45, with sound. The titles and some of the scenes are staged with the engine's own [scene files](docs/design/scenes.md).*

**[Play them in the browser](https://amir-bk.github.io/FangEngine/)** (it needs WebGPU), or start `tools\play.cmd` on Windows and choose one in the launcher.

| | |
|---|---|
| ![A parachute over a small island with one town](docs/play-royale.jpg) | ![Four fighters at the gate of a base, with their cards and buttons](docs/play-squad.jpg) |
| **Battle Royale**: twenty jump from a biplane, a circle closes, one is left. The others are bots who loot, take cover and hunt each other. **Zombie Royale** is the same among the dead. | **Squad**: turn-based tactics after Jagged Alliance. Equip four hired hands, then take a walled base: points for each step and shot, cover that counts, interrupts, and roofs that come off where you look in. |
| ![A helicopter on its way to a town, with its instruments](docs/play-airlift.jpg) | ![A horde between burning houses](docs/play-onslaught.jpg) |
| **Airlift**: carry supplies between walled colonies by helicopter, with a hook on a line, a flight model that forgives little, and swarms that follow the noise you make. | **Onslaught**: a survivor-like. The gun fires by itself, each level gives a choice of three cards, and the horde beats down doors, walls and whole houses to get at you. |
| ![A zombie has hold of the player before a police station](docs/play-survival.jpg) | ![A house burns after an aeroplane flew into it](docs/film-crash.jpg) |
| **Survival**, Arcade or Hardcore: search houses by day, hold out by night, with a grid inventory, ballistics, building, and strangers who may be friends. Also **online**, on one shared server. | **Flight, Sandbox and Test Map**: every vehicle, item and tool of destruction laid out to be tried, and a console to call up the rest. |

They have to run evenly, not only fast, so [`tools/bench.sh`](tools/bench.sh) lets each play by itself and looks at every frame. At 2560x1440 on an RTX 5080, without vertical sync, 15 seconds each:

| | Usual frame | Slowest of a hundred | Usual step from one frame to the next |
|---|---|---|---|
| Battle Royale | 9.5 ms (105 a second) | 14.9 ms | 0.8 ms |
| Airlift | 9.0 ms (111 a second) | 18.5 ms | 1.4 ms |
| Squad | 10.4 ms (96 a second) | 13.5 ms | 1.3 ms |
| Onslaught, 4 minutes in | 13.7 ms (73 a second) | 17.3 ms | 0.8 ms |

Smaller ones, from bricks to a 3D space shooter, are [further up](#small-programs-on-the-engine); how the modes are told apart in the code is in [docs/design/modes.md](docs/design/modes.md).

## Fangray: High fidelity path tracing in Fang Engine

![A warehouse with sun through its windows and dust in the air: racks with goods, a forklift, crates, a wet floor sign](docs/ray-hall.jpg)

The island is drawn without a single texture, because everything on it comes from code. That is a choice and not a limit. [`fangray`](fangray/README.md) is a second renderer, for
small places seen from near: textured, physically based materials, and all light followed by rays on the graphics card. The sun comes through the windows, bounces off the floor,
shines in the shrink film and hangs in the dust. None of it is baked, so the time of day changes at a key.

| | |
|---|---|
| ![A red forklift with a pallet in low evening sun, before racks of goods](docs/ray-forklift.jpg) | ![A packing bench with gloves, papers and a cable reel; a ladder and a stack of tyres behind it](docs/ray-bench.jpg) |

The [warehouse](examples/warehouse/README.md) has 15 million triangles, and one can walk about in it: 45 to 65 frames a second on an RTX 5080, drawn at 1738 x 977. These pictures are the
same program standing still for some seconds, while it adds up frames. It needs Windows and a card with ray cores. `rustc` builds it; it has not been tried with Rattle, and
nothing in it is proved.

**The models and textures are not in this repository.** The 52 models are NVIDIA's [SimReady assets](https://huggingface.co/datasets/nvidia/simready-assets)
([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), in the glTF edition by [Horrd](https://horrd.com/nvidia/), with their textures compressed here; the concrete, bricks and steel sheet are from
[ambientCG](https://ambientcg.com) (CC0). The [warehouse's README](examples/warehouse/README.md) says how to fetch and convert them.

### Graphics and proofs

Rattle can prove our own code. It cannot see into a graphics driver, the card or a shader, so whatever calls a driver rests on written promises about each call, which are trusted
and not proved. What can be proved is the code before that: that it only ever asks the driver for things that exist and fit.

| How it draws | Where | State |
|---|---|---|
| On the processor, no graphics API | `fang` | Memory safety proved |
| Vulkan | `fangvk`, `fangray` | Not proved. Vulkan checks very little itself: what is freed when, and what waits for what, is left to the program, so there is the most to prove |
| WebGPU | the browser build | Not proved. The browser checks each call, so a wrong one is an error and not a crash |
| OpenGL | not used here | [Rattlebox](https://github.com/matteo101man/Rattlebox), an engine in Rattle after Bevy's design, proves the checker that every drawing command passes, and lists the OpenGL and window calls it trusts |

To do:

- [ ] One proved checker, in plain Rattle, that every scene passes before it reaches the card, whether it came from a file or from code: each corner, material, texture and model it names is there
- [ ] Refuse a texture that claims more smaller copies of itself than its size allows
- [ ] Later, Vulkan's own rules: nothing is freed while the card uses it, and work waits for what it needs

## The game

`tools\play.cmd` (on Linux `bash tools/play.sh`) opens `worldvk` with a launcher for its modes:

- **Survival**, as fast **Arcade** with hordes, or slow **Hardcore**: search houses by day and hold out by night, with a grid inventory, guns and their parts,
  ballistics, building, a map, and other people who are scavengers, builders or bandits.
- **Battle Royale** and **Zombie Royale** against bots, by parachute on to a small island.
- **Online:** players from Windows and from browsers on one server, with shared doors, loot, vehicles and zombies. It has no real fights yet
  ([docs/design/multiplayer.md](docs/design/multiplayer.md)).
- **Onslaught**, a survivor-like: a gun that fires by itself, three cards at each new level, grenades, fire bottles and air strikes, and a horde that beats
  down doors, walls and whole houses ([docs/design/onslaught.md](docs/design/onslaught.md)).
- **Airlift**: fly supplies between walled colonies with a helicopter, a hook on a line and little fuel, over towns full of zombies that follow noise
  ([docs/design/airlift.md](docs/design/airlift.md)).
- **Squad**: four hired hands against a walled base in turns, seen from above, with action points, cover and aimed shots, to bring a captive out
  ([docs/design/squad.md](docs/design/squad.md)).
- **Flight**, a **Sandbox** and a **Test Map** with every vehicle and item laid out.

They share one world, made from a seed:

- **An island** with mountains, rivers, lakes, a sea to swim and sail in, towns with streets grown as curves, one or two of them
  [large](docs/design/cities.md) with blocks of flats and towers, [churches](docs/design/church.md) one can climb, and a port, a ski lodge and a bunker to find.
  Outside survival it is an endless continent.
- **Buildings one can walk into**, furnished, and left to the weather for years.
- **Things to drive:** ten kinds of car and truck, bicycles, boats, a ferry, an An-2 with a flight model that stalls, a helicopter, and a parachute at every seat of the aircraft.
- **Things that break:** trees fall where they are cut, cars go through walls, houses burn and come down.
- **Weather and time:** rain and puddles, snow, storms, volumetric clouds, dusk, and nights with lit windows.
- **A long view:** real buildings to 3 km, and terrain and forests to the horizon.

**[The guide](world/GUIDE.md)** has the keys, the switches, and how each part works. The designs are in [docs/design](docs/design).

## Is it Rattle or Rust?

Both. Rattle has two dialects, and this repository is almost entirely in the one that is also Rust:

- **The Rust dialect (`.rs` files): over 700 files, all of the engine and the games.** This is ordinary Rust, kept to
  what both compilers take. Rattle can prove such a file memory-safe, but the file cannot hold a contract.
- **Plain Rattle (`.rt` files, with proofs in `.antt` files): the [multiplayer server](world/worldserver/README.md) and
  [`examples/rules/`](examples/rules/README.md).** This is the language with contracts and proofs of behaviour, and `rustc` cannot build it.
  The server walks its players by the game's own `.rs` code.

What you run depends on the compiler that built it:

| Program | Built by | Proof |
|---|---|---|
| Linux, `tools/prove.sh` | Rattle | Memory safety: the engine, the libraries and the programs that script lists |
| Linux, `tools/build-server.sh` | Rattle | The multiplayer server: memory safety, and what its crates promise |
| Linux, `tools/build.sh` and `tools/build-vk.sh` | Rattle | None checked in these builds |
| Linux, `tools/build-rustc.sh` and `tools/build-vk-rustc.sh` | `rustc` | None |
| **Windows**, `tools/build-vk-win.sh` (what `tools\play.cmd` starts) | **`rustc`** | **None** |
| **Browser**, `tools/build-web.sh` | **`rustc`** | **None** |

- **Why Windows and the browser are `rustc`.** The official Rattle compiler only targets x86-64 Linux. A proof is about the program that Rattle
  builds, so it does not carry over to these programs, though most of the source is the same.
- **Not accepted by Rattle as they are:** the few files that speak to Windows (`window_win.rs`, `win32.rs` and `pad_win.rs` in `fangvk`, `winmm.rs`
  in `fangsound`, `winhttp.rs` in `fangnet`). On Linux they are left out, and so are those that speak to a browser's page, so Rattle never sees either.

## What is proved

- **Memory safety, with no annotations from us:** `fang`, `fangsynth`, `rattlib`, the world's libraries, and the games and examples that open no window. No
  out-of-bounds writes, no use after free. Such a program may still panic (a bad index or an integer overflow stops it) or draw the wrong picture.
- **Behaviour, by contracts:** the server's crates. For every possible input, what is written to the network or a save is what is read back, no bytes can crash the
  reader, and moving things about in a bag neither loses nor doubles one. [Its README](world/worldserver/README.md) says what each crate promises, and what is not proved.
  `examples/rules/` was the first try: the bookkeeping of a horde mode.
- **Never proved:** the Vulkan backend, `fangray`, the sound output, the network client, `rattlib-vk`, every program that opens a window with them, and the
  development tools that `tools/prove.sh` does not list. It proves a check program only when that is named: `prove.sh survivalcheck`.

**Is Rattle useful for games?** Not for the part a player runs, and not because of the language. It compiled our Rust unchanged, matched `rustc`
for speed, and gives the same frames on scripted runs. But its programs run on x86-64 Linux only, and it has no package manager and no libraries for windows, sound or
input. Where it did fit is the server: a Linux program that reads bytes from strangers and must not lose anybody's things. Rattle is a
research preview and was never pitched for games; this is an off-label test. [probes/RESULTS.md](probes/RESULTS.md) shows
which everyday Rust features it takes.

## Building and running

You need x86-64 Linux (WSL works) and Node.js. The scripts assume a WSL distro named `rattle`; from Git Bash on Windows, `tools/wsl.sh` runs a Linux script in it.
[tools-index.md](tools-index.md) lists every tool.

**The game**, with `rustc`:

```sh
bash tools/wsl.sh tools/build-vk-win.sh     # Windows: build/worldvk.exe; tools\play.cmd opens the launcher, tools\survive.cmd goes straight into survival
bash tools/wsl.sh tools/build-web.sh        # browser with WebGPU: then tools\web.cmd serves it to this machine
bash tools/build-vk-rustc.sh                # Linux: build/worldvk-rustc (needs libvulkan and libxcb)
```

**With Rattle.** It has no prebuilt compiler, so bootstrap it once, then build:

```sh
bash tools/bootstrap-rattle.sh     # clones and bootstraps the Rattle compiler; takes hours
bash tools/build.sh                # the engine and its programs, to build/NAME; add -O3 for a release build
bash tools/build-vk.sh -O3         # the Vulkan game; bash tools/play.sh opens its launcher
bash tools/prove.sh                # verified builds of the engine, the libraries and the games with Bazel, to build/NAME-proved
bash tools/build-server.sh         # proves and builds the multiplayer server
```

**Without a GPU.** The software programs draw on the CPU and speak to a host over stdin and stdout: one input record in, one frame out. A small Node program
shows them in a browser, or takes pictures of them ([bridge/README.md](bridge/README.md)):

```sh
cd bridge && npm install
node server.mjs -- GAME                     # then open http://localhost:8787
node snapshot.mjs --frames 120 --keys 0x10 --out shot.png -- GAME
```

`GAME` is the command that starts the program: `../build/asteroids` on Linux, and from Windows `wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids`, with your
own path.

**A game of your own** starts with [rattlib/README.md](rattlib/README.md), which is meant to be read alone.

## Built by agents, checked without eyes

The project is also a test of how agents build software together.

- **Every run can be a script.** Offscreen, a game never reads a clock: a list of key presses always gives
  the same frames, so an agent can replay any moment and compare.
- **Checks instead of looking.** Take-offs and landings, walks through houses, scripted players on a bad line, faces that would
  flicker, popping at the edge of the view: each has a shell script that answers in text. `tools/check-all.sh` runs the standard set in about
  twenty minutes, once a day; `--branch` is the three-minute part.
- **Sessions that can be played again.** A session in the window is recorded as a tape and replays exactly. F8 files a report
  with that tape; `tools/report.sh` then replays it, searches the commits for the one that broke it, shortens it to what
  matters, and makes a clip of before and after ([docs/design/feedback.md](docs/design/feedback.md)).
- **Films from text.** A scene file says who is where, what they do and how a camera films it; `tools/film.sh` makes the film
  ([docs/design/scenes.md](docs/design/scenes.md)).
- **Agents in parallel.** Each agent works in its own checkout with its own build folder, nothing
  opens a visible window, and shared resources queue behind locks ([AGENTS.md](AGENTS.md)).

## How this was made

Written by Claude (Anthropic's AI model) with Claude Code. Lead sessions did the design and review
and delegated slices of the work to other agents.

- Much of the world began as a port from ZombieGame, a private JavaScript and three.js game by the same author, used here with permission. Ported parts are
  checked against the original value by value ([the guide](world/GUIDE.md) says which).
- Skeleton and animations: Universal Animation Library (Standard) by [Quaternius](https://quaternius.com), CC0 1.0.
- The 2D lights follow Orion Reed's reciprocal holographic radiance cascades ([credits](examples/radiance/README.md)).
- Prior art on Vulkan from Rattle: [RattleSnake](https://github.com/SamG-Coder/RattleSnake), by way of a forked compiler, and
  [rattle-vulkan](https://github.com/Raikzer/rattle-vulkan), by the official C interface. No code from either is used here.

## Licence

MIT. See [LICENSE](LICENSE). Code adapted from other projects: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
