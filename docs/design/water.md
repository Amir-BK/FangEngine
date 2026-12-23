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

### 2. Swimming (built)

**State** (`character.rs`): one swims where `water_over` is more than 45.5 and stands again below 40. The rules have the feet 45 under the still surface
(`SWIM_DEPTH`), on the bed where that is higher, so nothing jumps. What is drawn is apart from it (`Character::drawn_z`): at the surface, cross-faded over
0.45 s, riding `waves::height`; treading with head and shoulders out, swimming with head and back out. No rule, collision or saved position reads it.

**Moving**: 45 units a second, 85 with the sprint key, 2.4 radians a second at most in a turn, soft to start and gliding on to a stop; no sidestep or backing.
Wading slows from 3 deep on, to 30 % of the pace where swimming begins. The camera looks at a point at least 26 above the still water and keeps over the
swell's highest crest. Within 600 of `island::sea_end` the swimmer is turned aside, more than a held key can take back.

**Survival**: fast costs 9 stamina a second (half a sprint). No stamina comes back while swimming; easy strokes cost none. With none left one goes easy, and
after 6 s loses 3 health a second (`Needs::swim`). No blows, shots, reloading or aiming, nothing in hand, no sneaking, no boarding a car or plane; the hotbar
still eats and drinks. Strokes are heard by foes at 60 (between sneaking's 25 and walking's 110). What is dropped goes to the nearest dry ground within
100 m, else floats. Dead, one floats face down. The HUD says one is too tired when the stamina is gone.

**Foes** do not step into water deeper than 45.5 (less for the small, by their size: a feral 31) unless it leads out; they move along the shore, stand there 8 s and then lose interest (those of the night's
pack do not). One thrown in wades back, its head out; bodies float. With the sea on nobody is lifted to 25 under the surface as before.

**Sounds**: `step.patch` with its water alone (presets `stroke` and `splash`), in the rhythm of the clip.

**Not done, or to know**:
- Rivers are mostly 45 deep in the middle and so are waded (45.5 rather than 45 keeps rounding from deciding it). Where the level falls, and by
  some bridges, they reach about 47: one swims there, and stays swimming until it is under 40. A car or plane is not boarded from the water.
- The swimmer rides the swell; until the water's shader draws the same swell (slice 1, `waves.glsl`), troughs hide the figure and crests lift it off.
- The onslaught mode's zombies (`onslaught.rs`) are as they were.
- `Sitting_Idle_Loop` and `Driving_Loop` are exported (30 a second like the rest) for the boats; nothing plays them yet.

### 3. Boats

- A rowing boat (oars, slow, silent) and a motor boat (outboard, fast, loud). They lie on beaches and at lakes, the same ones for a seed. F gets in and out, as with a car.
- A boat floats where `water_over` is more than its draught, runs aground gently, and pitches and rolls on `waves::height` (drawn only).
- The figure sits in it (`Sitting_Idle_Loop`, `Driving_Loop`). The islets are what one goes to.

**Part A is built** (all but `game.rs`): the models, the rules, where they lie, drawing, two sounds and the checks. In the game
there are no boats yet; `FANG_BOAT=lying|row|motor` (with `FANG_SEA=1`, a hook in `boatdraw.rs`) shows them.

| What | Where |
|---|---|
| The two boats, near and far (rowing about 1,700 and 400 triangles, motor 1,800 and 630; a sedan 2,600 and 1,600), four paints | `worldlib/boatmodel.rs`; `world/boatview` draws them from several sides |
| `Boats`: where they lie, motion, chase camera, getting in and out, poses, wake, noise | `worldlib/boats.rs` |
| `KIND_BOAT`: a lying boat stops walkers, foes and other boats (not sight) | `obstacle.rs` |
| On the GPU | `worldvk/boatdraw.rs` |
| `preset outboard` of `motor`, and the patch `oar` | `sounds/` |
| Checks | `survivalcheck boats` |

- **No water inside a hull** by geometry alone: the floor lies 4 (rowing) and 6 (motor) units above the still waterline, more than the
  swell stands off a plane over the hull, and a hull that leans or trims is lifted by what an edge of its floor would dip. The water pass
  needs no flag. The price: the boats are shallow inside.
- **Where they lie**: `survey` notes berths from the seed (one round the coast every 400 to 900 m of sand, closer and sometimes two
  near villages; one by the sand nearest the start; one or two on every islet with a beach; one at every other lake of 60 m), and a
  berth is settled when the camera comes near, on the ground as the chunk generator makes it. Wild islets are cliffs all round with the
  mountain layer on, so they have no beach and no boat. A seed has about 130 to 150 boats, half of them or more on lakes.
- **Motion**: rowing 58 units a second (41 to 78 within a stroke), motor 330, astern slower; no turning without way on; aground it
  stops, backs off, and is shoved off if pushed at. A river narrower than the boat is long counts as ground.
- **The wake** is data only (`Boats::wake`): nothing draws it.

**Part B calls** (`game.rs` and hosts):

1. `Game::boats: Option<Boats>`, made where `set_sea(true)` is; `set_start(start_place())` there and after a change of seed. The first
   `stream` after a new world surveys it (about 80 ms): call it while the world loads.
2. Each frame after the world has streamed: `stream(&mut world, ccx, ccy)`.
3. F: in a boat, `leave(&mut world)` gives where the figure is (standing or swimming) and the yaw; else `in_reach(x, y)` (compare with
   the car's and the plane's) and `board(&mut world, i, cam_yaw, (cam.x, cam.y, cam.alt))`.
4. While `driving()`: `step(&mut world, input, mouse_sens, seconds)`, the figure at `driven.state`, the camera from `camera(&world)`,
   `cam_yaw`, `cam_pitch`; C and G do nothing. HUD: `driven_label()`, `driven.state.speed()` (times `KMH_PER_SPEED`).
5. The seated figure: `seat_matrix(ox, oy)` (aft for the rower; `boatmodel::seat` has the seat), `Sitting_Idle_Loop` rowing, `Driving_Loop`
   at the wheel; `driven.state.stroke` (0 to TAU, blades wet below PI) is the oars' phase. The height of the hips is to be fitted by eye.
6. Teleport, new life, another world: `abandon(&mut world)`.
7. `fingerprint.rs`: `mix` into the cars' part (a new part would change the tape's shape).
8. `worldvk/main.rs`: `BoatDraw::upload(gpu, boats, game)` and `draw(gpu, boats, game, ..)` in place of the two `_hook` calls; the
   software hosts `Boats::draw(r, &world, ccx, ccy, ox, oy, seconds)`.
9. Survival: `noise()` (0 to 1; rowing 0.04, motor 0.2 to 1) into what foes hear.
10. Sound: `"oar"` into `PATCHES` of `sound.rs`; in `sounding.rs` the motor boat as `motor`/`outboard` with `rpm = 900 + 4300 |engine|`,
    `load = |engine|`, `pop = 0`, and a stroke as `oar`/`oars` once each time `driven.state.strokes` goes up, `force = 0.6 |engine|`.

## Checks

`survivalcheck` (the bed, the wall, swimming, foes at the shore, a boat's whole trip), `check-frames.sh` (nothing changes with the switch off), `check-tape.sh`, `flight-timing.sh`
against master, and pictures: the shore 311000 0, the beach 309600 1500, the lake 28400 -4300, and from the air.
