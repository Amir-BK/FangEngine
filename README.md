Hey Claude, make a game engine using Anthropic's new Rattle programming language, make no mistakes

# FangEngine

Fang is a minimal software 3D engine, a small three.js-style toolkit, written for
[Rattle](https://github.com/anthropics/rattle), Anthropic's Rust-like, dependently-typed language.
It comes with two examples, a 3D asteroids game and a demo scene, and a bridge that lets you play
them in a browser.

![Title screen](docs/title.png)
![Gameplay](docs/gameplay.png)

## Status: no mistakes (so far)

**Fang and both examples compile with the Rattle compiler and run.** The first Rattle build needed
no source changes.

- Built with `rattle build --unproved` using the stage-2 compiler from Rattle's bootstrap, at commit
  `3237c14` of the Rattle repository. The final stage-5 compiler was still building at the time.
- The code was first developed against ordinary `rustc`, in a conservative subset of Rattle's Rust
  dialect (plain `.rs` files). Over a 9,000-frame scripted run of asteroids, the Rattle and `rustc`
  builds produce byte-identical frames at every one of the 36 frames sampled (every 250th).
- Speed, headless at 640x360 on a Ryzen 9 9950X3D under WSL: about 550 frames/s for Rattle's default
  dev build, about 630 with `-O3`, and about 640 for `rustc -O`. Compiling Rattle's standard
  library, Fang and one example takes about 4.5 seconds.
- **Nothing is formally verified.** `--unproved` skips every proof, and Rattle makes no guarantees
  for such builds. Proving anything about Fang would be the interesting next step.

## How it works

Rattle only targets x86-64 Linux with no libc, so there is no GPU, no window and no WebAssembly.
Fang therefore rasterizes on the CPU and talks to a host over stdin/stdout:

```
browser canvas  <--WebSocket-->  Node bridge  <--stdin/stdout-->  game (Linux executable)
```

The protocol ("FANG v1") is lockstep. The game writes an 8-byte header (`FANG`, width and height as
little-endian u16). Then for every 4 bytes of input it receives (key bitmask, frame time in
milliseconds, two spare bytes) it writes back one RGBA frame. The game never reads a clock, so a run
is fully determined by its input, which makes headless screenshots and soak tests trivial.

## The engine (`fang/`, about 1,700 lines)

A library crate with no dependencies beyond Rattle's `core` and `std`.

| Module | Contents |
|---|---|
| `math` | `Vec3`, `Quat`, column-major `Mat4`, and its own `sin`/`cos`/`tan`/`atan2` (Rattle's floats have no plain trig methods) |
| `mesh` | Indexed triangle meshes; generators for a cube, icosphere, lumpy rock and ship |
| `render` | Z-buffered, flat-shaded triangle rasterizer with backface culling, near-plane clipping, frustum rejection and distance fog; depth-tested 3D lines and points |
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

## The language subset

To maximise the odds of compiling under Rattle unchanged, the code avoids closures, iterator
adapters, user-defined traits and generics, `dyn`, `Box`, string formatting, `unsafe`, and every
float method beyond `sqrt`, `abs`, `floor`, `min` and `max`. It is index loops and plain structs
throughout.

## Building and running

You need x86-64 Linux (WSL works) and Node.js. The Rattle scripts and the bridge's default command
assume a WSL distro named `rattle` with this repository at `D:\Rattlesnake`; adjust them for your
machine.

Rattle has no prebuilt compiler, so bootstrap it once, then build:

```sh
bash tools/bootstrap-rattle.sh     # clones and bootstraps the Rattle compiler; takes hours
bash tools/build.sh                # writes build/asteroids and build/demo; add -O3 for a release build
```

`build.sh` compiles Rattle's standard library from source alongside Fang, so it doesn't need Bazel.
It uses the bootstrap's final compiler if it exists and the stage-2 compiler otherwise.

Optional cross-check with `rustc`:

```sh
bash tools/build-rustc.sh          # writes build/asteroids-rustc and build/demo-rustc
```

Play in a browser:

```sh
cd bridge && npm install
node server.mjs -- wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids
# then open http://localhost:8787
```

Headless screenshot:

```sh
node bridge/snapshot.mjs --frames 120 --keys 0x10 --out shot.png -- <game command>
```

## Known gaps

- No proofs: the code has no contracts and is built with `--unproved`.
- Built with the bootstrap's stage-2 compiler, not yet with the final one.
- The avoided language features (closures, iterators, traits and so on) were never tried, so the
  subset is probably stricter than Rattle requires.
- Clearing a wave has never been observed in testing. Death, game over and restart were exercised
  only in temporary test scenarios.
- Collisions are sphere-only, bullets are one pixel wide, and there is no sound.

## How this was made

Written by Claude (Anthropic's AI model) in a single Claude Code session. The first line of this
file is the spirit of the request, not its exact wording. A lead session did the design and review and delegated the engine, the
game and the bridge to cheaper subagents.
