# Sound: patches that agents write and people tune

Status: steps 1 and 3 are built ("As built" at the end); the owner listened to both on 2026-12-22 and says they sound good.
Step 4 is built from the synthesiser alone; the owner says that is fine for now (2026-12-22), groans too, and it keeps the game small. So no
recordings and no `sample` block for the time being. Step 2 is a proposal.

Fang can already play blips: `rattlib/src/synth.rs` renders tones and `fangsound` sends mono samples to Windows. It cannot make a sound that
follows the game (an engine, wind, tyres), has no filters and no position, and the world (`worldvk`) is silent. This adds that.

## The idea, and what it takes from MetaSounds

From MetaSounds: a sound is a graph with typed inputs that the game drives, every playing sound is its own instance, and one graph has
many presets. Left out: the visual node editor. It is the expensive half, an agent cannot use it, and it would be a second way to write
the same thing. Instead there are three things:

1. **A patch**, a short text file: the structure of a sound. Agents mostly write these.
2. **A preset**, a list of knob values for a patch: car, pickup, aeroplane. People mostly turn these.
3. **A bench**, a local page with a slider for every knob. It is generated from the patch, so nobody builds a panel per sound.

Why this is not ChucK again, as far as the notes of ZombieGame show what hurt there (a second language with its own machine, programs that failed
without an error when they grew too long, recompiling during play): a patch is data, not a program. It has no loops, no time, no threads and
no machine to load. Its cost is known before it plays, a mistake is an error with a line number, and it always gives the same samples.

## A patch

The shape, not the letter:

```
patch motor
about  A piston engine heard from outside: cylinders firing into a pipe.

in    rpm        800   rpm   300..8000   smooth 20 ms
in    load       0     0..1              smooth 40 ms     # how far the throttle is open

knob  cylinders  4     1..12             Number of cylinders
knob  rough      0.4   0..1              Uneven firing, strongest at idle
knob  pipe_len   1.9   m     0.3..6      Exhaust length: longer is deeper
knob  box_hz     420   Hz    100..2000   Ring of the body and silencer
knob  breath     0.3   0..1              Intake noise under load

fire  = engine    rpm=rpm load=load cylinders=cylinders uneven=rough
pipe  = tube      in=fire length=pipe_len reflect=0.7
box   = bandpass  in=pipe hz=box_hz q=2
hiss  = noise     seed=1
air   = bandpass  in=hiss*fire hz=900+1800*load q=1
out   = 0.6*pipe + 0.4*box + breath*load*air
```

- **`in`** is what the game drives. **`knob`** is what a person tunes. Both have a unit, a range and a default; a value out of range is a warning.
- **One line, one named step.** A line uses only lines above it, so there are no cycles; blocks that need feedback (a pipe, an echo) have
  it inside. Any named step can be listened to alone.
- **A small fixed set of blocks:** sine, saw, pulse (its width can move), noise, drift (a slow random walk), sample, engine, lowpass, highpass,
  bandpass, tube, echo, envelope, grains (random short bursts: gravel, rain, exhaust pops), drive, limiter. Adding and multiplying are plain
  arithmetic. A new block is Rust code and a decision, not something a patch can do.
- **`sample`** plays a WAV. Synthesis is good at engines, wind, tyres and rain, and poor at groans, voices and guns.

## Agent first, with a person in charge

An agent cannot hear, so every sound can be read:

- `tools/hear.sh motor/pickup` plays **scenarios** (idle, pull away through the gears, lift off, a sweep) without a device and writes a WAV,
  a picture of the spectrum, and text: loudness, eight frequency bands, the pitch found against the firing rate expected, clicks, clipping.
- Two versions are compared the same way: `low band +3 dB at idle, rest unchanged`.
- These numbers catch what is broken, silent, too loud or changed. They do not say that a sound is good. Only listening does.

So a person has the last word, and the files hold it:

- **Bench:** sliders, the scenarios, a car to drive with the keys, A/B between two versions, and a note field. The sound comes from the same Rust code
  as in the game, streamed to the page. There is no second synthesiser in JavaScript.
