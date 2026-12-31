# Survival: the zombie game in the world

The world has towns, walk-in houses, cars, an aeroplane, day and night and a crowd of zombies, but no reason to go anywhere. This is the design of the survival
game on top of it, ported from ZombieGame ("That They May Live", the owner's own JavaScript game, `D:\Repositories\ZombieGame`; read only, its code may be ported).

ZombieGame's survival is about 14,000 lines of server rules and more on the client, for 16 players. We do **not** port all of it at once. The order:

1. **First playable (this document).** One player: hunger, thirst, health, stamina; a populated world whose zombies see and hear; fists, bats and guns with magazines;
   houses to search; a bag; night with a horde that comes for you; death and a new start.
2. **Second round.** Doors that open and close (done, see "Doors"), boarding up, the beacon and nights survived, crafting, skills, saving, fuel and car damage, zombies that find their way
   through houses, more zombie kinds, weather and warmth.
3. **Later or never.** Co-op (designed since: [multiplayer.md](multiplayer.md)), chat, quests and camps, animals, farming, caves and labs, basements, extraction raids, turrets.

**Done, for the first playable:** one scripted headless run with the same text from `rustc`, Rattle and Rattle `-O3`: search a house, eat and drink, arm yourself, fire a shot that draws
zombies, kill them, live through one night's pack, then die and start again. And a person who starts `build\worldvk.exe` understands what to do without a manual.

## Decisions every slice depends on

- **Switch.** `FANG_SURVIVAL=1` in both binaries (`game.enable_survival()`). Off (the default) every frame and every text is byte for byte as before: no random draw of existing code may move. It turns
  on houses and cars by itself. The onslaught (O) stays as it is and is off limits while survival is on.
- **Two layers.** *Rules* are in a new crate `world/survival` (crate name `survival`; depends on `fang` for `rng` only; no world, no drawing, no floats where an integer will do): items, bag, needs, weapons,
  loot tables, zombie kinds and senses as pure functions of plain values. *Glue* is `worldlib/src/survive.rs` and files beside it (`survive_*.rs`): it owns the state (`Survival`), asks the world questions and calls the rules. Drawing is in
  `worldvk`. So the rules can be compared with the original (`tools/golden/survival.mjs`) and are covered by the automatic proof.
- **Exact or fresh.** Tables and pure rules (weapons, foods, needs, kinds, senses, skills, recipes) are exact ports, compared value by value with the JavaScript by the golden script; a difference on purpose is written down
  here. Population, loot placement and the horde's arrival are written fresh to the same numbers, because the originals are entangled with the server.
- **One crowd.** There is one way to draw a zombie: `Onslaught`'s poses, buckets and instances. Survival has its own `Zombie` (state, senses, floor) and hands the drawer a list of `onslaught::Figure { x, y, z, yaw, lean, kind, variant, pose, id, doll }`
  through a new `Onslaught::prepare_figures`. No second mesh, rig or instance path.
- **One clock.** `worldlib/src/clock.rs`: the hour of the day as game state, advanced by `dt`; `FANG_TIME` sets it and `FANG_DAY` is the minutes a day takes (survival's default: start 08:00, 30 minutes a day). Night is 20:00 to 05:30. With survival on, worldvk's
  `daylight.rs` follows this clock; without it nothing changes. Rules never read `daylight.rs`.
- **One question about sight.** `World::sight_blocked(a, b, scratch) -> Option<f64>` in `collide.rs` (points in game units, answers how far along the ray it is stopped): house walls and shut doors (open doors and window holes let it through), closed houses, trunks, rocks, hangars, cars. Senses, bullets, tracers and
  "can I reach that" all use it. It is tested against the walls the walker collides with.
- **Aim.** Along the camera: the ray through the middle of the frame, from the figure's chest to what that ray first meets. Left button attacks, right button aims (closer camera, steadier). ZombieGame's flat aim cone becomes a cone round this ray; its ranges and spreads stay.
- **Events.** `Survival::events: Vec<Event>` is cleared at the start of a step and filled during it (`Event { kind, x, y, z, amount }`: shot, swing, hit, hurt, zombie noticed, zombie died, door, search done, picked up, night falls, dawn, died ...). The screen, sound and checks read it; nothing else reaches into the rules for them.
- **Text for checks.** `Survival::report(&self) -> String`, one line: time, health, food, water, stamina, weapon, rounds, zombies awake/alive, kills, place. `world/survivalcheck` plays scripts through `Game` and prints it.

### Keys, survival on foot only (in the car and the plane the keys are as now)

| Key | Does | Key | Does |
|---|---|---|---|
| WASD, mouse | move, look | left button | attack or fire |
| Shift | sprint (uses stamina) | right button | held: aim; tapped: down the sights ([aiming.md](aiming.md)) |
| C | sneak on / off | R | reload |
| E | use: pick up, open, search a body, door, boards; in a round also leans right ([aiming.md](aiming.md), "Leaning") | 1 to 9 | the hotbar |
| F | get in or out of a car or the plane | wheel | next, previous weapon |
| I | bag (the world goes on) | X | drop what is selected in the bag |
| M | map (in the bag: move a stack) | Enter | after death: start again |
| Q | torch on / off (in a round tapped; held it leans left); in a police car: its siren | V | shove whoever is close in front |
| B | bar a door or nail it up again, hide in a wardrobe | G | throw a fire bottle |
| Z | lie down, get up ([arms.md](arms.md); C then gets up to a crouch, Space stands) | pad: B held | lie down |
| Page Up, Page Down | the sights to the next farther, nearer distance ([arms.md](arms.md); with advanced ballistics) | Shift, aiming and still | hold the breath |

At the wheel the left button shoots out of the window, the hotbar's keys work for bandages, R reloads and T is the radio (`survive_signal.rs`, [landmarks.md](landmarks.md), "The signal"; `tower on|off` in the console works the tower's switch from anywhere). Free-fly, seed change, O and, on foot, T do nothing in survival (the console has `fly`, `tp`, and new `give`, `heal`, `night`). Tab adds the debug text's numbers, under whatever window is open. New bits in `fang/src/host.rs`: `KEY_I` 33, `KEY_5` to `KEY_9` 34 to 38, `KEY_M` 39; the X, Win32 and browser key maps and `bridge/README.md` follow. Only wave 0 touches these.

## Wave 0: the frame (one builder, before everything else that is survival)

Owns every shared file. A small game that runs end to end, with each rule in its simplest form behind the call that a later slice fills in:

- the crate `survival` and `world/survivalcheck`, in the tables of `build-rustc.sh`, `build-vk-rustc.sh`, `build-vk-win.sh`, `build-vk.sh`, `build.sh` and `prove.sh`;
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

**On purpose unlike the original** (`senses.rs`): the undisturbed stand 1.5 to 4 s and stroll 3 to 7 s (ZombieGame: 3 to 7 and 1.5 to 3), so that fewer are statues; `tools/golden/survival-foes.mjs` knows. How many live where is ours too ("As built: foes"); the original's numbers stay in `foe.rs`, for Zombie Royale and the comparison. How zombies move is in [motion-and-things.md](motion-and-things.md).

## Beside it, independent of survival

- **Dashboards** (`worldvk/src/dash.rs`): instruments on the screen in the car (speed with a needle, revs, gear, handbrake, lamps; room for fuel and damage) and the plane (airspeed with its coloured arcs, artificial horizon, altimeter, climb, heading, revs and throttle, flaps, stall, parking brake), drawn from what `cars.rs` and
  `flightlib` already know. Only with the look on. The numbers of today stay when the menu turns the instruments off.
- **Rivers, on paper** (`worldgen/src/rivers.rs`): ZombieGame's river network (`public/rivers.js`) is a pure function of the seed, but its water sits in a height field (`terrain-field.js`) that we never ported, so it cannot simply be switched on. First the network alone, exact against the JavaScript, with nothing in the world changed;
  then a design for carving valleys into our own ground (chunks, far map, roads with bridges or causeways, lots, tree rules, zombies and cars at the water). Built only after that design is read.
- **Sound of the world** (after wave 1): steps, shots, groans, engine, wind and birds from our own patches (`fangsynth`, [audio.md](audio.md), whose step 3 brought engine, tyres and wind and step 4 the rest, but for birds), driven by the events. Nothing from ZombieGame's `sfx/` or `music/`.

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
fists kill them; health, death, Enter for a new life. `world/survivalcheck` checks the wiring (`bash tools/wsl.sh EXAMPLES=survivalcheck tools/build-rustc.sh`, then run `build/survivalcheck-rustc` in the WSL distro), one file per slice: a slice adds its checks to its own.
It checks that the parts are connected, not the balance: ten walkers beat a player who only stands and swings (stamina gives out after eight blows).

### How it is put together

- `Game::survival: Option<Survival>`; `Game::enable_survival()`. `Game::update_horde` runs `Survival::step` and returns: the onslaught never runs. `Game::update` asks `Survival::gait(input) -> Gait` (walk, sprint, strafing, mouse look,
  close camera, facing, halt) and leaves seed change, C, G and T alone; the console has `time`, `fly`, `give WORD [N]`, `heal`, `night`, `tower on|off` (words: `item::WORDS`).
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
- `World::sight_blocked(a, b, scratch) -> Option<f64>`: the share of the way from a to b (0 to 1) at which the line is stopped. Fences, hedges, the windsock pole, furniture, open door leaves and the ground do not stop it (a shut door does)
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

## As built: screen

`worldvk/src/survhud.rs` (state, `Layout`, mouse and keys), `survhud_draw.rs` (the pictures), `invpics.rs` (the things and the figure as small pictures). Only the richer look draws it; without it the report line stays. No change in fangvk.

- On the screen: health, food, water and stamina low left (faint while full, red when low), bleeding and sneaking over them (hidden, caution when one searches for you, spotted when one sees you); the weapon and its rounds and reload low right; the hotbar of nine low in the middle, dim when nothing changes; day and hour on top;
  the cross-hair, a mark on a hit, the red edge towards a blow, a dark edge near death; what E would do and the search bar; "It is getting dark", "Night", "Dawn"; the keys for the first ten seconds of a life; the death screen. In the car and plane only health (top left) and the clock.
  F's prompt (screen.rs) moved over the hotbar in survival.
- Windows: mouse pointer (relative motion), click marks, double click uses (a weapon: takes it in hand), drag moves, X drops, I and Escape close. Enter acts on the mark (takes the marked found thing, or uses the marked pocket); M picks a stack up and puts it down by keys; a click takes a found thing, the "take all" line takes all.
  E with only the bag open is like Enter; with a container open it is loot's alone (take all, or close an empty one).
- Hooks in shared files: `survive.rs`: the figure stands while a window is open (arrows and WASD are one set of bits for up and down, so they cannot both walk and choose), and with only the bag open E does not reach the world. `main.rs`: `screen.set_size` before `screen.update`, Escape closes the window before the
  capture and quit logic, no daylight clock label in survival. `screen.rs`: `set_size`, the F prompt, survival's keys line left to survhud, `keys` is public.
- To join: `// JOIN(fight)` in `survhud_draw.rs` (the cross-hair's spread). The night's objective line is joined.
- Checks: `bash tools/check-survhud.sh` drives the windows with scripted mouse and keys and reads the program's log (`FANG_SURVHUD_LOG=1`). `FANG_SURVHUD_DEMO=found,search,low,die,carry` makes states a script cannot reach quickly (a searched container, a search under way).
- Not done or doubtful: the Linux X window moves the pointer only while the right button is held (it has no capture); the window checks use a made container; only bodies are searched.

## As built: needs and bag

`needs.rs`, `item.rs`, `bag.rs` (crate `survival`) and `world/survivalcheck/src/needs.rs`; the comparison is `tools/golden/survival-needs.mjs`, run as `node tools/golden/survival-needs.mjs -- <survivalcheck command>` (the printer is `survivalcheck golden-needs`; `main` runs only the printer then). It imports ZombieGame's modules (`--root`, default `D:/Repositories/ZombieGame`, read only) and calls the originals: `tickSurvival`, `tickStatuses`, `tickRegen`, `spendStamina`, `regenStamina`, `consumeItem`, `addToInventory`, `moveItem`, `dropItem`, `spendAmmo`, `resolveFood`, `applyStatus`. What the script writes itself is only the composition of one step (the order of `sim/players.js` and the stamina part of `predictStep`), a stand-in for `damagePlayer` (`hp = max(0, hp - amount)`, `lastHurtAt = now`), the hotbar's `press` and the swing's cost test.

**Result** (`node tools/golden/survival-needs.mjs -- ...`, PASS): the constants (19), all 27 items of the first playable (the pistol has no original row), the food weights of the three contexts (1000 rolls each), and 2000 seeded sequences of 100 operations each (ticks with changing exertion and dt from 16 ms to 15 s, blows, bleeds, eating and drinking, adding, moving, dropping, spending ammunition, hotbar keys, swings). 6,209,235 numbers, all bit-identical. The sequences reach every event: starve 697, bleed 8270, regen 200, winded 2866, refused 11962, merge 105, swap 1862, ate 1048, drank 110, healed 346, death 1894, ammunition 634, drop 1508, add 9094, a hotbar key that did not help 189. The script fails if one of them is zero.

**Exact** (same numbers and order as the original): food and water running down (`/12`, `/9`, clamped to 0..100; in hardcore half as fast, `appetite` in [modes.md](modes.md)); starving: the time counts from the moment the first of the two ran out in the step, whole seconds, 3 a second; bleeding: stacks, a point of damage per 2 s of tick per stack, the newest stack clots after 40 s, a cure clears the tick; health regeneration: fed to 50, rested (stamina 100) and quiet for 10 s since the last damage, not bleeding, one point per 4 s of tick, capped at 100; stamina: a sprint costs 18 a second (times 1.5 below 20 water), a swing costs 12 times the weapon's factor, regeneration of 20 a second after a 1 s wait counted on the player's clock, winded until 12 (cleared only by regeneration, as in the original); eating and drinking refused when they would not help (the item is kept), a bandage or medkit heals 15 or 60 and clears the bleeding; ammunition spent from the later pockets; merging stacks up to the stack size, swapping when the target is full or another item; ten pockets; random food by context (general, shop, zombie) by the same rolls.

Items: names, stack sizes, pick-up amounts, foods (food and water effects), bandage, medkit, the weapons' ammunition and the materials are the original's rows. **No new items.** The house and zombie-body loot of the first playable is covered by what is here: food, water, bandage, medkit, 9 mm, shotgun shells, .308, bat, knife, hatchet, shotgun, rifle, wood, nails, cloth, scrap, dirty clothes. Left out because nothing in the first playable uses them: 7.62 and 5.56 rounds and the AK-47 and service rifle (not in `weapon.rs`), the healing serum (over 8 s), raw meat, the cooking pot, the tools (hammer, saw, wrench), car parts, fuel, the backpacks and garments.

**Differences on purpose**
- No heat: the thirst factor is always 1. No nausea (raw meat and cooking are not in).
- No body and no wounds (health.advanced), no endurance (AH-1), no skills, traits or rest: every multiplier is 1.
- No serum (`healOver`).
- The pistol is a bag item (`item::PISTOL`). In the original it is always owned and has no row, so the script skips it.
- A dead player's needs are not ticked (`tick` returns 0). Eating is refused by `consume`; moving, dropping and pressing a key for a dead player are not done by the script on either side, and the glue must refuse them too (the bag itself does not check death).
- The bag is always ten pockets: no backpacks, and stacks carry no durability or key, so `moveItem`'s extra rule does not arise.
- The hotbar is the first nine pockets, key n is pocket n-1 (the layout slices and `hand` depend on it). Food, drink and healing in a key's pocket are used at once; anything else, an empty pocket included, is taken in hand (fists when empty). The original's hotbar differs: a layout per player with markers `@food`, `@water`, `@heal` (any food, the best healing item), pressing an empty slot does nothing, and pressing the weapon in hand again puts it away. Not built: that is a design choice for the lead (a layout would change what `hotbar` names).
- A swing's stamina cost is `can_swing(factor)` then `spend(SWING_COST * factor)`, as `startMelee` charges it. Its cooldown, its combo and whether the blow lands are the fight slice's.

**Added to the signatures** (nothing renamed or removed): `Needs` gained the fields `clock`, `regen_at`, `hurt_at` (the player's clock and the two times the rules compare); `regen_wait` and `quiet` are kept and refreshed each step, and `tick` now counts with the clock, so the countdowns that were there are no longer the rule. `Needs::tick` answers starving plus bleeding; `Exertion.sprinting` is the wish, and `tick` checks `can_sprint` itself. New constants `THIRST_BELOW`, `THIRST_MULT`, `REGEN_MIN`. New in `item`: `CTX_GENERAL`, `CTX_SHOP`, `CTX_ZOMBIE` and `food_in(context, roll)`; `random_food(shop, roll)` answers through it. `main.rs` of `survivalcheck` gained the `golden-needs` argument (three lines).

**Checks.** `survivalcheck` (through `Game`, and the rules on their own): food and water run down, a key eats, sprinting, starving costs about 3 a second, a bleed stops after 40 s and costs about 20 health, a bandage is refused at full health and used when there is bleeding, the bag stacks, merges, swaps and spends, the hotbar is nine keys, food by context. `ALL PASS`. `build-rustc.sh` for `world` and `survivalcheck`, `build-vk-rustc.sh` and `check-frames.sh` pass. Not done: `check-all.sh`, the Rattle compiler and the proofs (the lead runs those).

**Not in this slice:** the search and the containers (loot), the ground items and their pick-up, the hotbar's layout and markers, the serum, the nausea of raw meat, the heat, the wounds and the endurance, skills and the rest, garments, keys and backpacks.

## As built: night

`night.rs` (rules), `survive_night.rs` (glue), `clock.rs`; checks in `survivalcheck/src/night.rs`.

- **The clock's hour decides, not `clock::Turn`.** `night_step` walks from the hour of the last step to the hour now and takes every boundary in order (warning 18:24, night 20:00, dawn 05:30), so long steps miss nothing; a
  start inside the night or the console's `time` is seen as the state at the new hour. `Clock::passed` (hours gone by in `advance`) tells the two apart. A night ended by setting the clock gives `Dawn` but is not counted as lived.
- **Dusk warning** 18:24: the original's 4 of 60 minutes, a fifteenth of the day. `sight_scale` now falls smoothly over dusk to 55% and comes back over the last 1.6 hours of the night, as daynight.js does; it was a step.
- **Pack size** is the original's for one player and no beacon (each pulse of 25/35/40% halved upwards), unchanged by tuning; near the radio tower at full power the whole pulse comes ([landmarks.md](landmarks.md), "The signal"):

| Night | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|
| Zombies | 6 | 8 | 10 | 11 | 14 | 16 | 18 | 20 |
| Pulses | 2+2+2 | 2+3+3 | 3+3+4 | 3+4+4 | 4+5+5 | 4+6+6 | 5+6+7 | 5+7+8 |

- **A late start** (`FANG_TIME=21:30`): the whole pack, its pulses at 0, 35 and 70% of the time left.
- **Arrival:** 1400 to 1800 units, within 35 degrees of the night's direction (a hash of seed and night; a second, opposite one every fourth night). Never within 60 degrees of where the camera looks unless a wall hides head and legs
  (hills are not counted as hiding), never in water, a house, a trunk, another zombie or an unloaded chunk. 8 places a step at most, again after 0.5 s; after 20 s without success any direction; then until dawn, when what has not arrived never does.
  While the plane flies it waits; round a car or a parked plane it comes. With 120 zombies awake it waits too: the pack evicts nobody.
- **`Pack`** is sent once a pulse, when all of it has arrived, with its number (a pulse cut off by dawn sends none).
- **Dawn:** pack zombies get `pack = false` and `Mind::Idle` (the only two fields of a `Zombie` this slice writes).
- **`Survival::objective()`**: at most 40 characters, countdowns in real minutes and seconds. Nothing draws it yet (screen slice).

**Balance** (`bash tools/survival-balance.sh`, 30 s): a simple player with an average reaction plays from 19:50 to dawn at eight places. Lived, and the mean lowest health, with the
joined zombies and weapons. The sizes stay the original's halves.

| Way | Night 1 | Night 2 | Night 3 | Night 5 |
|---|---|---|---|---|
| Standing still, outside, in a house or in a parked car | 0/8 | 0/8 | 0/8 | 0/8 |
| Bat, outside | 7/8, 60 | 7/8, 53 | 7/8, 45 | 7/8, 46 |
| Bat, in a house | 8/8, 92 | 8/8, 81 | 7/8, 67 | 3/8, 22 |
| Pistol (30 rounds) and bat, outside | 8/8, 97 | 8/8, 85 | 7/8, 79 | 6/8, 49 |

**Cost:** the survival step while a pulse of 40 waited, in town, the camera facing its side: mean 0.005 ms, worst 0.04 ms.

## As built: joined

- **In a car or plane** (`Player::in_reach`): while it stands or crawls (a car under 100 units a second, 11 km/h; a plane that could be left, or is wrecked) zombies get at the player through it, from 18 units farther off. Moving, nothing bites. The dead neither drive, fly nor get in.
- **Hunger and thirst aboard:** both go on in a car, a boat or an aircraft, and a life begun at 08:00 is out of water at 20:00 exactly (arcade; in hardcore at 08:00 the next morning). So 1 to 9 eat, drink and bandage there too (of the weapons only a gun is taken in hand, for the window), food and water are shown under health once below 40, with the
  key that helps, and `objective()` speaks of either below 20 before it speaks of the night. The death screen says what it was (`Needs::end`).
- **The scripted life** (`survivalcheck/src/life.rs`, part of `tools/check-survival.sh`, which `check-all.sh` runs): with keys and buttons it picks up the things at the start, takes food and drink off the furniture until it has supplies, is hungry and thirsty by 17:00, eats and drinks,
  fires a shot that draws a walker, lives through night 1, stands still through night 2, dies, starts again. The same text from rustc, Rattle and Rattle `-O3`. Three things are not played: it is put before each thing (the walk into a house is loot's check), the pistol comes from `give`, and night 2 is brought on by `night`.
- **To play on Windows:** `tools\survive.cmd`.
- **Not there yet:** fuel and damage of cars, saving a life (what is built is saved: "Voxel Build Mode").

## As built: loot

The loot tables and bodies, things on the ground and in houses, and the openable furniture: `survival/src/loot.rs`, `worldlib/src/survive_loot.rs`, `worldlib/src/spots.rs`
(where a thing lies), `worldlib/src/furniture.rs` (the hollow carcasses and fronts), `survivalcheck` (its loot file) and `tools/golden/survival-loot.mjs`
(`survivalcheck golden-loot` printed to a file, then `--file`; tables, lists, search numbers, 2000 room rolls and 1000 body rolls are equal to the JavaScript).
One line in `survivalcheck/src/main.rs` answers `golden-loot`.

**How much.** The chances are per room, as in the original, whose houses have about 4 rooms; the world's have 6.9 on average, so a house here holds about 1.7 times as much.

**Where.** A room is rolled once as the original rolls it (zone `indoors.residential` and the room's row), from a seed of world, house, storey and room; each thing is
rolled into a piece that lists it, else into any piece of the room, else onto the floor. `spots.rs` then lays it down: about seven in ten in the open (tables, counters,
desks, beds, chairs, shelves, the floor; long things leaning on a wall), the rest behind the fronts of a wardrobe, fridge, cupboard, dresser, nightstand, TV stand or
shoe cabinet. Its draws are its own, so the order of visits changes nothing. `E` takes the one thing looked at, else the nearest ahead.

**Opening.** Those eight kinds are hollow where doors work, with doors or drawers that move in 0.3 s; what is behind is drawn and taken only when open. `E` opens with one
noise of radius 220 (half when sneaking) and shuts without one. Which stand open outlives the house; a new life shuts them. Nothing else is searched: the window is for
bodies (1.5 s, twice as long and half as loud when sneaking, one noise a second).

**Edits.** A piece removed or moved by an edit file takes what has not been taken with it; undone, it is back, and what was taken stays taken.

**Differences from the original, on purpose.** Things lie about instead of being in containers; one rolled thing in six lies on the floor of its room (the original: only
in rooms without a container); a bedroom has 8% for a pistol (the original's player always has one, so no table holds it); a life begins with a tin, a bottle and a bat
a few steps ahead. Not ported: the original's sure shotgun in the building nearest the start.

**No item yet, so nothing is given:** pot, potatoSeed, carrotSeed, tomatoSeed, ak, ammo762, ammo556, schoolBag, hikingPack, cap, beanie, jacket, workGloves,
workTrousers, workBoots, riotVisor, riotGloves, riotLegGuards. The rows stay in the tables, so the other chances are the original's. Which food a "food" is comes from
`item::random_food`. Not ported: the yards' wood (`vicinity.residential`), and every zone but the residential one (all walk-in houses are homes).

**Bodies.** `Survival::bodies` (private) answers `loot.bodies`, which nothing fills: joining the foes' bodies means answering from `Foes::bodies` there (`BodyRef { id,
kind, x, y, z }`, `id` never reused in a life).

**For other slices.** `use_prompt` also says `Take all` or `Close` while a window is open; `close_container` also ends a search. A body search and an opening make noise through `foes.noise`
from `loot_step`, which runs after `foes_step`: that must hear the list before clearing it (in wave 0 it clears at its start, so nothing would hear a rummage).

### Wildlife and local supplies

**The animals are off since 27 December 2026** (owner: too much like a cartoon, and good for nothing yet). `Survival` starts with `Wildlife::without_animals()`; berries and mushrooms
grow where they always did. `animals on` in the F1 console brings them back for the rest of the life. What follows describes them as they are when they are on.

**Being drawn anew**, to stand beside the planar people. The deer (`worldlib/src/deer.rs`): a hind, or one time in three a stag, about 105 cm at the withers and a tenth more. One skin
of flat planes runs from the rump to the muzzle, in worn colours. The legs are solved from the hooves, and a hoof that carries stands still on the ground: one after another at a walk, in bounds at full
speed. At two rests out of three it grazes. The fox (`fox.rs`) trots, runs stretched out with its brush behind it and noses along
the ground; the rabbit (`rabbit.rs`) sits on its long hind feet and goes by leaps. All three share the skin, the legs and the steps of `beast.rs`; `survivalcheck wildlife` measures that no planted foot
slides or sinks. `FANG_SKY=animals` pictures them beside a man, or in eight moments of a stride (`worldvk/src/skyscene.rs`; `FANG_ANIMALS=METRES,DEGREES,WHAT,AHEAD`).

In Survival, use `C` to sneak up on wildlife. Deer graze in clearings, rabbits hop away from foxes, and foxes sniff the ground and
give chase. Moving fast or firing a shot scares animals at greater distances. These are ambient animals with no damage or drops.
On a fresh default world, try `tp 21160 -1470` in the F1 console to see a deer or `tp 22263 530` for a fox.

The world seed and chunk coordinates choose a resident and a forage patch independently. Chunks with at least four trees have
a 55% chance of wildlife and a 30% chance of forage. Open country gets 38% and 11%. A built-up chunk has a 20% chance of a rabbit
or fox and no forage. Each chunk gets ten attempts to find enough dry, gently sloped ground clear of obstacles. Mushrooms grow
within 230 game units of a trunk and berries farther away. Press `E` to gather them. A harvested patch stays empty for the rest of the life.

For each food roll in suitable furniture or a kitchen, a 55% chance replaces the food with a local choice. Look for cheese or
pears in fridges, jam or bread in counters and bread or pears on tables. Each room also has a 26% chance to add a supply if it
has matching furniture. Look for soap near plumbing, batteries in TV stands or nightstands, tape in desks or shoe cabinets and
twine in wardrobes, dressers or counters. These four supplies stack in the bag and have no crafting recipes yet.

### Public buildings and compounds

`Seed::civic`, which the survival game turns on (`FANG_CIVIC=1` turns it on without the game), adds public spaces, buildings and compounds
in the manner of a Soviet or Czech small town. Without it nothing changes. `tools/check-civic.sh` finds one of each on the first seed.
Shops, diners, petrol stations, blocks of flats and the barns beside the farmhouses of an island's roads are described in
[buildings.md](buildings.md), the ski lodge in the mountains and its dead cable car in [mountains.md](mountains.md).

- **In towns** (`worldgen/src/civic.rs`), on ordinary lots, at most one of each per settlement and none in a hamlet: a police station
  near the centre, a school on a large lot half way out, a fire station on a through road, and a power station at the edge of towns only.
  Small villages have no police station and no power station.
- **Public spaces** use two spare lots after the services choose theirs. The square favours a central street. Its monument honours
  a foundry worker or space flight. Its fountain is dry, with stained tiers, a crown of idle nozzles or exposed pipes in an
  octagonal pool. A public pump faces the street. The playground favours a quiet
  street near the school. Its rocket slide, swings and roundabout are static scenery. Both lots stay open on the map and from the air.
- **Water points** in the rich look include lever pumps and handwheel standpipes in gardens, clear of gates and drives.
  Larger gardens sometimes have a roofed timber well or an open concrete one in the shed corner. These are static props.
- **Signs** in the rich look carry a star above the Cyrillic town name. Blue street plates follow the grid lines. A red octagon
  marks a stop line, a pedestrian sign marks an uncontrolled crossing, and organic streets have occasional 40 km/h signs. These
  signs are visual cues for the driver.
- **In the country** (`worldgen/src/outposts.rs`): at most one site in a tile of 240 m, on levelled ground clear of towns, roads, lots, lakes,
  airfields and mountains. Lookouts stand in woods, water towers near a settlement. The nuclear station has one candidate tile in every
  32 x 32, so there are 0 to 2 within 6 km of a start; bases, prisons and laboratories number about 1 to 9 of each there.
  On an island every site keeps inland of the beach, and there is exactly one nuclear station (`outposts.rs`: `given`).
- **Sword memorial** is a single figure inspired by *The Motherland Calls*. The generator samples 48 sites near the start and
  favours high, temperate clearings, leaving reserved compounds alone. The sword tip is 90 m above the plaza, including the plinth.
- **The coast** (`worldgen/src/island.rs`): noise of four sizes, 6 km to 250 m, moves the shore in and out: bays, headlands, coves. A
  slower noise gives each stretch its character: cliffs of 27 to 60 m with ledges (they belong to the mountain layer, so towns, roads and
  sites keep off them), beaches, or a sand bar with a shallow lagoon behind it and inlets through it. The small wild islands are cliffs all
  round; the ones with a base have beaches only. `far.frag` computes the same shore for the distant view: change the two together.
- **The hills** (`worldgen/src/upland.rs`): valleys and plateaus up to 130 m high, some 1.5 km from one to the next, under towns, roads and
  houses alike; `terrain::altitude_at` is the ground's base for all who ask, near and far. Towns look for gentle ground in their region, lots
  on steep places stay empty, lakes lie on the valley floors only, and airfields where it is level with no hill beside the circuit. The
  mountains (`relief.rs`) have spurs and side valleys. `survivalcheck` holds all that to four worlds. The small islands and the
  endless continent have no such hills.
- **Small islands** (`worldgen/src/island.rs`: `islet`): up to six round the main one, each there with a chance of 60 %, and one of them, a
  large one, for certain. The large ones (about 3 km across) have a village, an airfield and a military base, the middle ones (about 1 km) a base, the small ones nothing. They are reached by
  air or by boat ("Boats" in water.md), and the large one that is always there by its ferry (landmarks.md).
- **Models**: `worldlib/src/civic.rs` has the buildings (one plan gives the rooms, the doors and the windows, near and far) and
  `worldlib/src/outposts.rs` what stands in the yards: walls, watchtowers, cooling towers, tents, the shooting range.
- **Supplies** (`survive_loot.rs`): each kind has its own, about one thing in two rooms out of three: ammunition, the odd pistol and a rarer submachine gun at the
  police, medicine at the laboratory, field rations, rifle rounds and the odd submachine gun at a base (`civiccheck` counts them).
- **From afar** the buildings have stand-ins (`farhouses.rs`), and everything else of a site (the memorial, water towers, walls, tanks, cooling
  towers) is the chunks' own geometry out to 12 km (`outposts::pieces`, `worldvk/src/landmarks.rs`), each chunk's piece drawn while that chunk is not;
  only rods and wires under 30 cm are left out. **Missing**: far versions of a town square's monument; a road to a country site.

## As built: fight

Fists, bat, knife, hatchet, pistol, shotgun and rifle: the weapons whose items exist. `survival/src/weapon.rs` has the rules (the original's numbers; `tools/golden/survival-fight.mjs` compares the table, the pellet fan, the recoil
bloom, the head band and 1500 whole bullets with the JavaScript), `worldlib/src/survive_fight.rs` the step, `worldlib/src/survive_held.rs` the arm poses and the weapons' shapes, built in code.

- A shot is decided on the frame of the click: one ray along the aim from level with the player, stopped by walls, cars, trunks and the ground, and the original's bullet stepping (30 ticks a second) picks the zombie
  and says head or body. No travel time, no falloff. A bullet hurts and pushes (9, a brute 3) but does not stagger; a head shot is 2.5 times and passes a vest. Melee hits the nearest in the arc that no wall covers.
- A held button repeats at the weapon's rate. An empty magazine with rounds in the bag is loaded by the trigger; with none it clicks (`Dry`, again after 0.4 s). Changing the weapon, dying or boarding stops a reload.
- Spread: the shotgun's fan is the original's (flat, 0.30), the rifle's 0.10 from the hip is the original's. Ours: 0.02 from the hip for the pistol and shotgun, 0.04 more walking, 0.10 more sprinting, all halved aimed;
  aimed, standing and rested a shot goes exactly where the cross-hair is. The recoil bloom (the original's numbers, there on automatics only) is on all three guns, and its clock starts when the gun is ready again.
  `Fight::spread_now()` is the cone's half angle in radians, for the screen's cross-hair.
- The submachine gun is ours: 0.75 a round (the pistol 1.05), every 0.09 s, 30 rounds in 2.2 s, 660 units, 0.05 from the hip, on the pistol's 9 mm. It kills a walker in 0.18 s where the pistol takes 0.23,
  but with three rounds for two. Held down, the bloom opens it to 0.08 aimed and 0.21 from the hip within a dozen rounds, so bursts pay. Its magazine leaves the gun with the hand during a reload.
- Unlike the original: a new gun's magazine is empty (wave 0), there is no fist combination (it needs skill levels) and no weapon without an item (spear, club, nail bat, the original's automatics, the bows).
- Later, with `FANG_ARMS` ([arms.md](arms.md)): the original's AK and service rifle, and ours the revolver, sawn-off shotgun, crossbow, machete, fire axe, crowbar and sledgehammer. Their numbers
  are in `weapon.rs`, their loads in `ballistics.rs`, where they are found in `survive_loot.rs` (`place_arms`).
- Seen: right hand and left are turned to the weapon by two-bone IK on top of the clip (`Character::arms`, a `survive_held::Overlay`; off, the figure is posed as before). Aiming in survival looks over the right shoulder
  (`Boom::shoulder`), so that the figure is not in the cross-hair and the gun is seen. Tracer, muzzle flash (a soft glow, and at night a light on what is round it that fades slowly, so that a burst does not flicker: `worldvk/src/shotdraw.rs`; in the plain look, and with `FANG_REDUCE_FLASHES=1`, a star of `MAT_LAMP + MAT_LIT` that lights nothing), dust on a wall, a dark fleck on a hit zombie.
- From the default camera a thrust, a punch and the middle of a swing are partly behind the figure's back.

Checks: `bash tools/wsl.sh EXAMPLES=survivalcheck tools/build-rustc.sh`, run `build/survivalcheck-rustc` in the WSL distro; with `golden-fight` as its argument it also prints what the golden script reads
(`node tools/golden/survival-fight.mjs --compare FILE`). Not run: the Rattle compiler.

## As built: dashboards

`world/worldvk/src/dash.rs`, drawn by `screen.rs` in place of the speed (and height) numbers, only with the look on. Dark see-through dials in the two bottom corners, sized by the frame's height; the middle of the view stays free in the chase and cockpit
cameras. The menu brings the numbers back; that, or the look off, gives the same pictures byte for byte as before. Tab's text and the STALL, parking brake and CRASHED words are as they were.

- **Car:** speedometer to 70 km/h (a sedan reaches it, a pickup 58; to 90 in a police car) with needle and number; rev gauge with a made-up gear (R, N, 1 to 4, changed up at 15, 27 and 39 km/h in a sedan) and revs from speed and pedal; lamps for the handbrake and the head lamps (lit when `daylight.rs` has its lamps on,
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

## As built: foes

The zombies are the original's: minds (idle, wander, investigate, chase, hunt), the wind-up and lunge, walls, doors and stairs, residents per chunk, bodies, being run over. Rules in `survival/{foe,senses}.rs`, glue in `worldlib/src/survive_foes.rs`,
checks in `survivalcheck/src/foes.rs`; `tools/golden/survival-foes.mjs` compares senses, minds and tables with the JavaScript (`survivalcheck golden`; 28882 cases, all agree).

- **A life starts with nobody within 600 units** (wave 0 put ten walkers in front). Checks that want somebody at hand call `crate::foes::hunters(&mut g)`; in the game's own terms that is `Survival::foes_hunters(world, x, y, yaw, count)`.
- **Residents** are a pure function of the seed, the chunk and the place the life began: numbers by the settlement (see "Who lives where"), planned when a chunk comes within 3 of the player, put into the world only where he cannot see it
  (never within 300; within 1900 not in front of the camera with a free line), put away 4 chunks off as they are. At most 90 by day and 60 at night are in the world, so that the pack finds room under `AWAKE_CAP`; a quarter of that is held
  for residents of houses, whose rooms come later than the streets. The killed stay dead. Past 1900 units a resident may appear in open view. What is left of a pack after dawn is kept like the residents.
- **Who lives where** (`foe.rs`: `in_settlement`, `in_country`; the owner, 27 December 2026: too many zombies in the wild, which is not DayZ's way, and their number should go with the size of the place). ZombieGame's numbers had 150 to a square
  kilometre of open country, eight round every lone house, and as many to a street in a hamlet as in a town. Now a settlement's chunks have (size - 1) x 0.08 of them, so the smallest hamlets have 8 % and the largest towns 64 %; a lone house or an
  airfield's building has one or two about it, each building of a base, prison, laboratory or power station five, the wild three to a square kilometre. Averages over the default island, from `manycheck census towns` and `census country`:

  | | Houses | Zombies before | now |
  |---|---|---|---|
  | Hamlet, size 2 and 3 | 8, 23 | 49, 109 | 4, 18 |
  | Village, 4 to 6 | 25, 51, 74 | 145, 249, 343 | 32, 79, 138 |
  | Town, 7 to 9 | 94, 128, 163 | 454, 582, 732 | 221, 323, 466 |
  | A square kilometre of the wild | | 152 | 2 |

  A large town had more than the 90 that may be up at once, so it feels much as it did. A server has the same rule. Zombie Royale keeps the old numbers ([modes.md](modes.md)). In arcade the director still sends its bands and hordes, wherever the player is.
- **Numbers are never used twice in a life** (spawned ones count up, residents carry their chunk and place in the high half).
- **Noises** are answered by the first `foes_step` that sees them, then cleared, so one made later in a step (a shot, a search) is heard in the next.
- **Eyes** look every 0.2 s, spread over the steps, range and cone before the ray.
- One that makes no headway for 8 s gives up for 5 s (the night's pack never, and nobody while it sees the player).
- **Ways through houses** are not a general route finder: the outer door that makes the shortest way, round the corners to it, inside by a small graph per storey (the inner doorways, the free ends of walls and stair rails and the ends of the stairs, made once), by the stairs from storey to storey, and round the piece of furniture that is next in the way.
  Furniture is not in it. A hunter came from behind the house to the player inside in 11 of 13 houses in 30 s (the other two ended in his room, about 100 off, against furniture) and up the stair in 2 of 2.
- **Nobody is a statue.** One that stops finishes its stride (`Zombie::legs`) and then stands about in `POSE_IDLE`, 40 shared poses of a sway made on top of the idle clip, whose own breath is too small to see. Those over 2000 units off
  notice nothing, as in the original, but stroll like the near ones (`foe_far`, with dice of its own, so that nobody else's change); those in houses stay put, their rooms may not be loaded.
- **Ragdolls** (`ragdoll.rs`): whoever a car hits or anything kills becomes a `Doll`, 15 points on sticks stepped 180 times a second against the ground, walls, trunks, parked cars and the driven car (two boxes: bonnet and cabin), at rest after two
  to five seconds. It starts from the bones the figure had in the frame before (`Onslaught::figure_bones`), so nothing jumps, and the zombie's place follows it: the dead are searched where they lie. One that lives through a knock gets up from
  how it lies in `GET_UP_SECONDS`, once it has stopped rolling. Up to 72 at once, each with a bucket of its own in the drawer (`DOLLS`), skinned again only while it moves; past that the one dead longest falls back to the shared death pose.
  The bones always have the zombie's own build (`zombie_look`), also in the plain styles that draw everybody alike: the fall must not depend on how it is drawn. There a body changes size by a few percent when it is hit.
- **Car:** hurt as `sim/vehicles.js`; how far they go is the ragdoll's business (`car_push` and `car_throw` are kept for the comparison only: used as they were, they moved the body the whole way in one frame). About 10 m at 48 km/h, 15 m at 65. The car keeps 0.9 of its speed per zombie hit (`foe::CAR_SLOWING`; the original does not slow it, only dents it, which Fang has not). `Step` only reads the cars, so the step leaves
  `foes.car_drag` and `Game::update_horde` applies it.

For other slices: `foes.bodies(&mut Vec<Body>)` (id, kind, place, seconds left; at most 60 lie, 120 s), `foes.waiting(&mut Vec<Zombie>)`, `senses::{think, Brain}`, `foe::{habitat, resident_count, car_damage, car_push, car_throw}`.

Cost of the whole `Survival::step` (`survivalcheck stress`, twice, others building on the machine): 150 awake, 120 of them hunting a player indoors, mean 0.09 to 0.11 ms, 99th percentile 0.27 to 0.32 ms, worst 0.84 ms; travelling across country
(chunks planned, residents coming and going) worst 0.09 ms; a shot that 120 idle ones must each cast a line for, worst 0.51 ms in that step.
With ragdolls (three runs, 60 steps a second): 10 bodies falling at once, mean 0.15 to 0.16 ms, worst step 0.29 ms; 40 at once, mean 0.45 to 0.51 ms, worst 1.16 ms. A body at rest is not stepped.

Not there: soldiers (no army bases) and police garrisons (no stations; police are only the 1.5 % roll), brutes (off, as in the original), planked windows, lake chunks as their own habitat (water just takes no resident), zombies breaking anything.
Shared files touched: `worldlib/src/game.rs` (the car's drag after the step), `survivalcheck/src/main.rs` (`foes::modes()`), `survivalcheck/src/fight.rs` (two calls of `foes::hunters`). The Rattle compiler and the proofs were not run.

## Doors

`survival/src/door.rs` (rules, from ZombieGame's structure-attack.js, damage-stage.js and door-reach.js), `worldlib/src/survive_doors.rs` (glue), `worldlib/src/doors.rs`
(the doors: see "Doors that work" in houses.md); checks in `survivalcheck/src/doors.rs`.

- Every door is shut when a life begins. E opens and shuts the one in front of the player, within 70 of its middle and in a clear line; it competes with what E would
  take or search, and the nearer and more in front wins. A door swings for 0.3 s; what it stops changes at once. It does not shut on anybody ("Doorway blocked").
- A zombie that chases or hunts and is up against a shut door for 1 s beats on it: 1 of its 6 points every 2 s (a feral every 3 s), so a walker is through after about
  11 s and several are faster. Others leave doors alone. Each blow is heard 300 units away, and a hunt does not run out while the player is within 600.
- Events: `Door` (1 open, 0 shut), `DoorHit`, `DoorBroken`.
- The numbers and the timing of the blows are compared with the original by `tools/golden/survival-foes.mjs`. Different on purpose: front doors are single, 42 wide
  (the plan has double ones), and the player can beat a door down (see "Breaking things").
- **Not there:** boarding up windows, zombies that open one. Barring and nailing up again: see below.

## As built: the map

M opens and closes it (`worldvk/src/map.rs`: keys and drawing; `worldlib/src/worldmap.rs`: what is on it), on foot, in a car and in the air, in survival and without it, with the richer look. It began as the map of the town-names slice, which has the names.

- **What it shows** is asked of the functions the world is made of, so it is true: the road lattice or the organic towns' plans, the houses, the lakes, the runways, woods, biomes and mountains, and the names of the towns, of the places an island has one of and of its ski lodge ([landmarks.md](landmarks.md)). It does not show police stations, bases and the like: those are for finding (or for a better map).
- **Five zooms**, 1.5 to 32 km across, by the wheel or - and +. Houses and true shores to 4 km, streets to 8 km, runways and lakes to 16 km. The left button drags. The view glides from one zoom to the next in about a third of a second (`MapView::half`, by the frame's `dt`), and the pointer's place, the drag and the scale go with it.
- **Never empty.** A new sheet has a rough ground over all of it from its first step on (`worldmap.rs`, `ROUGH`), drawn under the last sheet until the new one is finished. The last sheet of every zoom is kept, also a half-made one, and while the view needs nothing the sheets for the other zooms are made (on the endless continent only those without streets), so that zooming out usually finds its map ready.
- **The world goes on.** One walks and drives with it open, but the mouse buttons and the wheel are the map's (`MapView::for_game` takes them out of the input before the game sees it). The bars, the red edge, the weapon and the plane's warnings stay on the screen. In a car or a plane the map is smaller and at the top, clear of the instruments. The bag takes its place, and the dead have none.
- **Two items to be.** `Survival::map` (without it M does nothing) and `Survival::gps` (the arrow, the nearest town in the title, the map following the player; without it the map stays where it was dragged to, at first round the start). Both are true for everybody now; making them items means setting them from the bag. `FANG_SURVHUD_DEMO=nomap` and `nogps` show the game without.
- **Cost.** A sheet half as large again as the view is made in counted steps over 30 to 130 frames; the runways are added after that at the pace the world places them. Measured on the endless continent, before the island, in two runs of 640 frames over all five zooms (rustc build, 1280x720): on average 0.3 to 2 ms a frame while a sheet is made, 95 of 100 frames under 6.3 ms, single frames up to 13 ms and one of 28 ms; nothing once it is done (since the sheets for the other zooms are made ahead: once those are, too). Drawing it is 0.2 to 0.7 ms a frame on average, with single frames up to 14 ms. On the island with its islets the ground takes 2 to 3 ms a frame for its ten frames. Gliding and making ahead took the work with the map open from 10.7 to 15.1 million instructions a frame (160 frames, two zooms out); closed it costs nothing.
- **Checks:** `bash tools/check-map.sh` (keys, mouse, bag, death, no map, no GPS, every zoom).
- **The island.** The sea and the beach are in the ground's colours, the shore is a line through the cells of the ground with land and sea at their corners, so it follows bays, lagoons and islets; lots on the beach are left out as the world does it.
- **Edit mode** (F2) rests while the map is open, as it does with the console: the mouse is the map's.
- **Not there:** marks of one's own.
## Our own additions: more excitement

**Survival is two modes since 24 December 2026** ([modes.md](modes.md)): all of this is in Survival Arcade. Hardcore Survival has nobody who is sent, no crates, no rewards, no mercy, no pointers, and the original's slower zombies.

None of this is ZombieGame's, and none of it changes a row of the tables that the golden checks compare. Checks: `survivalcheck/src/{director,thrill,lens}.rs`. The console's
`band`, `brute`, `horde`, `crate`, `stalker` and `tp wardrobe` bring each thing about at once.

**Who comes**

- **The director** (`survive_director.rs`) counts the seconds in which nobody is after the player and then sends a band from out of sight, with a howl and a line that says from which side: one walker first, later up
  to seven, at night at most three beside the pack. In a car larger ones come from ahead. Before a band reaches a house somebody is heard to walk round it. Whom it sends knows where the player is for the way there.
- **A horde** once a night and after every few bands by day; the one of the night is 0.6 of the size, since the pack comes as well. **A brute** with every third band and at the head of every horde but the first: it cannot be shoved, runs at the player from some way off and is winded after it.
- **The one that follows** (`survive_stalk.rs`): a single feral that keeps about 14 m off, stands still when it is looked at, slips away, and comes when the player's back has been turned for some ten seconds. Four times seen it stops
  hiding. Its eyes glow in the dark, on its head as it is drawn, and no larger than eyes when it is near; not in a lit room by day. It leaves a medkit. It does not count as somebody after the player, or it would keep the bands off.
- **Houses** (`survive_haunt.rs`): somebody may be out of sight in one that looks empty, shifts his feet, and comes after a while; some play dead. Two are on duty in every police station.
- Zombies are faster than the original's (walkers 98 plus or minus 22, ferals 172), more of them are ferals, and the cry of one that notices the player brings those near by.

**What the player can do about it**

- **Doors:** B bars a shut one from the inside in 2 s (9 points more than its 6) and nails it up again three times (4 points each). The screen tells which door is being beaten and how long it holds. The door E and B are about has four white corners round it, and the words say on which side it is; of two in reach the one being beaten comes first, unless one looks straight at the other.
- **Windows** (`survive_window.rs`): the jump key goes out through one, and in from the street on the ground floor where nothing stands behind it. More than 2 m down costs health, never the last of it; the glass is heard 19 m off. Neither way on the ground floor of a police station. A window wall of one's own is climbed through both ways ([player-building.md](player-building.md)).
- **Wardrobes** (`survive_hide.rs`): B hides in one. Hunters lose the trail unless they saw it; after 45 s one that stands close smells the player.
- **V** shoves: the nearest falls, the others reel. It costs stamina.
- **Fire bottles** (`survive_fire.rs`): a fire of 14 s, and whoever is touched by it burns on for 5 s.
- **Police cars:** Q is the siren, which calls everybody; left on, it draws them for 25 s more. Cars go through fences, benches and posts, and above 250 units a second through street lamps, trees and sheds
  (`Cars::smash`, `World::break_things`: removals like the editor's, so they stay down). A tree falls to the side it stood on, 70 degrees off the car's way, so that the car does not run into it.
- **Mercy:** in the first minute of a first life bites do 0.6; below 32 health 0.7, and the first that takes the player below it is not followed by another for 2.2 s, once in 40 s; in a car 0.45.

**Breaking things** (rules: `survival/src/breaking.rs`; walls: `breakwall.rs`; blows, bullets and what is left behind: `survive_break.rs`; furniture and doors: `wreck.rs`; checks: `survivalcheck breaking` and `wreck`)

- A blow that meets no zombie goes into what is under the crosshair, else into what is straight ahead, else into a post or a trunk a little to the side. Blows of the hatchet: fence and hedge 2, post 4, shed 6,
  lamp 14, tree 8 times its size (0.6 to 2.5); of a home's walls siding 5, plaster 8, brick 16 a piece, inner walls 4, windows 1; concrete 20, a car 26, a rock 16 times its size (0.5 to 2.5); a door 5, barred 13; wooden furniture
  2 to 7, a sofa 6, a bath 8, a fridge or stove 12. The bat is worse at wood and better at lamps; fists get through hedges, fences, windows and, in 20 blows,
  inner walls; a knife is no better. The screen names what is struck, with what is left of it, or says that it is too hard. Bullets chip walls and trees and break nothing else.
- **A wall breaks in pieces** about 40 wide and 33 high, or the whole of it under or over a window, and the window goes with the wall round it. Corners, the sides of doorways and the ends of other walls stay as
  posts. A broken piece is a hole like a doorway's (`WallHole` in `Doors::holes`, by the house's lot): sight, shots, the camera and walkers go through it, and two pieces over each other are a way for zombies too. The house's chunk
  is made again, about 5 ms in the check. From afar a closed house has a dark patch there. Out of a hole upstairs one falls, and more than 90 units (2.7 m) hurts.
- **Public buildings** break in the same way, and what hangs on the outside (bands, signs, gates) is cut with the wall behind it (`breakwall::cut_out`). Buildings of the airfields (`sites.rs`) do not.
- **Furniture** goes as a whole, with what stands on it (`Doors::wrecks`, by the house's lot and the piece's place); what lay on or in it falls to the floor. A level blow that would meet nothing goes down to low furniture. **Doors** take the
  player's blows as they take the zombies', and the bars hold as they do then; the gates of hangars and barns do not break. Bullets do neither any harm. **Cars** are taken apart for scrap and cloth; **rocks** leave nothing.
- **What is left:** wood, nails or scrap on the ground. Lamps fall away from the player. A blow is heard 300 units away, a piece that breaks 480, a large tree up to 1200.
- **Trees fall and stay** (rules: `survival/src/timber.rs`; where a log lies: `logs.rs`; whom and what it hits, chopping: `survive_timber.rs`; walking over it: `logwalk.rs`; checks: `survivalcheck timber logs treesounds`; the reasons: [destruction.md](destruction.md)).
  In the last quarter of its strength it creaks with every blow. Then it goes over, away from the last blow, in 1.3 s (3 m) to 4.7 s (30 m), until something holds it: the ground, a roof, a rock, a cube. Under the trunk a zombie is dead, a brute loses half, a person 60 of
  100 (20 in a car); under the crown a person 15, and a zombie reels. A roof or a cube over one's head keeps it off. Up to six fences, posts, lamps or sheds under it go, up to three pieces of the top row of a wall it leans on (brick loses half, concrete nothing), and a cube that
  holds it loses half; when what it leant on is gone it falls on, and hits again. The log is chopped in 2 to 8 lengths, a hatchet 2 blows each, and leaves about three blows' worth a piece of wood; what hangs in the air goes with the length one cuts. The stump stays.
  On foot one clambers over the trunk at 0.4 of one's speed and goes through the crown at 0.6, zombies too; vehicles are stopped, and shots that go low.
- **Houses come down** (rules: `survival/src/collapse.rs`; the reasons and what was built: [destruction.md](destruction.md)) when too little of the ground floor's outer walls is left: under 60 % of the columns it groans, under 40 %, or with two whole sides open, it cracks for 4 s and falls. Who is in it loses 80 of 100, a zombie dies, who is within 60 units outside loses 20. The rubble stays: stubs of
  the corners, a heap one clambers over at 0.6 of one's speed, a third of what lay in the furniture and half of what was built there. The end screen says what killed one: a tree, a house, fire, a fall, somebody, or the zombies.
- **How long:** a new life has whole walls, doors and furniture, but not round what the player has built ("Voxel Build Mode", below); cars all stand where they were parked again, there too. Trees, rocks, fences and lamps stay down until the game is closed (removals like the editor's, at most 4000 edits; after that such things no longer break), and so do the logs: at most 120, then the farthest goes. Near what the player has built a log is kept with the base (a line `log`).
- With nothing broken every picture, fingerprint and tape is as before.
- **Not there:** the buildings of the airfields, the walls of the wrecked ship and the lighthouse, boats and aircraft, the barn's bales and posts; zombies that break walls; upper storeys and roofs that come down by themselves; upper-floor holes as a way for
  zombies; anything online (slice 6 of `multiplayer.md`).

**Voxel Build Mode** (rules: `survival/src/building.rs`; the blocks: `blocks.rs`; placing them, and zombies at them: `survive_build.rs`; check: `survivalcheck building`)

- **Where:** in arcade, not in hardcore (`voxel_build` in [modes.md](modes.md)); `FANG_VOXEL_BUILD=0` or `1` says otherwise.
- **T** begins and ends it. A frame shows where the next block goes, red where it cannot; the left button places, held or clicked, the right one takes back, the wheel or R changes the kind. Any number key ends it too.
- Blocks are 40 units (1.2 m) each way: a wooden one and a flight of stairs cost 1 wood, a metal one 2 scrap. At most 1500 in a world. Taking one back gives all of that, unless less than half of its strength is left.
- **Where it goes:** against the side of the block looked at, within 130 units of the chest; on top of that one where the player stands in the way; else on the ground, in line with a block within 140 units, or with a house. Before a doorway or a hole in
  a wall it goes into the opening (behind a shut door), so that two close it. Not into an aircraft that waits there, nor
  where it would crash one that starts up. Its foot is made down to the ground. Nothing needs holding up, and nothing falls when what is under it goes. Looked down at, a block under the feet raises the player: there is no jump.
- **What it stops:** walkers, zombies, sight, shots, the camera, cars, boats, aircraft and the fallen. A flight is walked as a slope from its foot and is a wall from the side. Off a block one falls in time, and more than 90 units hurts.
- **Roofs:** from a block that is high enough one steps onto the roof of a house, walks over it and falls off its edge; a roof more than a step higher keeps one out. (Only of houses that are open near by; a closed one pushes walkers aside, as before.) A roof that a ladder leads to has an edge that holds (`ladders.md`), and no block is put in a ladder's way.
- **Zombies** that a block keeps from somebody look for a way round for two seconds in all, then beat on it as on a door: a walker is through wood in about 20 s, a brute in 12; metal bears four times as much. The hatchet needs 3 blows for wood, 18 for metal.
- **How long:** for good. In a new life the base is still there, and round it (36 m from any block) everything as it was left: walls, doors, furniture, and what lies on the ground, garments with all that is in them (cars go back to where they were parked); the rest of the world is whole again
  (`keep.rs`; check: `survivalcheck keep`). The bag is not kept, so put down what is to last. The same is written every 5 s, when it has changed, to `fang-base.txt` beside the settings file (`worldvk/src/basefile.rs`;
  `FANG_BASE=FILE` names another, `none` none), and is there when the game is started again. It has a part for each world: another seed or island does not touch it. The file before the last writing stays as `.old`.
  Without a settings file (scripts, checks) nothing is read or written unless `FANG_BASE` is set. A tape has the base it began with in its head (`base` lines) and reads no file.
- Blocks are in the fingerprint and in a tape's end only where there are any; with none everything is as before.
- **Not there:** the gamepad and online play; the bag, the day and the player after the game was closed; doors and windows to build; fire does not burn wood blocks; zombies' ways through houses do not know of blocks (they come up against them and beat).

**What there is to gain**

- **Supply crates** (`survive_crate.rs`) come down in front of the player with a red flare, by day and between 21:30 and 03:00; ten kills in a row bring one, ten road kills in a row rounds from the bonnet, every third kill in a row a second wind.
- Every life finds other things.
- The line under the clock points to a crate (the radio tower's answer before others), the nearest front door, the nearest car and, from a police car, the thickest crowd.

**How it looks and sounds** (`worldvk/src/daylight.rs`, `fangvk/shaders/night.glsl`, only in survival)

- The power is out: no street lamps or lit windows, rooms nearly black at night, a narrow torch. Without it the eyes get used to the dark. Days are clear unless the weather says otherwise; some nights have mist on the low ground until half past nine in the morning (`weather.md`, "As built: mist") (thin from above, so that a pilot finds the way by the ground at dusk and at night)
  (where the weather of `weather.md` is on, that decides the sky and the haze instead).
- Fires, flares, the siren's light bar and burning zombies are lamps in the night's block: a lamp's w is above 0 for a street lamp, below 0 for a porch, 2 and up red, 4 and up blue, 6 and up fire. The siren's light changes slowly
  (3.2 times a second) for the sake of people whom flashes harm; keep it so.
- What stands between the camera and the player is seen through; a zombie right before the lens is not drawn; when the camera is squeezed against the player's back the player is not drawn.
- **What B and E are about** is what the camera looks at (`doorways::AHEAD`, 53 degrees to a side), not what the figure still faces: B bars a door, E takes bars off and the jump key goes out of a window only so. A door beside one that is ahead does not
  come first because it is being beaten on, unless one looks that way too. Check: `survivalcheck lens`.

**How it was measured.** Four personas (sonnet agents: one wants action, one is casual, one plays survival games, one horror) played each version for two parts of about 100 s, saw only pictures and the names of what is heard, and gave marks. The same version gets
marks that differ by about 1, so only large differences mean something. `tools/survival-balance.sh` plays whole nights by itself and says how many are lived through.

**Aiming down the sights, a scope that works and bullets that fly since 25 December 2026** ([aiming.md](aiming.md)): what is said above about a shot (one ray, on the frame of the click, exactly where the cross-hair is) holds without advanced ballistics, which is how Arcade starts.
