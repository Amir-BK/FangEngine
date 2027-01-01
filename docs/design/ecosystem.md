# Island Ecosystem

The island already has three planar-mesh animals (`deer`, `fox`, `rabbit`) drawn on `worldlib/src/beast.rs`, GPU bird flocks (`worldvk/src/birds.rs`), campfires, crafting supplies (`TWINE`, `WOOD`), stealth weapons, weather, day/night, and zombie senses. This document describes turning those pieces into a living island ecosystem across five waves.

## Species

| Species | Group | Habitat | Behaviour |
|---|---|---|---|
| **Deer** (`DEER`) | Herds of 2–4 (first ~50% stag, rest hinds) | Woods, uplands, open meadows, occasional swamp | Grazes at dawn/dusk; shelters near home/trees at night and in heavy rain; herd shares alarm and stampedes together; flees wolves, zombies, gunfire, and un-stealthy players |
| **Fox** (`FOX`) | Solitary or pair | Meadows, woods, swamps, town edges | Peaks at dusk/night; stalks and kills rabbits; scavenges fresh carcasses; flees wolves, zombies, campfires, and gunfire |
| **Rabbit** (`RABBIT`) | Warrens of 2–3 | Meadows, wood edges, town edges | Active day/dawn/dusk; hugs cover in night/heavy rain; bolts from foxes, wolves, zombies, and players; warren shares alarm |
| **Wolf** (`WOLF`) | Packs of 2–4 | Deep woods, uplands, mountains (never built-up town chunks) | Peaks at dusk/night; hunts deer, foxes, and rabbits as a pack and feeds at kills; howls at dusk; fears lit campfires and gunfire; stalks lone or wounded players when close or after dusk |
| **Wild boar** (`BOAR`) | Sounders of 1–3 | Woods and swamps (never built-up town chunks) | Roots near berries and mushrooms; tolerates rain; flees wolves and gunfire; charges players who approach un-sneaking or wound it |
| **Crow** (`CROW`) | Flocks of 3–6 | Everywhere | Daytime flier; dynamically climbs and orbits overhead above fresh animal carcasses and zombie body clusters; flushes noisily on sprinting players, shots, wolves, or zombies |

**What it takes to kill one.** Animals have health on the scale of people (deer 65, wolf 55, boar 80), while the damage of weapons is made for zombies (a walker has 2.1), so a hit is
turned into theirs as it is for people (`npc::harm`, `Mode::flesh`: 18 in arcade, 26 in hardcore). A rifle kills a deer with one shot in the body, a pistol with four, a knife with four blows; a boar
takes one or two more. Until 31 December 2026 the numbers went in as they were, and a deer took sixteen rifle shots. Check: `hunt` of `survivalcheck`.

## Waves

1. **Wave 1 — Rules and models:** Pure deterministic `survival::fauna` rules (species stats, activity rhythms, posture/rain sight scaling, predation/fear matrix, campfire fear, depletion, dressing/cooking/snare helpers); new planar models `wolf.rs`, `boar.rs`, `crow.rs` on `beast.rs`; carcass pose in `animal.rs`; stride and draw checks in `survivalcheck wildlife`.
2. **Wave 2 — Living food web:** Habitat-driven group spawning with local depletion; herd/pack cohesion and shared alarm; daily and weather rhythms; real predation and carcass decay; campfire deterrence; circling and flushing crows; wildlife–zombie distraction, attacks, and noise pulses; animals turned **on** by default in Survival.
3. **Wave 3 — Hunting, dressing, cooking, snares:** Projectiles and melee hit animals; field-dressing carcasses for `RAW_MEAT` and `PELT`; cooking `COOKED_MEAT` at `PROP_CAMPFIRE`; craftable `PROP_SNARE` (`WOOD` + `TWINE`) and pelt recipes; proved `gamerules` updates.
4. **Wave 4 — Procedural sound:** `fangsynth` patch (`sounds/fauna.patch`) and `survive_sounds.rs` cues for stag barks, wolf howls, boar charges, fox yips, crow caws/flushes, and hooves.
5. **Wave 5 — Multiplayer sync:** Proved `wire` (`Tell::Fauna`, `Ask::Dress`), shared `worldlib/src/fauna_sim.rs`, `worldserver`, `netplay`, and `worldvk/src/online.rs`.