- **Structure and values are separate files,** so an agent changing a patch and a person turning knobs do not overwrite each other.
- **`keep`** on a preset value means a person set it: agents leave it, and the check fails if one changes it.
- **Approve** stores the measurements of the scenarios beside the preset. A later change to an approved sound fails the check and says what
  moved, as `check-frames.sh` does for pictures, until a person approves it again.
- In the running game a changed file is loaded again without a restart.

## The motor

Two parts, because the car has no engine: `CarState` is speed and steering, matched bit for bit to the original game.

**Drivetrain** (`worldlib/src/drivetrain.rs`, new): speed and throttle in; revs, gear, load, tyre slip and overrun out. It only reads the car.
It starts from ZombieGame's `motor-sim.js` (gears, launch revs, pops when the throttle closes) and adds the dip of the clutch at a change
and engine braking. **The dashboard being built now on `surv-dash` makes up its own gears in `dash.rs`; both must read this one**, or the needle and the
sound disagree. The aeroplane already has `rpm`, `power` and airspeed.

**Voice:** two patches, heard side by side.

- **A, the known one:** ZombieGame's `motor.ck` as a patch: a pulse and a saw at the firing rate through fixed resonances. The owner liked it and
  put it in that game, so it is the mark to beat. It also shows whether the blocks are enough, before anything new depends on them.
- **B, the candidate:** the `engine` block follows the crank and fires each cylinder at its own angle, a little different every time, into a
  `tube`, a real delay with a reflection. The character then comes from numbers a designer knows: cylinders, firing order, exhaust length,
  silencer. It should win on uneven engines, which A can only imitate with a wobble; if it does not, A stays.

| Preset | What it proves |
|---|---|
| car | four even cylinders, the ordinary case |
| pickup | a rough V8: uneven firing must be heard as a burble |
| aeroplane | the An-2's nine-cylinder radial, plus its propeller |

## Where the code goes

- **`fangsynth/`**, a new crate on `fang` only: patch reader, blocks, voices, mixer. No `unsafe`, so the automatic proof should cover it.
  Steps are an enum in a flat list, 64 samples at a time; inputs are eased inside each piece, so nothing steps audibly.
- **Same samples in every build.** The probes compare `exp` and `powf` only to a few decimals, so exp and tanh are written in `fang`, as sin
  is. Each voice has its own seeded random numbers.
- **`fangsound/`** gains stereo and stays the only code that touches the device.
- **Position:** distance, left and right, muffling with distance, Doppler. Needed for a passing aeroplane or a zombie behind you.
- **rattlib stays mono and as it is:** its `audio=` hashes do not move. It may use patches later.
- **Off by default** in the world until approved. Scripted runs stay byte for byte as before.

**Gaps.** Sound is fed from the frame loop 60 ms ahead, so a longer frame is a hole, and a hole in an engine is far more audible than in a blip. The
worst frame measured on native Windows was 22 ms; the 150 to 270 ms stalls in `fangvk/README.md` are the WSL driver, which has no sound anyway.
So: begin on the frame loop, and count gaps (`FANG_SOUND_LOG=1` already prints `ran_dry` and `least_ahead_ms`) in a flight and in a drive through
a town with the look on and night falling, where one hitch is already known. Any gap, and mixing moves to a thread of its own.

**Budget** (targets, not measurements): one engine at most 1% of a core, everything at most 5%. The ChucK motor took 1.9% of a core on this machine.

## Order

| Step | What | Done when |
|---|---|---|
| 1 | `fangsynth`, `hear.sh`, motors A and B with three presets | the owner has listened to A against B and says it is worth going on |
| 2 | the bench: sliders, A/B, keep, approve | the owner retunes the pickup without touching a file |
| 3 | in the world: drivetrain, stereo and position, car, aeroplane, tyres by surface, wind | a drive and a flight with no gap, and unchanged pictures |
| 4 | survival: steps, shots, groans, doors, from `Survival::events` | the scripted night prints a sound for every event |

Step 1 comes first and alone because everything else is worthless if the motor does not sound good.

**Not in this:** music of any kind; anything from ZombieGame's `sfx/` or its ChucK timbre library (not ours; `motor.ck` is); sound output on Linux; reverb per room.

