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

## As built: wave 0

The frame is in: `FANG_SURVIVAL=1` in `world` and `worldvk` puts the player on foot where the camera is (the start, or `FANG_VK_START`), with ten walkers in front who come one after another and bite;
fists kill them; health, death, Enter for a new life. `examples/survivalcheck` checks the wiring (`bash tools/wsl.sh EXAMPLES=survivalcheck tools/build-rustc.sh`, then run `build/survivalcheck-rustc` in the WSL distro), one file per slice: a slice adds its checks to its own.
It checks that the parts are connected, not the balance: ten walkers beat a player who only stands and swings (stamina gives out after eight blows).

### How it is put together

- `Game::survival: Option<Survival>`; `Game::enable_survival()`. `Game::update_horde` runs `Survival::step` and returns: the onslaught never runs. `Game::update` asks `Survival::gait(input) -> Gait` (walk, sprint, strafing, mouse look,
  close camera, facing, halt) and leaves seed change, C, G and T alone; the console has `time`, `fly`, `give WORD [N]`, `heal`, `night` (words: `item::WORDS`).
- `Game::toggle_fly()` is the console's `fly`. `Survival::set_clock(time, day)` takes `FANG_TIME` and `FANG_DAY`; `clock_at_start` is what Enter after death puts back.
- `Survival::step(input, world, cars, flight, crowd, ch, boom, cam)`: the design's arguments, plus `crowd: &Onslaught` (`cycle_rate`, so that feet do not slide) and `cam` (the aim ray). In order: the windows' `Action`s and this file's own keys
  (C, I, X, 1 to 9), the clock, the needs, `foes_step`, then on foot and alive `fight_step`, `loot_step`, and `night_step`; then death. `events` is cleared first.
- A slice's step is `name_step(&mut self, s: &Step, world: &mut World, ch: &mut Character, boom: &mut Boom)` (night's has `turn` after them); a stub that does not use one names it with `_`. `Step { dt, keys: Keys, aim: Aim, crowd, cars, flight }`
  is what it only reads: no struct here holds a `&mut`, which nothing in the repository did for the Rattle compiler before. `self.player: Player` has position, yaw, moving, sprinting, sneaking, aiming, on_foot, indoors.
- Each glue file is one `impl Survival` block and the state struct of its field (`foes`, `fight`, `loot`, `night`), so a slice may call another's methods through `self` and add fields to its own struct freely.
- For every slice (`survive.rs`): `event(kind, x, y, z, amount)`, `hurt_player(damage, from_x, from_y, from_z, bleed)`, `weapon() -> u8`, `ui_open() -> bool`, `act(Action)`, `command(word, arg) -> Option<String>`,
  `report() -> String`, `report_lines(chars) -> Vec<String>` (for a narrow screen), and the fields `needs, bag, hand, selected, bag_open, sneaking, dead, kills, clock, scratch`.
- `Gait { walk, sprint, strafe_keys, look, inspect, face_camera, halt }`.
- Drawing: `Survival::figures` into `Onslaught::prepare_figures(figures, tracers, ox, oy, cull, fog_end)`, used by both binaries; `Survival::props(ox, oy, batch)` (triangles for things with no mesh of their own) is drawn by
  `world` and by `worldvk/src/held.rs`. `Screen` owns `survhud::SurvHud` (`update(input, &mut Game)`, `draw(gpu, game, u)`). The software world shows `Survival::report` and `use_prompt` through `Game::hud_items`.
- `World::sight_blocked(a, b, scratch) -> Option<f64>`: the share of the way from a to b (0 to 1) at which the line is stopped. Fences, hedges, the windsock pole, furniture, door leaves and the ground do not stop it
  (`Survival::aim` walks the ground itself; a slice that needs the ground to hide something must too). `Clock` is `worldlib/src/clock.rs`; night is `survival::night`.

### Signatures the slices fill in

The bodies are the simplest that work. Public fields are part of the contract; add, do not rename.

