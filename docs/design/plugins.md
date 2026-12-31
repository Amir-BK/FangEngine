# What stands alone, what needs Vulkan, and what can become a plugin

Status on 27 December 2026. The owner wants parts of the game to be usable in other games. This page says how far each part is; whoever takes a part out
or ties one down changes its row here. It goes on from the layers of `worldlib` (`world/worldlib/layers.txt`).

**In short**

- The engine never uses the game (`tools/check-engine.sh`). Inside the game only programs use Vulkan, never the libraries.
- Ready to be used elsewhere: `fang`, `rattlib`, `fangsynth`, `fangecho`, `flightlib` and `worldgen`. `fangecho` still lacks a manifest. None is published.
- Next to be taken out of the game: cars, then boats and bicycles.
- The look of the island (its streets, trees, water, weather and night) is written into the Vulkan renderer and is the hardest to separate.

## Who needs the Vulkan renderer

`fangvk` is the renderer for the graphics card: Vulkan on Windows and Linux, WebGPU in the browser, from the same source. `fang` has a software renderer that needs nothing.

| | Crates |
|---|---|
| **No renderer at all** | `worldgen` `gamerules_rs` `fangnet` `fangsound`, and the multiplayer server's `wire` `gate` `areas` `minds` `gamerules` |
| **`fang` only:** numbers, triangles, text. Whoever uses them chooses the renderer | `rattlib` `fangsynth` `fangecho` `flightlib` `survival` `worldlib`, and `netplay` (with `fangnet`) |
| **`fangvk`** | `rattlib-vk`, `fangray` (which brings its own device, with ray cores) with the example `warehouse`, `worldvk` (the game one plays), and the examples `picturesvk` `rollervk` `starlanevk` |

So all that the game *is* exists without Vulkan: `worldlib` makes the triangles of houses, cars and people, and the program `world` draws them in software. What
exists on the graphics card only is the richer look: shadows, patterns on materials, clouds, water, weather, night, the far view.

Two things tie the two together without an import, so the layer check does not see them. Change both sides at once:

- the numbers of the materials: `worldlib/src/mats.rs` and `fangvk/shaders/look.frag`
- the swell of the sea: `worldlib/src/waves.rs` and `fangvk/shaders/waves.glsl`

### Inside `fangvk`

| For any game | Written for this island |
|---|---|
| windows, keyboard, mouse and gamepad; device, swapchain, WebGPU | the far terrain (`far.frag`) and its distant roads (`road.frag`) |
| meshes, moving triangles, crowds of one mesh, textures, sprites, text | streets (`street.glsl`), rooms and their daylight (`rooms.glsl`, `roomlight.glsl`) |
| compute shaders and drawing from their buffers | trees and ground cover (`grove`, `tree`, `plant`, `meadow`) |
| shadows, shade in corners, glow, lens blur | dressed people (`people`), birds |
| clouds, dust, smoke and flames | sea and water (`water`, `surf`, `waves`); weather and night, which know the materials above |

The right column has to become passes that a game adds from outside. `fangvk` has no way to do that yet, but for compute shaders.

## What a plugin is

A crate that another game can add without taking ours:

1. It uses the engine and other plugins only, never `worldlib` or `survival`.
2. What it needs of a world it asks through a small trait, as `flightlib` does: `Ground` gives a height and a surface, and `FlatGround` is one to start with.
3. It has a README that can be read alone, which begins with a small program and what that prints, and one or more programs in its own `bins/` (they go into the
   package) that use it without the rest of the repository.
4. It proves memory-safe.

`tools/check-plugins.sh` checks 1, 3 and, with `--bell`, 4.

The game uses the same crate. A plugin is not a copy.

**A package on [rattlebell](https://rattlebell.com) is stricter:** it may call no function of another language. That leaves out `fangvk`, `fangsound`, `fangnet` and whatever uses
them. They can be used from this repository.

## How far each part is

"Accepted" means that `bell check` (rattle-foundation 0.1.0-preview.3) proved it as a package on 27 December 2026.

| Part | Where | Needs Vulkan | State | What is missing |
|---|---|---|---|---|
| Core, software renderer | `fang` | no | accepted, packed, not published | |
| Small-game library | `rattlib` | no; a window needs `rattlib-vk` | accepted, packed, not published | |
| Synthesiser | `fangsynth` | no | accepted with its program, not published | |
| Walls and sound | `fangecho` | no | new on 28 December 2026, knows `fang` only; README and `examples/echocheck` are there | not tried as a package, a manifest |
| Aircraft | `flightlib` | no | accepted with its program, not published | the names of these three are general ones, and a published name stays: decide before |
| World from a seed | `worldgen` | no | accepted with its program, not published | The streets of the grid towns are a layout of our own since 30 December 2026; before, they followed Cataclysm: DDA (CC BY-SA 3.0). Its interface is `land.rs`, in metres; the game itself does not go through it, so change it when the game's world gets a new switch (`Land::island`) |
| Cars | `worldlib`: `cars` `cardrive` `crashing` `drivetrain` `carmodel` `carbody` `cardents` | no | tied | they ask `World` for ground and obstacles, and `survival` for harm |
| Boats, bicycles | `worldlib`: `boats` `bikes` and their models | no | tied | the same, and the figure that sits on them |
| Seats, a shared fleet | `worldlib`: `ride` `fleet` | no | tied | figure, world and network at once; after the vehicles themselves |
| People and their motion | `worldlib`: the layer `figure` | no | tied | the figure knows every way to sit, ride and fall (6 links up); it must be handed a pose |
| Survival's rules | `survival` | no | a crate of its own, not tried | it is this game's rules: no plugin is planned |
| Buildings and rooms | `worldlib`: most of the layer `world` | no | tied | 100 modules that use each other in circles; not soon |
| Sky, weather, night, trees, streets, water | `fangvk`'s shaders, `worldvk`, `worldlib`, `worldgen` | **yes** | tied | a way to add a pass from outside |
| Textured models, light by rays | `fangray` | **yes**, 1.2 with ray cores | new on 31 December 2026; `fangray::model` needs `fang` only | cannot be a package; not tried with Rattle |
| Window, sound device, network | `fangvk` `fangsound` `fangnet` | is it, or beside it | engine modules, usable from the repository | cannot be packages |

About twenty links in `worldlib` still go up from one layer to a higher one; `layers.txt` lists them with what would undo each.

## Order

1. **The three that stand alone** (`flightlib`, `fangsynth`, `worldgen`): prepared, to be published by the owner after `fang`.
2. **Cars:** the pilot for taking something out of `worldlib`. Done when a small program drives a car over ground of its own, and the game's
   driving steps and pictures are the same bits as before.
3. **Boats and bicycles** the same way.
4. **People**, then **the passes of `fangvk`**.