## Open questions

None of them holds up step 1.

1. **Bench or files?** The proposal is the bench. Without it (edit the preset, hear it at once in the game) step 2 mostly disappears, but only
   people comfortable with text files can tune.
2. **Recordings?** Answered for now: none (see the status above). The proposal allowed them. Without them, groans and guns are synthesised and will sound it. This repository is public and holds
   only our own work, so a recording of ours can be committed and one from elsewhere cannot. The Lumina SFX library on this machine allows
   use in games but not passing its sounds on as a library: a local script could fetch them into an ignored folder, as with other outside data.
3. **One synthesiser for the survival game?** `survival.md` (branch `survival`, not merged) plans "Sound of the world" on
   `rattlib/src/synth.rs`, which makes fixed tones and cannot follow an engine or wind. The proposal is that step 4 takes its place.
4. **What hurt about ChucK?** The reading above comes from notes, not from the owner. If it was something else, the patch format should answer that.

## As built: step 1

`bash tools/hear.sh` builds and renders all 18 sounds (two motors, three vehicles, three scenarios; since step 3 also tyres, wind and a pass-by) into `build/hear/`: WAV, spectrum picture and
text. `hear.sh play motor pickup drive`, `... 3000@1` for steady revs and load, `alone=STEP`, `KNOB=VALUE`; `show`, `blocks`, `compare`, `speed`.

- **`fangsynth/`** (`patch.rs` the reader, `voice.rs` the blocks), `sounds/motor.patch` (B), `sounds/motor_old.patch` (A), a `.presets` file each,
  `world/hear`, `worldlib/src/drivetrain.rs`. Nothing in the world or in rattlib uses them yet.
- **Blocks there are:** sine, saw, pulse, noise, drift, lowpass, highpass, bandpass, tube, drive, limiter, grains, engine. Not yet, because no sound
  needed them: sample, echo, envelope (step 4 brought envelope, clock and chance).
- **A is the old motor.** Rendered beside the original `motor.ck` in WebChucK at eight steady states (car and pickup; 750, 3000 and 5000 rpm; open and
  closed throttle) every band agrees within 2.2 dB, most within 1.5, and the band that holds the firing rate within 0.4 (0.7 for the car's idle). Pops were not compared.
  The tyre squeal is left out: tyres get a patch of their own in step 3. The aeroplane has no original.
- **B's V8 burbles because of its layout.** At 1500 rpm and half throttle, what lies between the firing harmonics is 12.0 dB under them; with
  eight cylinders in line it is 41.6 dB under (`rough`, `runners`, `gas` and `valves` at 0). With the pickup's own values it is 8.0 against 13.6:
  there the roughness makes part of the limp too.
- **The same samples** from rustc, Rattle and Rattle `-O3` (`hear.sh --rattle`), and `prove.sh hear` proves memory safety. `hear check`
  feeds it 20 wrong lines and looks for the right message.
- **Cost:** 0.2% of a core for A, 0.7% for B (rustc build, 3000 rpm, 20 s rendered).
- **What no number here says is whether either sounds good.**

Found on the way, for step 3: the car reaches its top speed 1.4 s after the pedal goes down (now 1.7 s in a sedan, 1.2 s in a pickup), so its four gears go by in about a third of a second each.
The sound follows, but it can only be hurried. A softer sound needs a slower car or fewer gears.

The survival design's "Sound of the world" still plans the old `synth.rs`; it should use patches instead.

Not done: `keep` is read and shown, but nothing yet stops a change to such a value (step 2, with approve).

## As built: step 3

`FANG_VK_SOUND=1` in `worldvk` (off by default; `tools\fly.cmd` and `tools\survive.cmd` set it). `tp car` in the console (F1) goes to the nearest parked car.

- **What is heard** is a list made once a frame by `worldlib/src/sounding.rs`, which only reads the game: the driven car's engine and tyres, the
  player's aeroplane and its wheels, the three nearest others within 2.5 km, and the air (a breeze that grows with height, leaves near the
  ground, the rush of speed, less of it all in a house or a cockpit). Parked cars are silent.