| File | Has |
|---|---|
| `needs.rs` | `Needs { health, food, water, stamina, winded, bleeding, .. }`: `new`, `tick(dt, Exertion) -> f64` (damage), `dead`, `hurt(f64)`, `bleed`, `can_sprint`, `can_swing(factor)`, `spend(f64)`, `consume(ItemDef) -> Consumed` |
| `item.rs` | the ids (`BEANS` .. `DIRTY_CLOTHES`, `COUNT`), `ItemDef { name, kind, stack, pickup, food, water, heal, stops_bleeding, weapon }`, `def(id)`, `WORDS`, `find(word)`, `random_food(shop, roll)` (stub: beans) |
| `bag.rs` | `Stack { item, count }`, `Bag { slots }`: `new`, `slot(i)`, `add -> u16`, `count -> u32`, `spend -> u32`, `take(i)`, `move_slot`, `use_slot(i, needs)`, `hotbar(n)`, `press(n, hand, needs)`, `clear` |
| `foe.rs` | kinds `WALKER FERAL POLICE SOLDIER BRUTE`, `FoeDef`, `Attack`, `def`, `live_kind`, `roll_kind`, `per_chunk(habitat)`, `AWAKE_CAP`, `BITE_GAP`, `INTERRUPT_DELAY` |
| `senses.rs` | `Mind`, the radii and times, `sight_range(sneaking, light)`, `in_view`, `hears`, `footstep_radius` |
| `survive_foes.rs` | `Zombie`, `Move`, `Noise`, `Foes { list, noises, stored }`: `new(seed)`, `spawn(kind, x, y, z, yaw, mind, pack) -> id`, `awake`, `alive`, `noise(x, y, z, radius)`, `ray_hit(from, dir, reach)`; `Survival`: `foes_start(world, x, y, yaw)`, `foes_step(s, world, ch, boom)`, `hurt_zombie(world, i, damage, bullet, from_x, from_y, stagger, push) -> bool`, `foes_figures` |
| `weapon.rs` | `FISTS .. RIFLE`, `WeaponDef`, `def`, `of_item`, `reload_amount`, `blow_reaches`, `BULLET_SPEED` |
| `survive_fight.rs` | `Fight { cooldown, reload_left, loaded, swung, shot, tracers, rng }`; `Survival`: `rounds() -> (loaded, reserve)`, `cycle_weapon(dir)`, `fight_step(s, world, ch, boom)` |
| `held.rs` | `Held::new`, `draw(gpu, game)` (draws the props; the weapon in the hand is to come) |
| `loot.rs` | times and reaches, the container pieces of `furnish.rs`, `searchable`, `container_name`, `contents(seed, piece, room, out)`, `body_contents(seed, kind, out)` |
| `survive_loot.rs` | `Ground`, `Search`, `Container`, `Loot { ground, search, container }`; `Survival`: `loot_step(s, world, ch, boom)`, `use_prompt`, `search_progress`, `drop_stack(stack, x, y, z)`, `take_from_container(i)`, `take_all`, `close_container`, `loot_props` |
| `night.rs` | the hours, `is_night`, `sight_scale(hour)`, `pack_size(night)`, `pulse_size(night, p)`, `PULSE_AT`, `pack_kind(night, roll)`, the distances and arc |
| `survive_night.rs` | `Night { nights, lived, rng, .. }`; `Survival::night_step(s, world, ch, boom, turn: clock::Turn)` |
| `survhud.rs` | `SurvHud::new`, `update(input, &mut Game)`, `draw(gpu, game, u)`; asks with `Survival::act(Action)`: `Select Use Hold Move Drop Take TakeAll Close` |

The step of 120 awake zombies has not been timed against its 1 ms.
Not in wave 0: senses (the walkers just know where the player is), searching cupboards and bodies, pellets and spread, the pack's pulses, windows for the bag, a weapon in the hand, footstep noise, the population per chunk, a falling player.
`build.sh`, `build-vk.sh` and `prove.sh` have the crate added but were not run (the lead runs the Rattle compiler and the proofs).

## As built: loot

Searching, the container window's state, things on the ground and the loot tables: `survival/src/loot.rs`, `worldlib/src/survive_loot.rs`, `survivalcheck` (its loot
file) and `tools/golden/survival-loot.mjs` (`survivalcheck golden-loot` printed to a file, then `--file`; tables, lists, search numbers, 2000 room rolls and 1000 body rolls
are equal to the JavaScript). One line in `survivalcheck/src/main.rs` answers `golden-loot`.

**How much.** The chances are per room, as in the original, whose houses have about 4 rooms; the world's have 6.9 on average, so a house here holds about 1.7 times as much.

**Containers.** Every piece the original lists loot for: nightstand, wardrobe, dresser, desk, bookshelf, TV stand, table, counter, fridge, kitchen sink, basin, bathtub,
toilet; and the shoe cabinet (ours). A room is rolled once as the original rolls it (zone `indoors.residential` and the room's row), from a seed of world, house, storey
and room; each thing goes into a piece that lists it, else into any piece of the room, else onto the floor. So the order of visits changes nothing. E starts a search
(2.5 s, a body 1.5 s; twice as long and half as loud when sneaking; one noise of radius 220 a second), then the window's state (`loot.container`) opens. E with a window
takes all, or closes an empty one. What has been searched, and what is left in it, outlives the house.

**Differences from the original, on purpose.** Furniture is searched for 2.5 s (the original opens it at once and only bodies take time); a blow ends a search (hunger and
bleeding do not); one rolled thing in six lies on the floor of its room (the original: only in rooms without a container); a searched and empty piece offers nothing any more;
a bedroom has 8% for a pistol (the original's player always has one, so no table holds it); a life begins with a tin, a bottle and a bat a few steps ahead.
Not ported: the original's sure shotgun in the building nearest the start.

**No item yet, so nothing is given:** pot, potatoSeed, carrotSeed, tomatoSeed, ak, ammo762, ammo556, schoolBag, hikingPack, cap, beanie, jacket, workGloves,
workTrousers, workBoots, riotVisor, riotGloves, riotLegGuards. The rows stay in the tables, so the other chances are the original's. Which food a "food" is comes from
`item::random_food`. Not ported: the yards' wood (`vicinity.residential`), and every zone but the residential one (all walk-in houses are homes).

**Bodies.** `Survival::bodies` (private) answers `loot.bodies`, which nothing fills: joining the foes' bodies means answering from `Foes::bodies` there (`BodyRef { id,
kind, x, y, z }`, `id` never reused in a life).

**For other slices.** `use_prompt` also says `Take all` or `Close` while a window is open; `close_container` also ends a search. A search makes noise through `foes.noise`
from `loot_step`, which runs after `foes_step`: that must hear the list before clearing it (in wave 0 it clears at its start, so nothing would hear a rummage).