## Invariants

- Determinism: no clock, no hash-map iteration order, all random streams derived from world seed, chunk coordinates, and entity id (`wrapping_*`).
- Safety for existing gameplay: wolves and boars never spawn inside built-up (`houses > 0`) chunks; only `Idle`, `Wander`, or `Investigate` zombies turn toward wildlife.
- Cost: active animal cap is `96`, all neighbour queries are bounded, and zero heap allocations happen inside per-animal inner loops.
- Default non-survival frames stay byte-identical.

## As built: Waves 1–4

- **Waves 1–2 (`05b76496`):** `survival::fauna`, planar models (`wolf.rs`, `boar.rs`, `crow.rs`), carcass pose (`animal.rs`), living food web (`wildlife.rs`), animals ON by default in Survival, `Blow::Animal`, and `Foes::notice_wildlife` for `Idle`/`Wander`/`Investigate` outdoor zombies.
- **Wave 3:** Added items `RAW_MEAT` (91), `COOKED_MEAT` (92), `PELT` (93) (`item::COUNT = 94`) with proved `gamerules` sizes/stacks and 3D shapes/inventory views; `needs::consume` applies `heal` on food so cooked meat heals `10.0`. Added `PROP_SNARE` (recipe `16`, `WOOD` + `TWINE`, snaps on live rabbits or passive roll away from player) and pelt recipes `17` (`pelt_jacket`) and `18` (`pelt_pack`) while preserving recipe IDs `0..15` (`PIPE = 15`). Added `Wildlife::ray_hit` / `melee_hit` / `carcass_near`, `Survival::hurt_animal` wired into `pellet`, `strike`, and `round_step` (with crossbow bolt recovery), field-dressing carcasses (faster with knife/hatchet/machete), and campfire cooking (`RAW_MEAT` → `COOKED_MEAT` with zombie noise lure).
- **Wave 4:** Added procedural `fangsynth` patch `sounds/fauna.patch` & `sounds/fauna.presets` (`stag`, `fox`, `wolf`, `boar`, `crow`, `sizzle`), registered in `worldvk/src/sound.rs` (`PATCHES: [&str; 28]`), and wired `EventKind::{AnimalCall, AnimalHit, AnimalDied, AnimalDressed, MeatCooked, SnareSprung}` in `survive_sounds.rs`.
- **Wave 5:** Added proved `wire` messages (`Ask::Dress` tag `15`, `Tell::Fauna` tag `23`, `Beast` 14 bytes, `BEASTS_MOST = 256`, `PROTOCOL = 17`), stripped to `wire_rs`, and mirrored in `netcheck/src/wires.rt`. Added `worldlib/src/fauna_sim.rs` (whole-number server wrapper) and `worldlib/src/flock.rs` (client interpolator), `worldserver/src/fauna.rt` (with `fauna-impl-Fauna-told` loop invariant in `worldserver/proofs/Invariants.antt`), wired `Fauna` into `worldserver/src/island.rt` (`Work::Dress` with `carry::give` and `Owed` overflow, strike, step) and `worldserver/src/main.rt` (15 Hz `Tell::Fauna`), added `Wish::Dress` in `worldlib/src/led.rs`, integrated `Flock` into `netplay` and `worldvk/src/online.rs` (draw, `E` dress, prompt), and updated `worldserver/talk.mjs`, `check.mjs`, and `README.md`.
- **Animals among several players (30 December 2026):** as built, a server's animals lived round the first player of its list only, and what bit had no effect. Now `Wildlife::step_among` takes all the players: animals are laid out round each, each animal minds the nearest one it can get at, and of the 512 that there are at the most everybody has an equal part (96 for up to five players, 32 each for sixteen). `step_eco` is the same for one player, whose animals are those of before. Whom a zombie cannot get hold of (in a car, only just arrived) an animal leaves alone, too. **A bite** goes by the rule of the zombies' stand-in ([multiplayer.md](multiplayer.md), "The stand-in") until slice 5 brings wounds: the wolf or boar stands and draws back for 0.8 s, and if it can still reach the player then, on the same floor and with nothing between, the player wakes elsewhere with everything they had (`Tell::Moved` 4). Checked in `survivalcheck wildlife`.