- **The mixer** (`fangsynth/src/mix.rs`) starts, moves, fades and ends the voices from that list: loudness as 1/distance, left and right, high
  notes lost with distance, Doppler from the simulated speeds (a camera that jumps does not make one), one limiter for both sides.
- **A thread of its own** has the mixer and the device from the start, instead of the frame loop first: it was as short, and a late frame cannot leave a
  hole. Offscreen there is no thread: a frame mixes its own time, so a scripted run gives the same samples again.
- **Tyres and wind** are `sounds/tyres.patch` (after ZombieGame's `wheels.ck` and `wheel-sim.js`: asphalt, grass, sand, mud, the joints of a road, squeal and scrub) and
  `sounds/wind.patch`. Concrete is not told from asphalt. Loudness was set by the numbers: tyres under the engine, a skid over it.
- **The dials** of the car read the engine that is heard. The car drives exactly as before: nothing reads the drivetrain but dials and sound.
- **Checked:** `tools/hear-world.sh` records a drive, a flight in the cockpit and a take-off seen from the ground with other aeroplanes, and fails on a hole or a click.
  How sharp its eye for clicks is was measured by cutting 5 ms out of recordings at 40 places: about four in five are found. On native Windows in a
  hidden window (so the device got silence, at the same pace): two runs with a drive in them, two flights with `fly.cmd` and everything on, and two runs of
  `survive.cmd` (one with a drive in it), 10 to 22 s each: `ran_dry=0` in all six, never less than 52 ms ahead, while single frames took up to 44 ms.
- **Cost:** at most about 4.3% of a core (five engines, two sets of tyres, two winds), added up from `hear.sh speed`.

At its top speed the car sits at the red line, 5200 rpm, as in the listening test of step 1. If that tires the ear, the last number of `TOPS` in `drivetrain.rs` makes the fourth gear longer.

## As built: step 4

`tools\survive.cmd` has it. Everything is synthesised, with no recordings, so that the groans and guns can be judged before anybody looks for some.

- **A sound that is played once** is a patch with a line `once SECONDS`. (What the place round it hears of it may be another step: `sent = ...`.) Three blocks serve it: `envelope` (attack, hold, decay), `clock` (seconds since the start)
  and `chance` (a number drawn once for every time it is played, so that no two steps are the same). The game gives it a key and an age; the mixer starts it once, ends it by
  itself and never cuts it short unless the game takes it back. 48 voices at most, and it counts what found none.
- **The patches:** `gun` (twelve weapons, outside and in a room), `step` (player, walker, feral; road, grass, wood, sand, mud, water), `door`, `blow`, `handling`, `voice` (walker,
  feral, brute, player), `siren` (a police car), `radio` (the tower's signal), `fire` (petrol that burns; its filters take controls only, so a sound cannot steer them), `timber` (a felled tree: `creak`, `falls`, `down`; its input `size` is the tree's height, 0 for 3 m, 1 for 25 m or more, and `falls_for` the seconds until it lands) and `house` (a house that comes down: `groan`, `cracks`, `falls`; inputs `size`, 0 one storey and 1 three, `wood`, and how long it cracks and falls). `hear play gun shotgun takes DIR` renders four takes and fails on an end that is cut off, on silence and on full scale.
- **When they sound** is in `worldlib/src/survive_sounds.rs`, which only reads the game: `Survival::events`, the phase of the player's and the four nearest zombies' legs
  (a step falls where the foot lands), and a timer per zombie within 60 m for its moans. A voice follows its zombie and stops when that dies. At most four moan and four call out at once.
- **Walls:** what is on the other side of a house wall is dull and at about half the loudness; through an open door or a window it is not.
- **Silent on purpose:** a search that is done, the warnings of the night, its fall, the pack and dawn (the screen tells them; the pack is heard by its zombies), damage by hunger, thirst and bleeding, and the animals, which have no events.
- **Checked** by three more runs of `tools/hear-world.sh`, `walk`, `siege` and `hands`. With `FANG_VK_SOUND_LOG=1` the log has a line for every event, for every sound that begins and for every
  event that is silent, with the reason ("enough of them call out", "the same blow"). A run fails if the numbers do not add up, or if what it is there for did not happen (the places are
  coordinates: when the houses move, new ones have to be found). No sound was without a voice. A car hitting a zombie (`hit_car`) and wading are in no run.
- **Clicks** in these three: where a sound has just begun, a sharp edge is taken for its beginning. That leaves little of the check in a crowd: of 40 cuts of 5 ms in the siege two
  were called faults. The strict runs are the drive, the flight and the fly-by.
- **Cost:** 0.2 to 0.4% of a core for each while it lasts. Added up from `hear.sh speed`: 4% walking among zombies, about 10% at the height of the siege (36 at once), over the 5% aimed at
  above. It is on the sound's own thread. Most of it is voices that are silent already but whose patch lasts longer: ending those early is the first thing to do about it.
  The owner's idea for later: render a few zombie calls once and play them from several places, a little shifted in time and pitch, instead of one voice for each zombie.

## The weather and the rivers

Rain, wind and thunder are three more patches (`rain`, `gale`, `thunder`) and `worldlib/src/weather_sounds.rs`, which adds them to the frame's list; what they do and cost is in [weather.md](weather.md).

Running water is a patch too (`river`, inputs `rapid`, `fall`, `wide`; `worldlib/src/sounding.rs`): the three loudest pieces of river within 260 m, see [flow.md](flow.md).

## A suppressed shot

The preset `hushed` of the `gun` patch (`sounds/gun.presets`): what a shot sounds like through a suppressor, whatever the gun (arms.md, "What is fitted"). About 16 dB under the pistol, with the high band furthest down.

## What carries: shots and blasts from far off

The owner, 28 December 2026: the engine needs better sound propagation, as in ARMA. The first try put a rifle at 1500 m "11 dB over the wind between 500 Hz and 1 kHz"; the owner, at a usual volume, heard three of seven shots. Measured as the ear
does (A-weighted, the loudest 200 ms) all of them stood 3 to 7 dB over the wind, at -40 dB, with most of what they had below 300 Hz, and one's own pistol was 4 dB louder than one's own footstep. The owner: shots in games are never as loud as real ones, there
has to be reverb of the surroundings, and it can only be judged by comparing. So:

- **Late.** Beyond 60 m it is heard as late as sound takes: a rifle 1.5 km off after 4.4 s (`Once::from_afar`).
- **Loud** (`mix::LOUD`, `place_loud`). A shot is 2.4 times its patch; its peaks are bent, not cut (`bend`), and the ceiling no longer lets the crack push down the blast after it (`SEEN_IN`). From 10 m on it loses the same
  number of decibels each time the distance doubles, about 3.2 for a rifle: half of what the inverse square law takes, for the way from a loudspeaker's loudest to the wind is only some 35 dB. So 0.05 is left at the end of its reach: rifles 2500 m, assault rifles 2200, shotguns
  1600, pistols 1100, what goes up 5000, through a suppressor 400. What the place gives back falls off three quarters as sharply (`Loud::rest`), and the air takes the highs (`Loud::air`). See "Falling off" below.
- **The background steps back** (`Mixer::hush`): while something loud rings, wind, rain and rivers are turned down and come back in 0.7 s. That is how a shot is loud without the loudspeaker being it.
- **What the place gives back** (`fangsynth/src/land.rs`): one reverb for the whole mixer, mixed from five kinds of surroundings as ARMA 3 mixes its tails (forest, houses, meadows, interior): open country, woods, house walls, slopes, a room. House walls and rooms have echoes of their
  own, all have a dense rest. `sounding::lie` says how much of each is round the ear, 2.5 times a second. In a room steps, doors and blows ring too; out of doors only what is loud. The patches' own tails are off for it (input `answered`). It costs the same however many shots ring, and nothing while none does.
- **Sound.** From 180 m on a shot is not the gun's patch but `report`: a soft knock and a roll, the duller the farther (input `far`). At most ten ring at once.

**Falling off.** The owner, 28 December 2026, of the first film: "the level of attenuation over long distances sounds completely wrong to me, I think you need to measure the perceived energy somehow, including the reverb tail". Measured so, the owner was right: from 200 to 1200 m a rifle's
direct sound fell by 6 dB (free field: 16), its tail by 1, for the farther a shot was the more of it had been sent to the place, and at 180 m, where `gun` gives way to `report`, the tail even rose by 2.

- **How it is measured:** the A-weighted energy of the whole event, tail and all (sound exposure level, as shooting noise is measured), of the shot alone and of its tail alone, at 25 to 1600 m. `node tools/check-sound-bench.mjs` fails when twice as far is not 2 to 6 dB fainter, or the tail rises.
- **Metal** ("the somewhat metallic nature of the reverb") was not the reverb but what went into it. The patches make a shot of 0.1 to 0.4 s of hiss, where a muzzle blast lasts 3 to 5 ms. A hiss that short has pitches of its own, and the tail holds them for seconds. Measured: how far what stands out
  of the spectrum in one 46 ms does so in the next: 0 for noise, 0.12 to 0.29 for our tails, about 0 since a patch can say with a line `sent = ...` what the place hears of it: for `gun`, `report` and `blast` a clean pulse. The same check fails above 0.08. Echoes off walls are each rough in their own way (`ROUGHS`).
- **ARMA 3,** as open source mods configure it ([one](https://github.com/FinModA3/development/blob/master/fin_rk_rifles_c/cfgSounds.hpp), [another](https://github.com/HeroesMaker/asdg_r3f_compatibility/blob/master/cfgSoundshaders.hpp)): recordings for near, middle and far that fade into each other (at about 50, 300
  and 500 to 1500 m), and tails of their own for forest, houses, meadows, trees and rooms, mixed by what is about. Shot and tail each fall off by a curve named after the inverse square down to nothing at the end of their range (1500 to 3000 m), and each goes through a low-pass that closes with distance.
- **Not known:** how much of what comes back is left with distance in the open; no measurement was found. That trees make the tail longer the farther the source is, was (Kaneko and Gamper, MMSP 2021).

**Close by** the land does not answer louder the nearer the gun is: what gives it back is as far from the gun as from the ear (`Loud::land`, 60 m). The owner, of the second film: "the nearby sample sounds a little too 'wet'". The echo of a shot from 15 m went down by 4.7 dB, from 120 m on nothing changed. In a
room, whose walls are near, it is as it was.

**A round that goes past** (the owner, 28 December 2026: "we should also have the 'bullet crackle' if you're the one who's getting shot at"). `ballistics::past` says what an ear hears of one, `Once::goes_past` rings it, `sounds/crack.patch` is the sound.

- **Crack, then gun.** What is faster than sound drags a shock behind it, which is heard only by those it has flown past: so not behind the gun or beside it. It comes from the piece of its way a little before the place where it is nearest. How long after it the gun is heard says how far off that is: a rifle 100 m off 0.13 s and 0.29 s after the shot,
  400 m off 0.58 and 1.17. For this the gun is heard as late as sound takes also from nearer than 60 m.
- **At its true speed,** not the one it is seen to fly with: with Advanced Ballistics that is a third ([aiming.md](aiming.md)), slower than sound, and the gun would be heard before its round. So with it the crack is heard before the round is there: from 100 m by a quarter of a second.
- **Slower than sound,** as a pistol's or a shotgun's round after some 20 m: it hums, within 6 m of the ear.
- **Not** what a hill, a wall or a tree has stopped, nor what goes by more than 60 m off. At most eight at once. The player's own are not asked for.
- **To hear it:** the console's `shot GUN METRES ASIDE`, the page ("Past you"), `world/scenes/under-fire.scene`. Checked by `survivalcheck blastsounds` (who hears one, and who not) and `check-sound-bench.mjs` (when, and how loud).

**To compare by ear:** `bash tools/wsl.sh tools/build-sound-bench.sh` makes `build/sound-bench/index.html`, a page with the mixer, the patches and these rules in it: gun, distance, place, two versions A and B that one flips between as they play, a slider for each number of `LOUD`, a blind
test, a slot for a recording of one's own. What it plays is what the game plays (`node tools/check-sound-bench.mjs`: the same samples as the native build). Numbers the owner settles on go into `mix::LOUD` and `mix::HUSH`, and the page's `NEW`.

The console's `shot GUN METRES` is the sound of one, ahead of where one looks. `bash tools/hear-world.sh far` records a rifle at 30, 300, 800 and 1500 m, a burst, a pistol and a charge in the wind, and fails if one comes at another time than
sound takes, or is not 10 dB(A) over the wind. (Until 28 December 2026 its window began with the shot and missed the attack of a lone one: it said 6 dB where there were 19.)

**Only what is heard.** How far zombies and people in the game hear a shot is a rule of the game and has not changed.

**Not yet:** hills between the shot and the ear, wind that carries a sound or takes it away, engines from far off, and shots of others on a server, which it does not tell of.

## Traced sound: what the real walls give back

The owner, 28 December 2026: "going all in" on ray traced reverberation, as an engine module; environmental sound is a big thing for this kind of game. The crate is `fangecho`. It is a plugin as [plugins.md](plugins.md) has it: it knows
`fang` only, neither the game nor the mixer.

- **The game hands over plain walls** (`Scene`): upright boxes in metres round the ear, each of some stuff (plaster, brick, wood, stone, metal), the height of the ground, and the openings: doorways that stand open, windows, broken walls, and the corners of buildings. Gathered once per look, and
  all rays go against that list. `worldlib`'s `hearing.rs` gathers them.
- **Echoes and the size of a room** (`Tracer`). A fixed set of rays goes out from the ear and bounces; at every hit it is worked out what of it comes back to the ear, when and from where. Out of that come up to twelve single echoes, how loud the dense rest is, how long it rings, how
  dull it gets and how much of the sky is open (`Answer`). A few rays a frame, so that a look takes about a third of a second; no clock and no chance, so that a recorded run stays the same.
- **The way a sound takes** (`Ways`). From the ear through the openings to the source, the shortest way wins: it is heard from the doorway it comes through, as late and as faint as that way is long, duller with every corner; or straight through the walls, by what they are made of, if that is louder.
- **The mixer plays it** (`fangsynth`'s `land.rs`): traced echoes take the place of the fixed ones for house walls and rooms. Woods, open country and slopes stay as they are: thousands of trunks are a matter of statistics, and the walls are known for about 180 m only.
- **The rest is noise that fades** (`fangsynth/src/tail.rs`), convolved with what rings; no delay lines that feed one another. The owner, 28 December 2026, of eight such lines: "a little metallic" (single tones stood out); of sixteen that drifted: "really bad, a swelling artifact, alien like". Taken apart one by one, the
  swelling was not the lines but the shape that had been made up for hills: five late echoes and a rest that began 0.4 s after the shot, so that a rifle 800 m off sank 19 dB and came back up by 13. Now the answer is there at once and only ever fades: in every place a soon faded near part and a fainter far one that rolls on. The
  rays say how the near part fades where they know the walls; for open country, woods and hills the numbers in `kinds()` are set by hand, not measured. The shot itself has no tail of its own any more (`answered`), and a burst's shots stand 7 to 11 dB out of the answer. `node tools/check-sound-bench.mjs` fails if an answer climbs by more than
  2.5 dB. It costs about 1.3 % of a core while something rings, nothing else. The page plays both versions equally loud unless told not to (what is louder sounds better, whatever it is): by itself the new answer is 3 to 4 dB louder than the old one for shots 800 m off in hills and open country, and 2 to 5 dB fainter in rooms. In play distant shots are too rare to judge, so there is a scene of them: `world/scenes/far-guns.scene` (15 to 400 m seen, 830 m in field, hills, woods and town, a fight far off at dusk; `FPS=25 BLUR=1 SIZE=1280x720 bash tools/film.sh world/scenes/far-guns.scene`, 90 s). **A score is no ear:** the drifting lines measured better than the first ones.
- **From the ear only.** A shot from far off gets the answer of the place where it is heard, not of the place where it is fired.

Recorded answers of real valleys and woods could take the place of the hand-set noise in the same convolution. None are in the repository: they would need a licence that lets us give them on.
