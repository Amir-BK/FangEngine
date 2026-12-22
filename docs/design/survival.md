# Survival: the zombie game in the world

The world has towns, walk-in houses, cars, an aeroplane, day and night and a crowd of zombies, but no reason to go anywhere. This is the design of the survival
game on top of it, ported from ZombieGame ("That They May Live", the owner's own JavaScript game, `D:\Repositories\ZombieGame`; read only, its code may be ported).

ZombieGame's survival is about 14,000 lines of server rules and more on the client, for 16 players. We do **not** port all of it at once. The order:

1. **First playable (this document).** One player: hunger, thirst, health, stamina; a populated world whose zombies see and hear; fists, bats and guns with magazines;
   houses to search; a bag; night with a horde that comes for you; death and a new start.
2. **Second round.** Doors that open and close, boarding up, the beacon and nights survived, crafting, skills, saving, fuel and car damage, zombies that find their way
   through houses, more zombie kinds, weather and warmth.
3. **Later or never.** Co-op, chat, quests and camps, animals, farming, caves and labs, basements, extraction raids, turrets.

**Done, for the first playable:** one scripted headless run with the same text from `rustc`, Rattle and Rattle `-O3`: search a house, eat and drink, arm yourself, fire a shot that draws
zombies, kill them, live through one night's pack, then die and start again. And a person who starts `build\worldvk.exe` understands what to do without a manual.

## Decisions every slice depends on

- **Switch.** `FANG_SURVIVAL=1` in both binaries (`game.enable_survival()`). Off (the default) every frame and every text is byte for byte as before: no random draw of existing code may move. It turns
  on houses and cars by itself. The onslaught (O) stays as it is and is off limits while survival is on.
- **Two layers.** *Rules* are in a new crate `examples/survival` (crate name `survival`; depends on `fang` for `rng` only; no world, no drawing, no floats where an integer will do): items, bag, needs, weapons,
  loot tables, zombie kinds and senses as pure functions of plain values. *Glue* is `worldlib/src/survive.rs` and files beside it (`survive_*.rs`): it owns the state (`Survival`), asks the world questions and calls the rules. Drawing is in
  `worldvk`. So the rules can be compared with the original (`tools/golden/survival.mjs`) and are covered by the automatic proof.
- **Exact or fresh.** Tables and pure rules (weapons, foods, needs, kinds, senses, skills, recipes) are exact ports, compared value by value with the JavaScript by the golden script; a difference on purpose is written down
  here. Population, loot placement and the horde's arrival are written fresh to the same numbers, because the originals are entangled with the server.
- **One crowd.** There is one way to draw a zombie: `Onslaught`'s poses, buckets and instances. Survival has its own `Zombie` (state, senses, floor) and hands the drawer a list of `onslaught::Figure { x, y, z, yaw, lean, kind, variant, pose, id }`
  through a new `Onslaught::prepare_figures`. No second mesh, rig or instance path.
- **One clock.** `worldlib/src/clock.rs`: the hour of the day as game state, advanced by `dt`; `FANG_TIME` sets it and `FANG_DAY` is the minutes a day takes (survival's default: start 08:00, 30 minutes a day). Night is 20:00 to 05:30. With survival on, worldvk's
  `daylight.rs` follows this clock; without it nothing changes. Rules never read `daylight.rs`.
- **One question about sight.** `World::sight_blocked(a, b, scratch) -> Option<f64>` in `collide.rs` (points in game units, answers how far along the ray it is stopped): house walls (open door and window holes let it through), closed houses, trunks, rocks, hangars, cars. Senses, bullets, tracers and
  "can I reach that" all use it. It is tested against the walls the walker collides with.
- **Aim.** Along the camera: the ray through the middle of the frame, from the figure's chest to what that ray first meets. Left button attacks, right button aims (closer camera, steadier). ZombieGame's flat aim cone becomes a cone round this ray; its ranges and spreads stay.
- **Events.** `Survival::events: Vec<Event>` is cleared at the start of a step and filled during it (`Event { kind, x, y, z, amount }`: shot, swing, hit, hurt, zombie noticed, zombie died, door, search done, picked up, night falls, dawn, died ...). The screen, sound and checks read it; nothing else reaches into the rules for them.
- **Text for checks.** `Survival::report(&self) -> String`, one line: time, health, food, water, stamina, weapon, rounds, zombies awake/alive, kills, place. `examples/survivalcheck` plays scripts through `Game` and prints it.

### Keys, survival on foot only (in the car and the plane the keys are as now)

| Key | Does | Key | Does |
|---|---|---|---|
| WASD, mouse | move, look | left button | attack or fire |
| Shift | sprint (uses stamina) | right button | aim |
| C | sneak on / off | R | reload |
| E | use: search, pick up, door | 1 to 9 | the hotbar |
| F | get in or out of a car or the plane | wheel | next, previous weapon |
| I | bag (the world goes on) | X | drop what is selected in the bag |
| M | map (second round) | Enter | after death: start again |

Free-fly, seed change, G, O and T do nothing in survival (the console has `fly`, `tp`, and new `give`, `heal`, `night`). Tab stays the debug text. New bits in `fang/src/host.rs`: `KEY_I` 33, `KEY_5` to `KEY_9` 34 to 38, `KEY_M` 39; the X, Win32 and browser key maps and `bridge/README.md` follow. Only wave 0 touches these.

## Wave 0: the frame (one builder, before everything else that is survival)

Owns every shared file. A small game that runs end to end, with each rule in its simplest form behind the call that a later slice fills in:

- the crate `survival` and `examples/survivalcheck`, in the tables of `build-rustc.sh`, `build-vk-rustc.sh`, `build-vk-win.sh`, `build-vk.sh`, `build.sh` and `prove.sh`;
- the keys, the clock, `sight_blocked`, `Figure` and `prepare_figures`, `Event`, `report`;
- `Survival` in worldlib with `step(&mut self, input, world, cars, flight, ch, boom)`; the hooks in `game.rs`, `main.rs` (both), `screen.rs` and `console.rs`;
- a stub file per slice with its types and signatures fixed and documented: `needs.rs`, `item.rs`, `bag.rs`, `weapon.rs`, `foe.rs`, `senses.rs`, `loot.rs`, `night.rs` in the crate; `survive_foes.rs`, `survive_fight.rs`, `survive_loot.rs`, `survive_night.rs` in worldlib; `survhud.rs`, `held.rs` in worldvk;
- enough behaviour to test the wiring: ten walkers near the start that walk to you and bite, fists that kill them, health, death, start again.

## Wave 1: side by side, each in its own files

| Slice | Files | What |
|---|---|---|
| **needs and bag** | `needs.rs`, `item.rs`, `bag.rs` | `survival.js`, `public/foods.js`, `stamina.js`, `status-effects.js`, `items.js`: food, water, health, stamina, bleeding, healing; items with stacks; the bag (10 pockets, stacking, moving, using) and a hotbar of nine |
| **foes** | `foe.rs`, `senses.rs`, `survive_foes.rs` | `enemy-types.js`, `senses.js`, `sim/zombie-attack.js`, `population.js` (numbers per chunk by habitat): idle, wander, investigate, chase, hunt, the wind-up and lunge; zombies put into chunks as they come near and taken out far away, killed ones stay dead; at most 120 awake |
| **fight** | `weapon.rs`, `survive_fight.rs`, `held.rs` | `weapons.js`, `attack-rules.js`, `reload.js`, `recoil.js`: fists, bat, knife, hatchet, pistol, shotgun, rifle; magazines, reload, spread, noise; stagger; tracers and muzzle flash; the weapon in the hand, our own shapes |
| **loot** | `loot.rs`, `survive_loot.rs` | `loot-table.js`, `loot-rules.js`, `containers.js`: every cupboard, fridge, wardrobe, desk of `furnish.rs` can be searched (2.5 s), by room and kind, the same content for the same seed; bodies too; things lying on the ground; what was taken stays taken |
| **night** | `night.rs`, `survive_night.rs` | the clock's day count; dusk warning; the pack that arrives in three pulses out of sight and hunts you; dawn; senses at night (sight 55%); score: nights lived, kills |
| **screen** | `survhud.rs` | health, food, water, stamina; the clock and day; weapon and rounds; hotbar; what E would do; the search bar; bag and container windows by mouse and keys; damage flash and direction; the death screen. Plain and white like `screen.rs` |

Then the lead joins them, balances one night, and writes the scripted run.

## Beside it, independent of survival

- **Dashboards** (`worldvk/src/dash.rs`): instruments on the screen in the car (speed with a needle, revs, gear, handbrake, lamps; room for fuel and damage) and the plane (airspeed with its coloured arcs, artificial horizon, altimeter, climb, heading, revs and throttle, flaps, stall, parking brake), drawn from what `cars.rs` and
  `flightlib` already know. Only with the look on. The numbers of today stay when `FANG_VK_DASH=0`.
- **Rivers, on paper** (`worldgen/src/rivers.rs`): ZombieGame's river network (`public/rivers.js`) is a pure function of the seed, but its water sits in a height field (`terrain-field.js`) that we never ported, so it cannot simply be switched on. First the network alone, exact against the JavaScript, with nothing in the world changed;
  then a design for carving valleys into our own ground (chunks, far map, roads with bridges or causeways, lots, tree rules, zombies and cars at the water). Built only after that design is read.
- **Sound of the world** (after wave 1): steps, shots, groans, engine, wind and birds from our own synthesiser (`rattlib/src/synth.rs`) on `fangsound`, driven by the events. Nothing from ZombieGame's `sfx/` or `music/`.

## Rules for every slice

The rules of [round3.md](round3.md) hold (dialect, only our own work, no visible window, no sound aloud, shaders through `shaders.sh`, pictures at eye height looked at by the maker). Also:

- Work only in your files. A hook you miss in a shared file: add one line, and name it in the report.
- No Rattle compiler, no proofs, no push, no merge to master. Never two builds at once in one worktree.
- Everything deterministic: a run is decided by the seed and the input. No clock, no hash maps iterated in order of their hash, no address.
- Checks: `build-vk-rustc.sh`, `check-frames.sh`, `survivalcheck`, and walkcheck, carcheck when you touch what they cover. With the switch off nothing changes; say how you know.
- Cost: with 120 zombies awake the survival step stays under 1 ms, and no single frame over 3 ms because of it.
- Leave "As built" here under a heading of your own, everything committed on your branch.

## As built: dashboards

`examples/worldvk/src/dash.rs`, drawn by `screen.rs` in place of the speed (and height) numbers, only with the look on. Dark see-through dials in the two bottom corners, sized by the frame's height; the middle of the view stays free in the chase and cockpit
cameras. `FANG_VK_DASH=0` brings the numbers back; the look off, or `FANG_VK_DASH=0`, gives the same pictures byte for byte as before. Tab's text and the STALL, parking brake and CRASHED words are as they were.

- **Car:** speedometer to 70 km/h (the car reaches 65) with needle and number; rev gauge with a made-up gear (R, N, 1 to 4, changed up at 14, 28 and 45 km/h) and revs from speed and pedal; lamps for the handbrake and the head lamps (lit when `daylight.rs` has its lamps on,
  so only with a time of day set). `Dash::gauges { fuel, damage }` are `Option<f32>` (0 to 1); each small gauge is drawn only when it has a value.
- **Plane:** airspeed with its arcs, artificial horizon, height above ground (long hand 1000 m a turn, short 10 000), climb, heading card, revs, throttle lever, flaps with the chosen setting marked, STALL lamp and a BRAKE lamp (parking or wheel brakes).
- **Airspeed arcs:** white between the 1 g stalls with full flaps (73 km/h) and with flaps up (83), green to about the top level speed (240; flightcheck's check d), yellow to 300, red above; a red mark at the stall for the flaps as they are. The stall speeds come from the model
  (`flightlib::model::stall_ias_kmh`, new) and are with the engine idle: under power the slipstream lets the plane fly slower (flightcheck's check f holds level at 66 km/h with full flaps), so nothing is painted as impossible below them. The model has no never-exceed speed; 300 is about the real An-2's.
- **Horizon:** taken from the world's up in the plane's own axes, not from bank and pitch angles, so it holds in every attitude. Checked against `set_attitude` for banks up to 180 and pitches up to 85 degrees, and in cockpit pictures at 45, -135 and -30 degrees of bank.
  Past about 34 degrees of pitch the dial is all sky or all ground, with the ladder's lines (unnumbered) to read by.
- **Drawing:** one new call, `Gpu::hud_triangle` (in `fangvk/src/gpu/post.rs`, a triangle with a colour and cover at each corner); edges fade over one pixel. No shader changed. CPU cost in the plane (the larger of the two) about 60 us a frame at 1280x720 and 95 us at 3840x2160,
  in the car about half; the wait for the GPU did not change beyond the noise. Validation: no errors, no warnings.
- **Hooks outside dash.rs:** `screen.rs` (the field, `update` and `draw`), `main.rs` (`mod dash`, the lamps each frame in both loops), `daylight.rs` (`lamps_on`), `flightlib/src/model.rs` (`stall_ias_kmh`), `fangvk/src/gpu/post.rs`.
- **Not done:** fuel and damage have no values yet; the lettering is the 5x7 font, and the captions are small at 720 lines; the car has no in-car camera.
