# Water to swim in, a shore with surf, and boats

The owner, 2026-12-23: swimmable, "realistically stylized" water, shorelines, swimming animations and boats; `D:\LonelyIsland` (a fork of
Swash, https://github.com/Zicore/swash, MIT) as a starting point for the shore. **Status: being built** on the branch `water`; the table at the end says how far.

**The switch** is `FANG_SEA=1`, like `FANG_RIVERS`: the scripts set it for Survival and Airlift, the program does not, and an old tape or report plays
as it was recorded. Whatever changes the ground, movement or any state goes behind it (`World::sea`, `Seed::sea`).

## What we do not do

- **No port of Swash's solver.** It simulates the water of one square of 512 m at most in compute shaders and reads the scene back for refraction. We have 18 km of
  island, a browser build and pictures that must replay. We take what it knows (how light fades in water, how foam thins into lace, how a sheet of water runs up
  the sand and drains, how glitter spreads with the slopes too small to see) and drive it with the distance to the shore, which every water vertex has already.
- **No view from under the water.** One swims at the surface; the camera stays above it. Diving is a later slice.
- **Nothing passes under a bridge** (the ground has one height at a point), so boats are for the sea and the lakes.

## What was there

- The sea was 35 units (1 m) deep at most, and a wall 550 units (16 m) from the shore turned everybody back (`island::DEEP_STOP`). The lakes of the rolling land are 47 to
  339 units deep already. The figure is 60 tall and never went deeper than 25 units: it glided along, upright.
- The water is drawn in the chunk's own mesh, opaque, and paints its bed itself, so nothing in it can be seen: legs, a hull, stones.

## The ground under the sea (`terrain::Ctx::bed`)

By the distance `d` from the shore line: `5 smooth(d/60) + 60 smooth(d/900) + 335 smooth(d/7000)` units. One stands to about 15 m out (45 units deep), it is 2.4 m deep at
27 m, 4 m at 60 m and 12 m from 210 m on. The far map has the sea as a flat plane and does not know the bed.

## Interfaces

| What | Where | Who uses it |
|---|---|---|
| `World::sea` | `Game::set_sea`, `FANG_SEA` | everybody: off, nothing here happens |
| `World::water(x, y)` | as before: the still level | |
| `World::water_over(x, y)` | how deep the water is over what one stands on; 0 or less is dry | swimming, boats, foes |
| `World::collide_solid(..)` | `collide_circle` without the wall in the sea | the player with the sea on. Foes keep `collide_circle` |
| `island::sea_end(seed, x, y)` | how far outside the world's edge a point is | the player and boats are turned back there |
| `waves::height(x, y, t, depth, open)` | `worldlib/waves.rs`: the swell, units above the still level | boats, the swimmer. The shader has the same waves (`waves.glsl`) |
| `World::openness(x, y)` | 1 on the sea, `waves::LAKE` on a lake or river | the last argument of `height` |

**The waves** are four sines, moving up and down only. Their wave vectors are whole numbers over the look's period of 4096 renderer units, and their speeds whole
numbers over 65536 s, so nothing jumps where either starts again. They die out towards the shore with the depth. `t` is `Game::seconds`. Rules and collisions use the still level; the waves
only move what is drawn, so no rule depends on them.

## The slices

| | Slice | Files it owns |
|---|---|---|
| 0 | Foundation: the switch, the bed, the queries, `waves.rs` | |
| 1 | **Look** | `fangvk/shaders`, `fangvk/src/gpu`, the water part of `chunk.rs`, `waves.glsl` |
| 2 | **Swimming** | `character.rs`, `rigdata.rs`, the foot part of `game.rs`, survival's stamina, foes at the water, sounds |
| 3 | **Boats**, after 2 | `boats.rs`, `boatmodel.rs`, `boatdraw.rs`, boarding in `game.rs` |

### 1. Look

Built, in the rich look (`FANG_VK_LOOK=1`) with `World::sea` on. The plain look and the sea switched off draw the water as before.

- **Its own mesh.** A chunk has the water apart (`Chunk::water`, only when its palette is rich). `Gpu::draw_water` queues it and it is drawn after all
  that is opaque, in two passes over the same triangles: THROUGH multiplies what is behind, ADD adds the light of the surface and writes depth
  (`water.vert`, `water.frag`). Each channel fades on its own, red first.
- **Seen through.** On the sea the bed, legs and hulls fade by their real depth: `look.frag` colours whatever it draws below the level. Lakes and
  rivers above sea level fade by the depth of their vertices, so a thing in them does not fade by its own depth. Far off and at a glance the water
  is opaque and takes the colour of `far.frag`'s.
- **The swell** of `waves.glsl` (the constants of `waves.rs`, the phases pushed in by `Gpu::look_sea`), fading from 40 to 120 renderer units.
- **Surf** (`surf.glsl`): lines that come in every 8 s, in sets and broken along the coast; a sheet with a lace front that runs up the sand and
  drains; wet sand that dries. The water quads reach about 200 units inland as a film just over the beach sand, never near a road. Lakes only lap.
- **The surface:** ripples, gusts, glitter, rain rings; flecks of foam on the open sea when the weather's wind is over 0.45.

Not built or not good yet:

- The breaking wave hardly stands up: the vertices rise little, the rest is shading.
- From about 100 m up the lines of surf are faint. Close by the lace is large and regular.
- No refraction: what is under the water is not shifted by the waves.
- It costs: with the screen mostly water, about 1.5 to 2 ms a frame more at 1280x720 on an RTX 5080 (measured on a busy machine; to be measured again on a quiet one).
- No check of its own: pictures (`node tools/check-web.mjs sea` compares the browser with the native build).

### 2. Swimming

- One swims where the water is deeper than about 45 units and stands again below 40. Head and shoulders out; a turn is slower than on land.
- Clips `Swim_Idle_Loop` and `Swim_Fwd_Loop` of the same CC0 library as the walk (`tools/rig/export-rig.mjs`).
- Survival: swimming fast costs stamina, and without any one goes slowly and then takes water. No blows, shots or reloading while swimming.
- Foes do not follow into deep water; they wait at the shore.

### 3. Boats

- A rowing boat (oars, slow, silent) and a motor boat (outboard, fast, loud). They lie on beaches and at lakes, the same ones for a seed. F gets in and out, as with a car.
- A boat floats where `water_over` is more than its draught, runs aground gently, and pitches and rolls on `waves::height` (drawn only).
- The figure sits in it (`Sitting_Idle_Loop`, `Driving_Loop`). The islets are what one goes to.

## Checks

`survivalcheck` (the bed, the wall, swimming, foes at the shore, a boat's whole trip), `check-frames.sh` (nothing changes with the switch off), `check-tape.sh`, `flight-timing.sh`
against master, and pictures: the shore 311000 0, the beach 309600 1500, the lake 28400 -4300, and from the air.
