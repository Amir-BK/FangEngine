# Vehicles: out of the door, on a bicycle, and together

Written on 25 December 2026, before any of it. The owner asked for all vehicles in multiplayer, for jumping out of aeroplanes and helicopters with parachutes and skydiving, and for bicycles as a vehicle that suits the game.

**Decided by the owner (25 December 2026):**

| Question | Answer |
|---|---|
| Order | For one player first: the jump, the parachute, the bicycle. Then every vehicle online, on top of slice 4 (zombies for many) once that is merged |
| Where a parachute comes from | It is in the aircraft, one at every seat, in both modes. It is no item: no loot changes |
| What runs on the server | The same `.rs` step that the game drives and flies by, as for walking. Who sits where, what is kept and what goes back after a time is plain Rattle, proved |

| | Slice | Branch | Done when |
|---|---|---|---|
| V1 | Out of the door: free fall, parachute, landing; the aircraft left alone in the air | `skydive` | `check-air` flies, jumps, opens and lands by script; a picture of each |
| V2 | Bicycles | `bicycles` | `bikecheck` passes; a picture of a rider |
| V3 | Is a vehicle's step the same bits on four builds? | `ride-step` | `check-step.sh` says yes or says where not |
| V4 | Every vehicle online, with seats for others, and the jump | after slice 4's merge | "V4. Together", in five steps |

**One rule for V1 and V2, for the sake of V4:** what moves is a small struct of plain numbers and a function that takes it one step of 1/30 s on (`walker::STEP`), from what is pressed and from the world, and from nothing else: no frame time, no camera, no
clock, no dice. `Game` keeps the time that is left over and draws between the last two steps, as `led.rs` does for the figure online. Sine, cosine and roots are `fang::math`'s or `organic_rng`'s, never `f64::sin`. Then the server can take the same step.

## V1. Out of the door

### What the player does

- **Aboard and off the ground, F held for half a second jumps out**; the screen says so ("Hold F to jump") and shows how far the holding has come, as at a window. A tap does nothing in the air, so nobody falls out by mistake. On the ground F leaves as it did, below 5 km/h.
- **Free fall.** The figure has the aircraft's own speed when it leaves. Where the player looks is where the body turns to. W: head down, faster and farther ahead. S: spread out, slower. A and D: slide aside. The mouse looks round.
- **Space opens the parachute.** Under it A and D turn, W dives for speed, S brakes. S held just before the ground is the flare: she floats for a moment, and one lands on one's feet. Held too long high up she only sinks.
- **It opens by itself** at 150 m above the ground if one still falls faster than 35 m/s: a device that real ones have. That is help, so it goes by the mode's `mercy`: in arcade and outside of survival, not in hardcore.
- **On the ground** the canopy falls together and lies there for some seconds; the figure walks on at once. In water it swims.
- **Without opening** the ground kills. So does a canopy opened too low to have filled.

### The numbers

Metres and seconds; 1 m is 100/3 game units (`flight::GU`).

| | |
|---|---|
| Gravity, and the air | 9.81; drag goes with the square of the speed, so each posture has its own steady fall: spread 48 m/s, flat 54, head down 78 |
| Ahead in free fall | up to 6 m/s flat, 18 with W held about half-way over, less again when straight down; 5 aside. Reached over about 1.5 s |
| Opening | 2.4 s from the pull to a full canopy; it slows the fall over that time and never by more than 4.5 g. From a steady fall it takes 90 to 130 m |
| Under the canopy | ahead 10.5 m/s and down 4.8; W 14 and 7.5; full brakes 4 and 3.4 |
| Turning | up to 70 degrees a second, leant over; she sinks faster in it, up to 1.6 times |
| Flare | brakes pulled from full glide: down to 1.2 m/s for 1.2 s, then 5.5 m/s until she flies again (2 s) |
| Harm on landing | by the speed downwards, and a third of that ahead: none up to 5.5 m/s; then as a fall from the height that gives that speed (`survive_build.rs`, `land`). Into deep water it counts as 0.55 of the speed |

A step of free fall is up to 2.6 m long: the way is swept against walls, roofs and trunks (`World::obstacle_sweep`) and against the ground, so nobody ends inside a house. One can land on a roof and stand there. Beside a wall the figure slides down it.

### The aircraft without anybody

It flies on. The An-2 is a gentle aeroplane: with the hands off it holds more or less its way, and comes down in the end. The helicopter tips over and falls. What it hits, it crashes into, by the rules there are; the wreck stays where it is.

- The world's chunks are a ring round the player. The aircraft must not pull that ring to itself: where there are no chunks under it, its ground is the generator's own height, asked without building anything.
- It is drawn and heard as long as it is in sight.
- **A new one** stands on its spot at the airfield ten minutes after the crash, if the player is farther than 150 m from the spot. (Before, only F in the wreck gave one.) One that was left standing somewhere stays there.
- A jump out of the one leaves the other as it was.

### What it looks and sounds like

- The figure in free fall: arched, arms and legs out and trembling a little; with W the arms go back and the head down. Under the canopy it hangs in the harness with both hands up at the toggles, legs loose, and swings with the turns. Before the ground the legs come forward.
- The pack is on the back from the moment one sits down in the aircraft until the landing, over whatever is worn there.
- The canopy is a square one, a wing of nine cells about 8 m wide and 3 m deep, curved down at the ends, with lines to the shoulders; two colours, by chance. While it opens it is first a rag over the head, then narrow, then full. With the brakes its back edge comes down.
- Wind in the ears by speed, the crack of the opening, the flutter after it, the thump of the landing. All made by `fangsynth` as the other sounds are; no recordings.
- The dashboard: height above the ground, the speed downwards, and below 300 m "Space opens the parachute" for one who has not.

### Files

New: `world/worldlib/src/skydive.rs` (the struct, the step, landing), `chute.rs` (the canopy's mesh), `world/worldvk/src/skydraw.rs`. Changed: `flight.rs` (the jump, the aircraft alone, the new one), `game.rs`, `character.rs` or `motion.rs` (the postures),
`screen.rs`, `sound.rs`, `main.rs`; `aircheck`, whose line "vertical lift and no mid-air exit" now says that a tap does nothing and holding jumps.

### As built: V1a (the rules; the looks and sounds are V1b)

`world/worldlib/src/skydive.rs` is the step (`Dive`, `Pull`, `step`) and `Diving` what the game keeps beside it; `flight.rs` has the jump, the aircraft left alone and the new one; `aircheck dive` runs the checks (`world/aircheck/src/dive.rs`), and `check-air.sh` runs them with the rest. `Pull` also has `auto` (the mode's mercy), and "where one looks" is a heading and a pitch.

Where it differs from the numbers above, or says more:

| | |
|---|---|
| W in free fall | tips half over with the view level (18 m/s ahead, falling 66) and on to head down as one looks down (8 ahead, 78). Flat with nothing pressed goes 6 m/s ahead, spread none |
| Opening | the canopy bites late, as the square of the time. It takes 82 m from spread, 91 m from flat and 131 m head down, not 90 to 130 |
| Harm | "as a fall from that height" goes through `land`, which forgives 90 game units: nothing is lost below about 7.3 m/s, though counting starts at 5.5 |
| The flare | from 9 m/s ahead or more. Pulled 2 to 2.5 m up it floats to the ground; pulled much higher it drops before one is down |
| The empty An-2 | the stick is let go and after 10 s the lever creeps back over 30 s; in the check it is down after about a minute and a half. The assist is off |
| The empty helicopter | the cyclic lies over to the right and the collective sinks; down after some 20 s |
| Height to jump | more than 3 m, and not on the wheels |
| Roofs without walk-in houses | a closed house's roof is no floor to who walks, so the figure is "perched" (`Character::perched`) until it walks off, and nothing stops it up there |
| Sweeping | walls, trunks and rocks by the way walkers are pushed out of them (tree crowns are passed through), looked at every 8 game units; not `obstacle_sweep` |

Left to V1b, and done there: `Game::dive` (`Diving::now`: `state`, `tip`, `open`, `brakes`, `front`, `turn`, `flare`, speeds, `height`; `shown()`, `since_pull`, `pulled`, `opened`) and `Game::landed` (place, what on, speeds, canopy, and how long ago).

### As built: V1b (the looks and sounds)

`chute.rs` is the canopy (`canopy`, `fallen`: functions of plain numbers, with a far mesh), `skypose.rs` the postures, the pack and what `Game` hands to the canopy, the camera and the ears, `world/worldvk/src/skydraw.rs` the drawing on the GPU; the software renderer draws the same batch. `sounds/chute.patch` (the pull, the crack when the canopy is full, the landing) and `sounds/flutter.patch` (the cloth) are new; the wind in the ears is `wind.patch`'s rush, with little of the breeze while one dives. An aircraft that flies alone is now heard also after the other one is boarded. `Diving` has `between()` for the picture; the rules are unchanged. `FANG_DIVE=600` and the console's `jump 600` put one out in the air.

| | |
|---|---|
| The pack | drawn while one dives, in place of the worn backpack (the inventory is as it was). Aboard the figure is not drawn at all, so there is nothing to see it on before the jump |
| Size | 7.5 m span and 2.9 m chord, 5 m over the hips; six pairs of colours by where the jump began |
| Where it falls | with the weather's wind, but always ahead of the one who landed (the camera is behind, and the cloth would sweep through it); without weather ahead and to the right. It lies in low folds, six rows by eighteen |
| Far mesh | only for a canopy lying more than 80 m from the camera until others are seen under one |
| Camera | the boom is 110 units longer in free fall and 330 under the canopy, eased; heading and tilt are untouched |
| Hard landing | above 3.5 m/s the hips drop and come back (where the figure has `motion.rs`'s weight); no roll-out |

## V2. Bicycles

A bicycle is what one would look for on an island without petrol: quiet, quick on a road, and it goes between the trees.

### What the player does

F beside one gets on, F below 3 m/s gets off and leaves it standing there. W pedals, S brakes and then walks it back, A and D steer, Shift pedals hard (survival: it costs breath like running, a little less), the mouse looks round. The figure is seen on it, pedalling.

| | |
|---|---|
| Cruising, on a road | 10 m/s; hard 14. (Running is 5.6 and sprinting 8.7 on any ground, the slowest car 14.4.) Faster than one runs 1.2 s after the start |
| Off the road | 0.75 of that on grass, so that it still beats a runner, and a sprinter when pedalled hard; 0.65 on sand; none in water deeper than a hand: it stops |
| Hills | up a slope of 1 in 10 about 0.6 of the speed; down it rolls by itself (on a road at 1 in 10 up to about 9 m/s), and never faster than 19 m/s |
| Coasting and braking | from 10 m/s it rolls about 70 m; the brakes stop it in 6 m |
| Turning | it goes where the front wheel points, and the rear one follows. Upright up to 9 m/s, and as good as upright when cruising (under 1 degree); pedalled hard it leans about 10 degrees, 12 at the most downhill. The radius is 1.6 m at walking speed, 13 m when cruising and 23 m when pedalling hard |
| Footprint | 1.75 m by 0.5 m. Doors are too narrow for it with a rider; gaps between trees are not |
| Running into something | below 8 m/s it stops. Faster one comes off: the bicycle lies there, the figure is on its feet a moment later; survival: 4 of 100 health, 10 above 13 m/s |
| Heard | survival: a fifth as far as walking on the same ground at cruising speed, as far as walking when pedalled hard |
| Zombies | reach a rider as one on foot; a rider goes past a walker, and outruns a feral (5.2 m/s) on a road and on grass |

One cannot shoot, strike or use things while riding. E and the bag work when it stands.

### Where they stand

A pure function of the seed, as parked cars are (`parkedcars.rs`): against the wall beside a house's front door, about one house in seven in towns, one in four in villages and at farms; two to four at a school, a station and the ferry's landing. Never in a doorway, on a road or in the
water, and never where a parked car stands. The world's own walls must not change by it: `walker::stamp` stays as it is. A bicycle that stands stops a walker gently, as the parked cars do: from the outside, put into the chunk's list by whoever keeps the bicycles.

They are there where cars are (survival, `FANG_CARS=1`), so the default pictures stay the same. Console: `bike` puts one beside the player.

### What it looks and sounds like

Three kinds of one frame: a plain town bicycle with mudguards and a rack, one with a basket in front, and a rusty old one; six paints. About 1.75 m long, wheels of 0.68 m, thin tyres, spokes that show near by and are a faint disc farther off. Wheels, fork with handlebar, cranks and pedals move. The far mesh is
under 150 triangles. The rider's feet are on the pedals, the hands on the grips, the back a little forward and more when pedalling hard; one foot is on the ground when it stands.

The tick of the freewheel when coasting, the chain when pedalling, tyres on gravel, a squeak from the rusty one, a bell on the left mouse button (survival: heard as far as a shout).

### Files

New: `world/worldlib/src/bikes.rs` (where they stand, the step, getting on and off, what is drawn), `bikemodel.rs`, `world/worldvk/src/bikedraw.rs`, `world/bikecheck`, `tools/check-bikes.sh`. Changed: `game.rs`, `character.rs` (the seat with pedals), `screen.rs`, `sound.rs`, `main.rs`, the noise and the reach in the `survive*.rs`.

### As built: V2a

Bicycles stand, are ridden and are seen; the finer looks and every sound (the bell too) followed as V2b, below.

- **A switch of its own**, `FANG_BIKES`, on wherever the cars are in the full game, so that a tape recorded before them plays without them.
- **Downhill** by the step: on a road a slope of 1 in 10 ends at about 9 m/s, and 19 m/s takes about 3 in 10. Grass rolls much slower.
- **"A station"** is the police station; the ferry's landing is the terminal.
- **Where they stand:** a bicycle's end may reach a quarter of its length past a house's corner; in the checked worlds a town's share is 0.12 (grid) and 0.16 (organic), a village's 0.27.
- **One list for the game and a server:** `bikes::bikes_in` takes a world whose chunk and the eight round it are built, and leaves out what
  something built there stands in; the keeper uses it, and a server must. A server has every chunk with its detail, a game may ask while the
  next chunk has none yet (a trunk there may reach over the edge): online the server's list counts. `standing_bikes` under it is a pure function of the seed and the chunk.
- **Cost:** most chunks have no bicycle, so `standing_bikes` first asks every lot there may be (`terrain::lots_round`) and only then makes a
  context, without the ground's nodes (`Ctx::plan`).
- **Houses** stay solid to a rider, open door or not.
- **Gamepad:** a table of its own (README.md, "Gamepad").
- `world/bikecheck` and `tools/check-bikes.sh` hold the numbers above.

### As built: V2b

The sounds, the bell, getting up, and the hands and head. `bikepose.rs` is new: the hands closed round the grips (the finger part of the figure's hand mesh is bent round the bar while one rides) and the pose after coming off. `sounds/bicycle.patch` (freewheel, chain, the rusty squeak) and `sounds/bell.patch` (the bell, the clatter) are new, `tyres.patch` has a `bicycle` preset.

| | |
|---|---|
| The bell | the left mouse button (RB on a pad), on the press, at most once in 0.4 s; not with the bag, a container, the console or the map open. Not part of the ride's step |
| How far zombies hear it | there is no shout in the game: as far as the cry of a zombie that has noticed somebody, 330 units (10 m) |
| Loudness | cruising on a road the whole game is some 5 to 7 dB quieter than when running along it (a recording of each, `hear.sh look`) |
| Coming off | within `DOWN`: going over, on the side, hands and knees, one knee, standing. The camera's mouse still looks round; no key moves the figure, turns it or takes it up a ladder |
| The bicycle that lies | it falls away from the side its rider stands on |
| The back | as upright as the arms allow: it bends further and the chest turns with the bars until both grips are reached |

### After the first play test (26 December 2026)

The owner: riding is not satisfying, slow beside running, and the leaning in turns looks goofy; it should follow the front wheel and lean only when it is fast. It cruised at 6.5 m/s (4.6 on grass, slower than one runs), took 3.6 s to get there, turned about its own middle,
and leaned the full 35 degrees from 3.7 m/s on.

- **Speed:** the numbers above; most of the push is at the start (`ACCEL`, 6.5 m/s a second, falling to a third near the speed that is pedalled; a third more when pedalled hard).
- **Steering** (`tan_wheel`): the handlebar turns the front wheel by up to 34 degrees, less the faster it goes. The rear wheel rolls along the frame and the frame turns about it. `bikecheck` (`t.wheels`) measures that each wheel goes where it points. What is drawn is that angle, but at full lock never less than 15 degrees (`turned_by`): the true one is 5 degrees when cruising and 3 when pedalling hard, which nobody sees.
- **Lean:** 0.3 of what the turn would ask of a real one, times how fast it is (nothing up to 9 m/s, all of it from 16 on), and eased. At first it was 0.65, from 5 m/s on: 17 degrees when cruising beside a wheel turned by 5. The owner, in a round of Battle Royale the same day: "it turned by leaning".
- **The camera** falls back a little at speed and sees up to 16 % more (`Bikes::hurry`, `Game::fov`). No part of the step.

## V3. The same bits

Before anything is planned on it: `stepcheck` drives a car over a road, into a kerb and a wall, takes a motorboat out through the surf, and flies the An-2 and the helicopter for a minute each through take-off, turns and a landing, in steps of 1/30 s with presses from its dice. Each through a state that is put into bits and back after
every step, beside one that is not. Four builds print the same text, or the check says which vehicle parts, at which step, and by how much.

This needs a way in for a fixed step that leaves today's flying as it is: `Plane::step` collects frame times, and the tapes and pictures depend on that.

## What V3 showed

**Yes, for the car, the boats, the An-2 and the helicopter** (25 December 2026). `bash tools/check-step.sh` prints the same text from Rattle -O3, rustc for Linux, rustc for Windows and wasm in node; in every step of every ride the server's world, a client's and a vehicle
that is never put into bits and back agree to the last bit. Nothing in today's arithmetic had to change. The step is `worldlib/src/ride.rs`, the rides are `stepcheck/src/rides.rs`. Vehicles on rivers were not ridden (the shared world has none), nor the edge of the sea, nor a ride longer
than 90 s. Each kind has scripted rides (a road, a wall, a fence, another car, the shallows, a boat on the sand, take-off, landing, stall, hard landing, the hangar) and rides where dice press every control.

| | car | boat | An-2 | helicopter | on foot |
|---|---|---|---|---|---|
| Steps ridden, apart | 8880, 0 | 8400, 0 | 5250, 0 | 4200, 0 | |
| State, bytes | 65 | 85 | 184 | 184 | |
| A step, Rattle -O3 (rustc), microseconds, without `settle`; a busy machine | 1.2 (1.8) | 3.5 (5.3) | 5.3 (7.5) | 2.0 (2.6) | 0.5 (0.7) |
| Chunk builds a second at top speed, view 4 (rebuilds for opened houses count) | 8 to 12 | 4 to 6 (motor) | 23 to 29 | 22 to 28 | |
| Of those, asked by the step's own `settle` | 1.6 to 2 | 1.6 to 2 | 2 to 3 | 2 to 3 | |

The chunk builds are counts along straight lines from the middle of the island; what each costs depends on where it is.

**Somebody who has jumped out** steps to the same bits too (`ride::dive`, 45100 steps in 53 dives, 0 apart, 86 bytes): pressed by dice, the parachute pulled or left to the device, down onto the ground, roofs and water, and eight without it. A `Press` is read as on foot, and `OPEN` may stay down, so that a lost one costs nothing.

**A bicycle** too (`ride::pedal`, 43200 steps in 24 rides, 0 apart, 81 bytes): over roads, grass and sand, into walls and fences, into the sea, and set down from a height. A `Press` is read as on foot, `SPRINT` pedals hard. Both kinds of world name the same standing bicycles (`bikes::bikes_in`, 102 in 450 chunks).

**Building for a vehicle at top speed** is cheap: 0.02 s of work for a second of car, 0.03 s for a second of aircraft (Rattle -O3, a world with a view of 4 chunks). So an aircraft costs a server about 3 % of a core.

**A `Press` in a vehicle** keeps its shape. `ahead` and `aside` are throttle and steering (car, boat) or the arrow keys (aircraft); `held` has the rudder, lever up and down, brake, flaps and assist, and the wheel's notches in its high byte; `yaw` and `pitch` are **where the mouse's stick
is**, roll and pull, each an i16. The client keeps the stick itself (sensitivity, the creeping back to the middle, freelook): only its place travels, and the client flies on the same rounded value. Flaps and assist act when their bit goes down, so the state holds the bits of the step before; a press that is lost on the way is a toggle lost (sending the wanted setting instead would not have that, and is the other choice).

**What the server slice will need:**

- A fixed step for an aircraft that nobody is in: `Flight::fly_alone` goes by frame times and has its own lever and stick, and its ten minutes to a new one are the server's to count.
- To know from the seat which way to read a `Press`, and to `settle` `walker::NEAR` chunks round `chunk()` before each step.
- What the game for one does outside the step: a car knocking down fences and posts (`Cars::go_through`, which changes the world, so it is to be told like a door), and being freed after pushing in vain (`Cars::work_free`, a timer). Without them a car glances off a fence.
- Vehicles as obstacles to one another: a car or boat that stands is in the chunk's list, as here. Parked aircraft are not: `ride` runs no car and no aircraft into another aircraft.
- To give one vehicle's step the others' places in a fixed order, and to say who is stepped first: a vehicle that moves is in nobody's way within a step.

## V4. Together

Written on 25 December 2026 against slice 4 (protocol 8, save format 5), which is on `master` now. Vehicles take protocol 9 and save format 6. V3 has answered the
question it hung on: every vehicle, a bicycle and somebody under a parachute too, steps to the same bits on the server and on every client.

### How it goes together

- **The server drives.** A client says what is pressed, one `Step` a step, as on foot (`Ask::Step` keeps its shape; "What V3 showed" says how a vehicle reads it). The server takes the vehicle's step with it (`ride::drive`, `sail`, `fly`, `pedal`, `dive`). The driver's own game goes ahead by the same step, keeps what is not answered, and
  takes it again from the server's state when that differs: `Led`, with a ride in place of `Feet`.
- **Everybody is one of four:** on foot (`Feet`), driving, sitting beside the driver, or in the air (`DiveRide`). `Player::feet` stays for all of them and is set to the seat's place after each step, so everything that asks where somebody is (what is near, zombies, resets, saving) goes on working.
- **Getting in and out is a work**, like a door: done after everybody has moved, told with the report. It is not guessed ahead by the client: a tenth of a second for a car door is what one expects.
- **Order of a step:** players in their order, each on foot, in the air, or as a driver with his vehicle; then the vehicles that move with nobody at the wheel, by number; then seats are carried along; then works; then zombies.

### Seats

| | Places |
|---|---|
| Bicycle | 1 |
| Car | 4 (the sports car 2) |
| Rowing boat, motorboat | 2, 4 |
| Ferry | 8, fixed places at her rail. Walking about on a moving deck is not in V4 |
| An-2, helicopter | 8, 4 |

F takes the nearest vehicle's first free place, the driver's first. F again gets out: at walking speed or below on land and water; in the air held as in V1, a jump, from every seat. Whoever is not the driver looks round freely. F in the air is the jump, so moving over to an empty driver's place is another key: **R**, which a passenger has no other use for, puts one at the
wheel. When a driver goes, or his line does (after the 15 s a figure stands on), a car, a boat and a bicycle roll out and stand; an aircraft flies on as in V1.

### What the server keeps

- **Nothing for what nobody has touched.** Which cars, bicycles, boats and aircraft there are follows from the seed (`parked_cars`, `bikes_in`, the berths, an An-2 and a helicopter on every airfield's spots), and both kinds of world name the same ones (checked for bicycles in stepcheck; to be added for the others).
- **From the first touch a record**: a number, what it is and which of the seed's it was, its ride's bits, its places, since when nobody has been in it. In the save (format 6; those before are still read). Everybody is told of all records on arrival and of every change, wherever they are (`Tell::Stands`, below).
- **Back again:** two hours after the last use with nobody within 5 chunks (`resets.rt`, `is_due`), a wreck after 10 minutes. Then the record goes, and the seed's stands there again.
- **At most 256 records.** One more: the longest unused that is_due allows goes first; if there is none, the vehicle cannot be taken.

### What is solid

Standing cars, bicycles and boats are in the chunk's obstacle list from the start, on both sides, by one function of the chunk, the seed's list and the records (`worldlib::fleet`, new; the game for one player keeps its own keepers, `Cars` and `Bikes`). Walking through a parked car would look broken. A change is told exactly as a door is: the lists change
only when everybody has moved, a report goes out in that step whether or not one is due, the change right after it, and the client walks the steps since again (`rewalk`). They are put in after `walker::stamp` is taken, so staging keeps its saved doors and houses.

**What rolls is solid to nobody in V4**: two cars go through each other, and a car through a walker (V4e pushes him aside). The driver's own game knows the others' cars only roughly and a little late, so it could not say beforehand where a crash would leave him.

### What it does to people and zombies

Fights and wounds are slice 5's. Until then, as the stand-in has it: a zombie that is hit by a car at 3 m/s or more (`foe::CAR_MIN_HIT`, as in the game for one) falls (`horde.falls`); a player is pushed, not hurt. Who sits in a car, a boat that is not a rowing boat or an aircraft cannot be caught; on a bicycle one can. (The falling and the pushing are V4e.) A crash one would not survive carries off (`Moved`, a new `why`), and so does
a landing without a parachute.

### On foot or at the wheel

A press means something else in a car than on foot, and at any moment some are on their way. So each player has a **turn**: a number (u8, round and round) that goes up whenever he gets in, out, moves over or is taken away. Every `Ask::Step` carries the turn it was pressed in. One of another turn than the player's counts as nothing pressed
(it is still a step and still answered), on the server and in the client's own going ahead, which knows from `Tell::Seated` which of its presses those were. So the W one walked up to the car with is no throttle.

**One rule for every way out of a seat**, whoever ends it: F, a zombie, the line that is gone for 15 s, room made for somebody else, the keeper's `off`, a save that is read again. The seat is free, and `feet` are outside of the vehicle's box, where `fleet::beside` says, or, if there is no room, a new spot is looked for as for somebody who arrives.
Who was saved where a vehicle stands now (all of staging's saves are from before there were any) is put beside it when he comes back (`fleet::clear`).

### Messages

| | |
|---|---|
| `Ask::Board { id, place }` | the vehicle by its number (a record's, or the seed's: kind, chunk, which), 255 for the first free place |
| `Ask::Leave` | out, or a jump in the air |
| `Ask::Step { .., turn }` | as before, and the turn it was pressed in |
| `Tell::Seated { turn, id, place }` | from now on this is one's turn; in that place of that vehicle, or on foot (`id` 0). Right before the report whose place is the new turn's ("The wiring") |
| `Tell::Ride { step, answered, what, id, bits }` | after a `Now` for whoever drives or dives: the ride's bits (65 a car, 81 a bicycle, 85 a boat, 86 a dive, 184 an aircraft), which only worldlib reads. 15 a second: 1 to 3 KB/s for a driver |
| `Tell::Rolls { step, list }` | what moves within 3 km (bicycles 1 km, boats and aircraft 6 km): number, place, heading, pitch and roll, the front wheels, the speed. 23 bytes each, at most 64 |
| `Tell::Stands { id, home, how, place, looks, seats }` | how a record is now: gone (the seed's stands there again), stands, lies to the left or right, or rolls; who sits where. **Told to everybody, wherever they are**: all of them on arrival, then each change right after a report, as a door's. 256 of them are 12 KB once, and nobody has to keep book of who has heard what |
| `Tell::Broke { how, kind, x, y }` | a fence, a post or the like that a car went through: 1 just now, 2 it lies (on arrival), 0 it stands again; named by its kind and exact place (V4e) |

A bicycle's bell is a bit of `held`; the server rings it on the press and no oftener than every 12 steps (0.4 s, which the game for one player counts by the frame today), wakes the zombies near and tells everybody near (`Tell::Heard { what, at }`, new: the protocol has no sounds yet). So with coming off: everybody near hears the clatter and sees the getting up, and the server
keeps the rider where he fell for `bikes::DOWN` (24 steps), or his own game, which does, would be ahead of it.

Flaps and hover are presses, as in "What V3 showed": the line is a stream and loses none.

### Proved, and not

Plain Rattle, new `areas/fleet.rt`: a player has at most one place and a place at most one player, through getting in, out, moving over, being let go and coming back from a save; no number is there twice; nothing but a reset that is due takes a record away, and none that has somebody in it is ever due. `wire`: the messages, both ways. `save`: the format, both
ways, and the older ones. Not proved: the physics, and that the client draws the right thing. A state that is not sound is not taken (`ride::*` say so), and the vehicle stands.

How somebody else sits or rides is not in `Other.state`, whose eight bits are all used until slice 5 takes the stand-in out: a client knows it from the seats in `Tell::Stands`, and draws the figure in that seat of that vehicle. On foot `held` has 1, 2, 4 and the stand-in's 8; in a vehicle its bits are `ride.rs`'s, and the turn says which are meant.
The bicycle's bell is 16 there. Nobody aboard strikes, and nobody in a car is caught.

### V4a: the pieces and what is between them

**`worldlib/src/fleet.rs`** (`.rs`, new; server, client and checks) and a field `World::fleet`, off unless switched on. It keeps what is not as the seed has it, as `World::doors` does for doors.

```rust
pub const CAR: u8 = 0; pub const BIKE: u8 = 1;            // later BOAT, PLANE, HELICOPTER
pub struct Home { pub kind: u8, pub cx: i32, pub cy: i32, pub n: u16 }   // which of the seed's: n as parked_cars and bikes_in number them
pub const GONE: u8 = 0; STANDS = 1; LIES_LEFT = 2; LIES_RIGHT = 3; ROLLS = 4;
pub struct Stand { pub home: Home, pub how: u8, pub x: u64, pub y: u64, pub angle: u64, pub style: u8, pub look: u8, pub paint: u8 }   // the bits of f64

impl World {
    pub fn set_fleet(&mut self, on: bool);                // after the stamp is taken
    pub fn fleet_put(&mut self, id: u32, s: &Stand);      // how a record is from now on; GONE: the seed's is there again
}
pub fn seeded(world: &World, home: &Home) -> Option<Stand>;          // None: the seed has no such one. A request from a line goes through this
pub fn reaches(world: &World, feet: &Feet, s: &Stand, near) -> bool; // may this figure get in from here?
pub enum Ride { Car(CarRide), Bike(BikeRide) }                       // with bytes() and from_bytes(kind, &[u8]) -> Option<Ride>
pub fn starts(world: &World, s: &Stand) -> Ride;                     // somebody gets in
pub fn step(world: &World, ride: &mut Ride, press: Option<&Press>, near) -> Went;   // None: nobody at the wheel. Went: bump, fell, rests
pub fn seat(world: &World, ride: &Ride, place: u8) -> Feet;          // where a figure in that place is
pub fn beside(world: &World, ride: &Ride, place: u8, near) -> Option<Feet>;         // where it stands when it gets out; None: no room
pub fn stands(ride: &Ride, home: &Home, looks) -> Stand;             // it has come to rest
pub fn rolls(ride: &Ride) -> Rolled;                                 // for Tell::Rolls: grid numbers as walker::Seen has them
pub fn chunks_soon(ride: &Ride) -> Vec<[i32; 2]>;                    // what has to be there by the time it comes: a second ahead
pub fn places(kind: u8, style: u8) -> u8;
pub fn clear(world: &World, feet: &Feet, near) -> Option<Feet>;      // it is in a standing vehicle: where it stands beside it; None: it is not
```

- **When they are put in:** a vehicle's height is that of the ground, also of the next chunk. So a chunk gets its vehicles when `settle` has the ring round it, and `settled` says no before that. A chunk that is made again, or one whose record changes, gets them again. Always last in the chunk's list and in one order (cars, then bicycles; the seed's by `n`, then
  the records by number), because which of two obstacles pushes first makes a difference.
- What rolls is in no list.
- The keepers for one player (`Cars`, `Bikes`) stay as they are; in a shared world V4b lets them draw what `fleet` says.

**`areas/src/fleet.rt`** (proved): `Vehicle { id: u32, home: Home (kind u8, area_x u16, area_y u16, n u16), how: u8, looks: [u8; 3], ride: Vec<u8> (at most 200), seats: Vec<u16> (who, 0 for nobody), area_x, area_y: u16, touched: u64 }`, and on a list of them: `find`, `at_home`, `seat_of`, `add`, `enter`, `leave`, `over`, `moved`; in `resets.rt`: `vehicle`. What is kept by each is in "Proved, and not".

**`wire`**: the messages above, in and out. **`save`**: format 6 is format 5 and the list of vehicles behind it.

**`worldserver`**: a file of its own, `rides.rt`, with what `Island` calls: the works `Board` and `Leave`, the step of a driver in place of `walk`, the step of what rolls alone, seats, resets, and what is to be told.

#### As built: the records, the messages and the save (`areas`, `wire`)

`areas/src/fleet.rt`, `resets::vehicle`, the messages (protocol 9) and format 6 are built and proved. The server does not use them yet: it ignores `Board`, `Leave` and the turn, and saves no vehicle.

**Proved**, for every input: nobody sits in two places, and a seat holds at most one player; no vehicle is listed twice (by number, or as the same one of the seed's), and there are at most 256; what is refused changes nothing, and what works changes that one record only; a vehicle with somebody in it is never taken away, and an empty one only when it is due.
The save gives back what was written. A file whose list breaks these rules is refused, like any other list that is not in order. The messages are read as they were written, and nothing else is read as one of them.

**Decided in building:** the looks are three bytes (`style`, `look`, `paint`). 0 is no record's number. `add` refuses when there are 256: making room is the server's work, with `resets::vehicle`. `enter`, `leave` and `over` set `touched`.
A save keeps who sits where; whoever reads one empties the seats with `clear_seats`. The messages have more in them than the table above: `Board` names the seed's one by kind, chunk and number (with `id` 0), `Ride` says the kind, and `Stands` has its fields one by one.

**As built, `fleet.rs`** (checked by `tools/check-step.sh`, `stepcheck/src/fleet.rs`). One signature differs: `seeded` takes `&mut World`, since the generator keeps a cache.

- `Home::n` is 16 bits, so a police car's number and a ferry's are 1000 and on, as far above 1000 as `Parked::n` is above `STATION_N`. A car that an edit file places has no number: a shared world has none.
- `settle` puts vehicles into the chunks within `near` - 1 (those whose ring it has made), `stream_many` into the 3 x 3 round every eye, so a server that waits for `settled` needs nothing new. `walker::stamp` leaves vehicles out of the obstacles it mixes.
- The order of calls: `settle` round the vehicle, `starts`, `fleet_put` with `ROLLS`, then `step`.
- `fleet_put` does not take a record with numbers no vehicle can stand at, or with a `kind`, `how` or car style that there is none of. It does not check `look` and `paint`, which only drawing uses.
- `beside` answers None also when the vehicle is too fast to get off, and where there is no room (the game for one then leaves the rider where the vehicle is).
- A bicycle without a rider stands if it is slower than one gets off at and nearly upright; else it loses 3 m/s², goes over and lies.
- `Rolled`: heading in 65536ths of a turn, pitch and roll in 256ths, the wheel 128 ± 127, the speed 32768 + 8 x game units a second.
- A bicycle that something built stands in is named by `seeded` but is in no list, and `reaches` refuses it.
- A car that comes to rest inside another, having gone through it while both rolled, is stuck until its driver pushes for a second (V4e).

Cost (x86-64, rustc, busy machine): a `settle` with nothing to do takes 0.13 us instead of 0.09; a chunk near a town gets its vehicles in about 0.35 ms, once, where building it takes 6 ms; `seeded` takes about 0.15 ms for a car and 7 us for a bicycle, at worst 0.5 ms.

#### The wiring (`worldserver/src/rides.rt`, V4a's last piece)

**V4a and V4b go into `master` together.** With `fleet` on, the server's cars are solid; a game that does not draw them would have invisible walls.

**Who changes the list of records:** a small struct in `rides.rt` whose list is private and which carries `sound_fleet` as an invariant of its own (as `gate::pace` carries its 3), changed only by functions with contracts that call `areas::fleet` and `resets::vehicle`. So it is proved, and not argued, that the server's list is sound, and that a save has all of it. What asks worldlib goes through these functions. Beside it: the rides of the vehicles that are in use (`id`, `fleet::Ride`), the next number, and what is news.

**In use** is a vehicle from the first one who gets in until nobody sits in it and it has come to rest. In use it is `ROLLS` and solid to nobody, also while it stands with somebody in it (since V4e a car that has stood so for a second is solid to everybody else).

**A step**, in this order. Nothing changes an obstacle list before 5.

1. Whoever is due to go (15 s without a line, room made, the keeper's `off`) gets out of his seat first: `beside`, forced (below).
2. Eyes: a vehicle in use has those of `fleet::chunks_soon`, once, in place of the eyes of all who sit in it.
3. Everybody takes his inputs, as many as his pace allows. **A press counts if its turn is the player's own and he is not down; else the input is a step with nothing pressed** (looking round stays), and is answered like any other. On foot: `walk`. The driver (place 0): `settle` round the ride, `fleet::step`. Who sits elsewhere: only answered. If the rider comes off (`fell`), the rest of his inputs wait for the next step.
4. Vehicles in use without a driver, or whose driver has no line, by number: one `fleet::step` with nobody at the wheel, unless they rest. Then `feet` of everybody aboard are `fleet::seat`, and every record of one in use gets its bits and its chunk (`moved`).
5. Riders who came off get out. Then the works, `Board` and `Leave` among them. Then every vehicle in use that rests and has nobody in it is put as it stands or lies, and is not in use any more.
6. Zombies, and whom they caught: out of his seat first. Then the resets.

**Getting in** (`Board`): on foot, not swimming, climbing or down, on the island with a line. By number: that record. By home: the chunk has to be within one of the player's own **before** the seed is asked; if there is a record of that home, that one; else `seeded`. Then `reaches`, and one that moves is slower than one gets out at. 255 is the first free place. Aboard already: the same vehicle and a free place is
moving over, everything else is refused. Every try costs `HANDS`, whatever comes of it. A new record takes the next number; with 256 the one longest unused that `resets::vehicle` gives up with no waiting time goes first (nobody near its home either, as in "Back again"), and if there is none the player stays where he is.

**Getting out** has one function for F, a fall, a zombie and going away. `fleet::beside` gets a `forced`: then the speed does not matter. When there is no room beside, it looks round about as for a car that is wedged in, for a bicycle too. If there is still none: F is refused, a forced one is looked for a spot as for somebody who arrives. Aboard, no door, no cupboard, nothing on the ground and no blow; moving things about in one's own list goes on.

**The turn** goes up by one with every getting in, out, over and being taken out of a seat, and with nothing else: whoever never sits anywhere keeps 0, which is what a game sends that knows no vehicles. It is 0 for a new line (1, and told, if its player still sits somewhere).

**Down:** after a fall the next `bikes::DOWN` inputs (24) are nothing pressed, counted from the one he fell with, so that a client that saw it coming counts the same.

**Told, in this order**, in the step it happens in: `Seated` (before `Moved`, and before the report: the feet in the next `Now` are of that turn; on foot `place` says how: 0 got out, 1 fell and is down, 2 taken out), `Now`, `Herd`, for a driver `Ride` with the same `step` and `answered`, `Rolls` (those in use that are near enough to be seen, but not the one he drives; not sent when there are none and were none in the last report), then `Stands` for each
record that is news, to everybody. A change of a record forces a report as a door's does. Whoever comes in gets all records after `Welcome`, before his first `Now`. Moving is no news: a `Stands` of one in use is where it was when somebody last got in or out.

**The save:** `fleet::copy`. When it is read: `clear_seats`; a record is taken only if its ride can be read (`from_bytes`) and `seeded` still names its home with the same looks; one that rolled stands or lies where it was. The next number is above all of them.

**Who may stand in a vehicle's box** (a save from before there were any, one who was saved in his seat, a spot found when the next chunk had no vehicles yet): when the world round a player is there for the first time (`set`), `fleet::clear`.

**Back again:** `resets::vehicle` for one that is not in use, and only if nobody is near its home either: it would appear before his eyes. Its going is a `Stands` with `GONE`.

**A car can come to rest on somebody**, since one that rolls is solid to nobody. Its box is there after everybody has moved; the next step pushes him out of it, here and in his own game alike.

**Zombies** neither see nor catch who sits in a car. He stays one of the `figures`, marked, since it is by those that zombies come into the world, stay in it and keep out of sight. They hear the car when it moves (450 to 900 game units by its speed, every 18 steps; a crash 650, as in the game for one). On a bicycle one is as on foot, but makes no steps.

**The client in this step** only keeps the world the same: `set_fleet(true)` after the stamp, all records forgotten with `Welcome`, `fleet_put` and `rewalk` with `Stands`. Going ahead with a ride is V4b; until then the scripted drivers do it themselves (`netwalk/src/rides.rs`).

#### As built: the wiring

`worldserver/src/rides.rt` does all of the above. Checked by `netwalk`'s scripted drivers (`netwalk/src/rides.rs`, a lane of `tools/check-together.sh`).

- **The proved core** is `rides.rt`'s `records`: a module of its own, so that the list is private also to the rest of the file. `Records` has `areas_sound_fleet list` as its invariant; `add`, `enter`, `leave`, `over`, `moved`, `reset` and `copy` are all that can be done with it. A push past them is refused by the build (tried).
- **Where a player sits is in the records** and nowhere else. A player has of its own only its `Seating`: the turn, the inputs it is still down, what its client has yet to hear.
- **A fall:** the 24 inputs after the one he fell with count as nothing pressed. One that is let go because too many wait counts among them.
- **No room anywhere for one who has to get out:** a spot is looked for as for one who arrives. No `Moved` is sent: the next report has him there.
- **Board with 255 by one who sits** already is the first free place of the same vehicle, so moving over.
- **A car that comes to rest on somebody** did not push one who stood still: walking looks only where a figure goes. `walker::go` now pushes a figure out of a vehicle's box (`fleet::push_off`) in every step, so on the server and in the clients by the same line. The stamp and `walker::rules` are as before.
- **A client** of this step sends turn 0 and so can never move what it could not get into. `netplay` switches its world's vehicles on with `Welcome`, after forgetting all records, and walks again after every `Stands`.
- **A scripted driver** has to redo what is not answered on a `Stands` too, not only on a `Ride`: in the step he gets in, the `Ride` comes first, and his car's own box is still in the list until the `Stands` after it.

Not built yet: an eye in a vehicle still asks for rooms like one on foot (nothing was measured with 16 drivers), and saves keep no vehicle.

#### As built: the server's last part

`worldserver` only; `netwalk/src/wheels.rs` is its scripted player.

- **Saves.** The records go into the save and come back with their places empty (`Rides::recall`): taken is one whose ride can be read, that the seed still has at its home with the same looks, and whose number is below 2^31. Checked by `tools/check-saves.sh`, the server killed with a player in a seat.
- **Home again.** `Rides::home_again` is the one way out, for `Rounds` (a few a step, two hours) and for the full list (at once, the longest unused). Both want nobody near the record nor near where the seed has it. There are no wrecks yet, so ten minutes is not used.
- **Heard once.** `Tell::Heard` goes out as written under "The players' side"; `tools/check-horde.sh --only heard` hears all three.
- **Zombies.** A figure is marked: in a car it is not seen nor got hold of, on either vehicle it makes no steps. One that was after somebody who has got into a car goes to where it saw him last. A moving car's noise goes straight with its speed, from 450 units at a crawl to 900 from 18 m/s. A rider who comes off is heard by players only, as in the game for one; a ridden bicycle is not heard at all (in the game for one it is, a little).
- **Cost, 16 drivers in 16 towns** (`tools/check-horde.sh --only drivers`, not in the default run; one processor, a machine that was busy with other work): the mean step was 9.4 ms at 8.6 m/s each, no chunk late, 28 of 1800 steps over 33 ms; the 16 who walk took 9.9 ms and 22 steps over in the same minutes. Both miss the lane's mark of 1 % so. The long steps are mostly chunks being built. With about twice as much other work as there are processors, both miss by far, on the server of before the vehicles too, and say nothing.
- **Rooms for a vehicle's eyes: not done,** as it is not small. All eyes of a world are alike: `stream_many` and `prefetch_house_many` give rooms to what is within 3 chunks of one, and `settle`, which every step of a ride calls round the vehicle, opens the closed houses there at once. To leave them closed takes a second kind of eye and a second `settle` (`world.rs`, `manyeyes.rs`), and it is not shown to change no bits: a closed house and an open one need not stop a vehicle alike, and the driver's own game, which goes ahead by the same step, has them open.

#### The players' side (V4b)

Two pieces that are built side by side on one frame that they share. The server's last part (noise, saves, resets) goes on beside both; it alone changes `.rt` files.

**What is heard once:** `Tell::Heard { what, loud, x, y, z }`, message 21 of protocol 9 (which is on no server yet). `what`: 1 the bell, 2 somebody comes off a bicycle, 3 a car hits something; `loud`: how fast it was, in m/s. Told to everybody within 100 m but the one who did it: his own game has rung already. A bell counts when its bit (`ride::BELL`) goes down,
and no oftener than every 12 steps. `netplay` puts them into `Session::heard`; whoever plays the sounds takes them out. The message is there; the server sends none before its last part.

**The frame** (built, by the lead; the three pieces stand on it):

- `worldlib/src/convoy.rs`, `Convoy`, kept in `Led::convoy`: `mine` (the record one sits in and the place), `rolling` (every vehicle in use as it is to be drawn now, `Rolling`, without the one that one drives), `seat_of(who)`, `seats(id)`, `stand(id)`. `netplay` fills it. A vehicle in use is drawn between two `Rolls`, at the same moment in the past as the other players. One in use that no `Rolls`
  has named for a second is too far off and is not in `rolling`. Height and tilt are the server's.
- `World::fleet_in(cx, cy, out)`: what stands and lies in a chunk (`Standing`: the record's number, 0 for the seed's own; the `Stand`; a bicycle's lean), for the picture and for F. `fleet_version` goes up with every change of the records, and `fleet_mark(cx, cy)` is another number when that chunk's have changed.
- `Cars` and `Bikes` have a switch, `shared`, that `enable_shared` sets: then they put nothing into the obstacle lists and take nothing out. One's own vehicle comes in through `Cars::show` and `Bikes::show`, once a frame: `driven` or `ridden` is set with the pose, the wheels and the engine for the ear and the dials, nothing is moved, and the chase camera follows. `others(world, convoy, dt)` is called once a frame after `stream`; it is empty.
- **Whose frame it is.** In a shared world `Led` has every frame, also aboard: `Game::update` asks for `led` before `flying`, `driving` and `riding`, and `press_board` too, or the game for one would drive the car by itself and no input would go out.

**Who has which file**, since three go on at once. Piece one has `led.rs`, `shared.rs`, `game.rs`, `netplay` and `netwalk`; piece two the keepers (`cars.rs`, `bikes.rs`), `worldvk` and the sounds, and never `game.rs`; the server's last part has `worldserver`, `areas`, `minds`, `wire` and `netcheck`. `fleet.rs` and `convoy.rs` are the lead's: who needs something there adds a function and changes none.

**Piece one: going ahead** (`led.rs`, `shared.rs`, `game.rs`, `netplay`, `netwalk`).

- `Led` gets the turn, the ride and the fall, as `netwalk/src/rides.rs` has them now: an input that is not answered is kept with its turn and with where it left the feet or the ride; one of another turn, or of the 24 after a fall, counts as nothing pressed. At the wheel the `Now` says nothing about where one is (the `Ride` behind it does): the ride's bits are compared, and taken again from the server's if they differ.
  What is seen of the difference is eased away as on foot. **The scripted drivers use `Led` after that**, so the gate tests the game's own code; what they had of their own goes.
- `Led::rewalk`, which `netplay` calls after a door or a record has changed, does the ride again too, and not only a new `Ride`: when one gets in, the `Ride` comes before the `Stands` that takes the car's own box out of the list.
- A passenger's inputs are answered and move nothing. He is drawn, and his camera is, where the car is drawn: `Rolling`, not his own `Now`.
- From `Seated` to the first `Ride` the vehicle stands. Getting out is `put_figure` where the next `Now` has the feet.
- **Keys:** F asks for the nearest vehicle that `fleet::reaches` allows, any free place (`Board`, 255); aboard, `Leave`. R at another place than the first: over to the wheel. The left mouse button rings the bell, at once here. Space is the handbrake, Shift pedals hard. Aboard neither E nor a blow. While the inventory's window is open the arrows are the window's.
- F is a wish like E's: nothing happens until the server says so, and nothing is said when it refuses, except where one knows why: "All seats are taken", "Too fast to get out".
- The prompts, in one place: "F Drive", "F Ride", "F Get in" (somebody drives it), "R Take the wheel", "F Get out", "F Get off".

**Piece two: seen and heard** (`cars.rs`, `bikes.rs`, `cardraw.rs`, `bikedraw.rs`, `sounding.rs`, `survive_sounds.rs`, `online.rs`, `dash.rs`).

- What stands in a chunk `Cars` and `Bikes` ask of the world when `shared` (`World::fleet_in`), and make a group anew when that chunk's `fleet_mark` has changed.
- One's own vehicle at the wheel is `Cars::driven` or `Bikes::ridden`, set every frame from `Led` between its last two steps (piece one calls `show`). So the camera, the dials, the engine, the tyres, the lamps and the rider's figure are the game's for one, and not a second copy. The same for a passenger, from `Rolling`; the wheel is not in his hands and his dials are not drawn.
- The others': the same meshes, moved by the graphics card's dynamic buffer as the driven one is, the far mesh beyond 60 m (a bicycle 30), nothing beyond the chunks that cars are drawn in, and none when the buffer is short (as `Online::draw` has it). Wheels turn by the way gone; the cranks while a bicycle does not slow down.
- **Who sits in them:** on a bicycle the figure rides (`Character::ride`). In a car the figures sit and are seen through the glass, if that looks right with the car's own seats; if it does not, only the names stand over the car. Whoever sits somewhere is not drawn on foot. The names of all who sit in a car stand over its roof in one line.
- **Sounds:** the engine, tyres and freewheel of the nearest three others (`Emitter`, with their own movement, so that a car that goes by is heard to), the engine's speed worked out from how fast it goes and gathers speed. The bell, the clatter and the crash from `Session::heard`.
- `FANG_ONLINE_LOG` says what one sits in and where it is, and the vehicles that are drawn, for the checks.

**Checks:** `check-together` with `Led` at the wheel: the lines of the lane stay word for word as they are, and a deliberate break in `Led` is shown to be caught, since the test and what it tests change together here. `check-online`: the first browser drives off, the second sits beside, the Windows exe looks on; all three have the car in one place, and the exe has a picture of it. `check-cars`, `check-bikes`, `check-frames`: the game for one is as it was, to the picture. By eye: a parked street, a car that goes by, a cyclist, two in a car, by day and at night.

#### As built: going ahead (V4b, piece one)

- **`Led`** (`worldlib/src/led.rs`) keeps each unanswered input with its turn and with where it left the feet or the ride. At the wheel a `Now` only says what is answered; the `Ride` behind it is compared bit for bit with what was here after that input, and if it differs, the inputs after it are driven again from the server's. What is seen of the difference is eased away, the heading too. After a fall the server's word decides which input was the fall's (`Seated` with no record and place 1, then the `Now`).
- **The scripted drivers** (`netwalk/src/rides.rs`) go by `Led` and netplay. They keep a clock of their own and give `Led` one input at a time (`Led::input`), so that their keys can change at a given input; `Led::askew` sends the steps of another turn, for that one line of the check. The check's lines are the same.
- **The game** (`shared.rs`): F takes the nearest vehicle in reach, one that stands or lies or one that somebody sits in; R takes a free wheel; `Game::ride_prompts` gives the screen what both would do, key and words. In a shared world `bike_in_reach` and `car_in_reach` find nothing: the server has the vehicles.
- **Aboard** one's own car is drawn from `Led` between its last two steps, a passenger's from `Convoy::rolling`, and before the first word of the server from where the record has it. A car or bicycle is told by its kind; other kinds are let be.

#### As built: seen and heard (piece two)

- **What stands and lies:** a chunk's group asks `fleet_in` when `shared` and keeps the chunk's `fleet_mark`; `stream` re-asks, at once, the groups whose mark is another one after `fleet_version` has moved. `others()` keeps what turns (wheels, cranks, a car's drivetrain), by record.
- **What rolls** (`worldvk/src/onlinefleet.rs`): cars and bicycles of the convoy, the nearest first, in the chunks that cars are drawn in, none behind the camera. When the frame's vertex buffer runs short the farthest are left out; 1.5 MB is kept free, so that the buffer still grows when vehicles fill it. Every other kind is skipped. 16 cars near are about 125,000 vertices of 20 bytes (2.5 MB), far 77,000; 16 bicycles near 44,000, far 7,000. No frame times were taken.
- **Lamps:** by night the head and tail lamps of those that roll glow, by their vertices' material. The light that falls on the road stays one's own car's; no shader changed.
- **In a car** the figures sit, seen through the glass, faintly, and looked for within 90 m only. The seats are `carbody::seat_at`, sunk so that no head comes through a roof. Pickup, truck and ambulance have no rear bench: those two places are named and not drawn. One's own figure sits in one's own car and aircraft too, in the game for one as well (`worldvk/src/seatdraw.rs`: a figure of the renderer's own, in the richer look only), but not while one looks out of the cockpit. The driver's hands are closed round the wheel's rim at ten to two (`carbody::wheel_held`, `Seated::hold`, `bikepose::reach_rim`), as the helmsman's of a motor boat and the ferry are and the rower's round the oars; everybody else's lie open in the lap.
- **Names:** one line over a car, with the distance as for one on foot. Lines of cars that stand close can overlap.
- **Sounds:** the nearest three others within 250 m. One's own engine, tyres and freewheel are heard in a shared world as they are. One's own bell rings as it is: `Game::update` calls `Bikes::bell` in a shared world too, so it rings once `show` has put one in the saddle. One's own fall is heard only through `Bikes::spill`, which only the game for one calls: **piece one has to call it** when one comes off. One's own car rings once when `show` is first given a `bump` above 0.
- **The log:** `worldvk: online: wheels sits=ID:PLACE@X,Y car=ID@X,Y:WHO+WHO bike=ID@X,Y:lies` (`sits=-` on foot; who `-` for nobody). It names what rolls and is drawn, and what stands or lies with a record.
- **Checked:** `check-cars` has the keepers, the sounds and what is told in a shared world. `tools/check-online-vehicles.mjs` (two in a car, a third who looks on; `check-online` runs it) passes since piece one is beside it.

#### Aircraft, jumps and parachutes (V4c)

Everything of V4a and V4b holds; this says what is different in the air. The physics is V1's and V3's (`ride::fly`, `ride::dive`) and is not touched.

**Kinds** in `fleet.rs`: `BOAT` 2 (below), `PLANE` 3, `HELICOPTER` 4, and `DIVER` 5, which is a ride and a `Roll` but never has a home or a record.

**Which there are:** one An-2 and one helicopter on every airfield's spots (`flight::spot`), named by the chunk that the spot is in and `n` 0. Air traffic (`traffic.rs`) stays off in a shared world.

**What of them is solid:** the three circles of the fuselage that push a walker away in the game for one, as obstacles of a kind of their own (`KIND_PLANE`), last in the chunk's list. One walks under the wings. So a car, a walker and another aircraft run into a parked one by the rules there are.

**The ride** is `AirRide` and a counter: for how many steps nobody has been at the stick (186 bytes). `fleet::step` with a press flies; without one it is V1's aircraft without anybody, in fixed steps: the An-2's stick let go and its lever creeping back after 10 s, the helicopter's cyclic lying over. It needs `&mut World`, for the airfield that it looks up.

| | |
|---|---|
| The line of the pilot breaks | he keeps his seat for 15 s, and the aircraft flies as if nothing were pressed, not as if nobody were there: a helicopter does not tip over because of a bad line |
| A press that does not count (another turn's) | **"Nothing pressed" goes by what one is in.** `fleet::still` keeps where one looks, which is right on foot, in a car and on a bicycle; at the stick the same numbers are the stick and in free fall the way one turns to. So it takes the ride: an aircraft's stick is in the middle, and a diver goes on facing as he does. Else a passenger who looks aside and presses R would kick the stick |
| The pilot jumps, or is gone | it flies on alone as in V1. A passenger's R takes the stick |
| It hits something, or the ground too hard | `Went::fell`: a wreck. Whoever is aboard is carried off as somebody a zombie has caught is (`Moved`, a new `why`: 2). The wreck falls, lies, and is a record with `how` `WRECK` (5): seen, solid, not to be got into, gone after 10 minutes |
| It stands with nobody aboard | the engine is cut and runs down (below), then a record that stands, there. Two hours, as a car |

**The engine** (protocol 15) is the aircraft's, not the pilot's: `Plane::running`, a bit of `AirRide::flags`. The first power asked for starts it (the lever up, the wheel), and getting in does not. A rotor takes 8.4 s from standing to flying, the An-2 3.5 s to its idle, with no power before; the rates are `winds_up` and `winds_down` in `helicopter.rs` and `model.rs`. Whoever leaves it standing cuts it (`shut_down`), and it runs down by itself (`run_down`: 17 s, and 7), whoever gets in or out meanwhile. For that long an empty aircraft rests not yet: it stays in use, told of as what rolls is, and is solid to nobody, as one with somebody in it. In the game for one it is solid all the time.

**How a wreck lies** nobody can work out from its place (it may be on a roof, on its nose): `Stand` and `Tell::Stands` get `z`, `pitch` and `roll` (8 bytes), 0 for everything else, whose height is the ground's. `fleet_put` and `is_drawn` take the new kinds and `WRECK`, and refuse the rest as now.

**A save or a restart while something flies:** a vehicle that is in the air is not taken from a save; its record is gone and the seed's stands on its spot. Whoever sat in it or fell is put on the ground below, by the same function as one who is forced out. An aircraft in use that stood on its wheels stands there, as a car does.

**Getting in and out.** `reaches`: 6 m from the fuselage's axis, as for one. An-2 8 places, helicopter 4, the pilot's first. `Leave` on the ground and slower than 5 km/h: beside the door, then on the other side, then round about. In the air (off the wheels and higher than 3 m): **a jump, from every place**. Between the two it is refused ("Too fast to get out").
The holding of F for half a second is the client's; the server does not ask for it. Forced out in the air (no line for 15 s, the keeper's `off`): on the ground straight below if there is room and no sea, else a spot as for one who arrives.

**In the air.** Somebody who has jumped has a `DiveRide` in place of a seat (`Seating::dive`). He takes his inputs as on foot, each one step of `ride::dive`; `Feet` follow him, so eyes, saving and who is near go on working. The parachute opens by itself (`auto`) in every shared world. He opens no door, takes nothing, strikes nobody, and no zombie sees or catches him before he is down.

- **Turns:** a jump is one, as any way out of a seat. **Landing is not:** it follows from the input, both sides know it at the same one, and what is pressed on the way down goes on as walking.
- **Told:** `Seated` with `id` 0 says in `place` how he is on foot: 0 got out, 1 fell, 2 taken out, and now **3 jumped** (a `Ride` of kind `DIVER` follows every `Now` until he is down) and **4 landed** (the turn as it was). So a client that had him down too early or too late knows it from `Seated` and from whether a `Ride` comes, and walks or dives the rest again.
- **Landing** is `fleet::lands`: from `Landed` to `Feet`. On a roof that walkers know he stands there; on one that they do not (a closed house) he is put down beside the wall. In the sea he swims.
- **Harm:** what would kill a healthy figure in survival carries him off (`why` 3); less does nothing until slice 5 has health.

**How others are told.** `Roll::pitch` and `roll` become 16 bits, 65536ths of a turn (25 bytes a vehicle): in 256ths a passenger's horizon would jump by a degree and a half. Cars and bicycles go to servers as protocol 9, so this is protocol 10; a save's layout is as it was, format 6. Aircraft are told within 3 km, all else within 1 km as before. For an aircraft `wheel` is how fast the engine turns (0 to 255 of the most).
A diver is in the same list: `id` is 2^31 + his number, and the fields are his: `pitch` how far he is tipped, `roll` the turn (32768 straight), `wheel` how far the canopy is open, `speed` the brakes. A record's number stays below 2^31: the next one after the last is 1, and a save with a higher one is not taken.

**The client.** `Led` goes ahead in the air by the same way as at the wheel: aircraft for the pilot, `ride::dive` for one who has jumped, the change to `Feet` at the landing by the same step. What the keys mean is `Flight`'s (the mouse's stick and its creeping back are kept by the client, the `Press` has only where it is); toggles for flaps and hover stay presses, since the line loses none, and a wrong guess is put right by the next `Ride`.
`Flight` gets what `Cars` and `Bikes` have: `shared`, `show` (one's own, for the picture, the dials, the ear and the cameras) and `others`. A passenger has the outside camera, or looks out of the cabin; he has no dials.

**The frame** (what the pieces of V4c share): `flightkeys.rs` makes presses of the keys (`Flight::press_of` at the stick, `Game::dive_keys` in the air); `flightshown.rs` takes what is to be seen of one's own, once a frame after the inputs: `Flight::show` a `Stick` (the ride after the last two inputs, how far between them, what is left of a correction) or the seat of a passenger with its `Rolling`, `Game::show_fall` a `Fall` in the same way, `Game::show_landing` the end of one. `Flight::aboard` is true for both, `at_stick` for the pilot. In `Convoy`, `rolling` has the flying aircraft (`steer` is how fast the engine turns, 0 to 1) and `falling` the others who have jumped.

**Seen and heard:** aircraft on their spots, in the air, alone and as wrecks; propellers and rotors by `wheel`; the nearest two others' engines, which one hears for as far as one sees them; divers with their canopies and postures, the colours by the player's number; a canopy lies where one came down for as long as in the game for one; names over the aircraft as over a car.

**Checks.** `check-step`: `fleet`'s aircraft, with and without somebody at the stick, and a jump from them, on four builds. `check-together`, a lane of its own: one flies the An-2 with three aboard; one pulls, one leaves it to the device, one goes out too low and is carried off; the pilot jumps too, the aircraft comes down alone and its wreck is told to all; then a helicopter, whose passenger takes the stick in the air. Every `Ride` that is told is, bit for bit, what the game had at that input. `check-saves`: an aircraft left in a field, and a player saved in one that flies.

#### As built: aircraft seen and heard

- **One's own** (`worldlib/src/flightshown.rs`): `Flight::show` puts the plane between the last two steps, with what is left of a correction moving and turning the picture, and `Plane::show` (flightlib) lets the chase and fly-by cameras go on from where they were: at 60 pictures a second from 30 steps both move evenly (`check-cars`, `a.smooth`). The propeller turns by the engine's speed; no step has it. V changes the camera; a passenger has no dials, numbers or warnings, only the holding of F and "R Take the stick" while the first place is free. His look out of the cabin is from the seat in the two front places, and from outside the window at his side behind them: the cabins have no inside. `Game::show_fall` and `show_landing` move figure, camera and canopy as the game for one does; what a landing costs is the server's.
- **The others'** are in `Flight::others`, once a frame: the flying ones of the convoy out to 6 km, with nobody aboard too; those that stand and the wrecks where records have them, and the seed's on their spots, as far as one's own parked one is seen in the game for one. One that stands is level on the ground at its spot; its height and pitch are settled once for each kind. A wreck lies by its record's `z`, `pitch` and `roll`. Aircraft are drawn with one's own (`main.rs`), the nearest first, none behind the camera and none that does not fit the frame's vertex buffer.
- **Aboard** another's aircraft the figures sit at their places and are drawn within 90 m. They are seen through the glass of the helicopter's nose and doors and of the An-2's canopy, which show a plain cabin (`an2.rs` `cockpit`, `helicopter.rs` `cabin`); the An-2's round windows and the helicopter's rear quarter light stand on a solid wall with a dark ground. Nobody who sits or dives is drawn on foot.
- **Divers:** `flightshown::pose_diver` tips the figure and brings his legs under him; the canopies are made with one's own (`Game::parachute`), with less to them beyond 80 m, the colours by the player's number (one's own too). The name is over the canopy. No server says that somebody has landed where the client draws him: who is no longer told of and was lower than 6 m with a canopy out has come down there, and it lies for 8 s.
- **Sounds:** the engines of the nearest two others within 3 km, with the Doppler that their speed over the ground gives. An aircraft that was in the air or rolling and whose record turns into a wreck is heard to crash, so a server need not say so. One's own engine, wind and canopy sound as in the game for one.
- **The log:** `wheels` has `plane=ID@X,Y:WHO+WHO` and `heli=...` as for cars, and `diver=WHO@X,Y` for each other in the air.
- **With no server:** `FANG_SKY=NAME` puts made-up aircraft and jumpers in (`worldvk/src/skyscene.rs`); `tools/sky-shots.sh` takes the pictures. `check-cars` has the lines `a.*` (`carcheck/src/sky.rs`). `tools/check-online-vehicles.mjs` has a step for an aircraft.

#### As built: going ahead in the air

- **`Led`** (`worldlib/src/led.rs`) at the stick is as at the wheel. A fall that the server's word takes up again lays its canopy anew when it comes down. After `Seated` with `id` 0 and place 3 an input moves nothing until the first `Ride` of kind `DIVER`; from then each is one `fleetair::dive`, kept with where it left the `DiveRide` and compared bit for bit. The landing is taken by the same input (`fleetair::lands`) and walked from there. Where the server's word is otherwise it decides: a `Ride` after the input that one came down with here brings the fall back and the inputs since are fallen again; `Seated` with place 4 while one still falls here puts the figure where the server has it and lays the canopy there. Jumping is not guessed.
- **At the stick** what is tapped or turned between two inputs (flaps, assist, brake, the wheel's notches) goes with the next one, and the R that took the stick is not the flaps' R while it stays down. An aircraft that crashes is not a fall from a bicycle.
- **Keys** (`flightkeys.rs`): `Flight::hands` (`flight.rs`) is what the game for one and `press_of` both read, so the same keys give the same flight to the bit in steps of 1/30 s. The mouse's stick travels in 32767ths and the arrow keys on top of it are added in the step: measured apart from the game for one by under 2 mm after 60 s (both aircraft). The parachute's Space is down in every input until the canopy is out.
- **The game** (`shared.rs`): F takes the nearest aircraft in reach, not one that flies overhead; on the ground and under 5 km/h F gets out; held half a second in the air it jumps (the bar is `Flight::jump_progress`), and in between one is told "Too fast to get out". At the stick the aircraft says whether it flies; a passenger's is reckoned from where the others see it, over the terrain (not a roof), which is only for the prompt and the hold: the server decides. It is reckoned once a frame, after the ground under the aircraft is made sure of (`Led::up`: what is streamed later in the frame goes by the camera and may take that ground away again), and with no report of the aircraft at hand F is neither offered nor taken. In the air there is no E, no blow and nothing of the ground in the bag's window.
- **Checked:** `netwalk air` (in `check-together`; no server). The players are the game itself, driven by keys and the mouse with netplay's session, against a stand-in in the same program that steps `fleet::step`, `fleetair::dive` and `walker::walk` by the rules above, over a line with 120 ms of delay each way that loses five in a hundred of the reports and of the inputs and breaks for 5 s: an An-2 takes off (F refused on the roll, the wheel's notches counted), turns and lands; jumps with the canopy pulled, left to the device and too low; the server having one down sooner and later, so that each side lands first once, inputs taken otherwise, and a crash; the helicopter's stick handed over in the air. What the stand-in takes for the server's way is in `netwalk/src/air.rs`. Its parts run side by side.
- **On the real server:** `netwalk airlive` (`check-together`, `--only live`: alone), the same players with 100 ms of delay each way: an An-2 goes up with two, one jumps and pulls, the pilot jumps and leaves it to the device, a third sees them from the ground; a helicopter goes up with two, one jumps too low, and the other lets it come down too hard. Of 1918 `Ride`s of the pilot's not one was other than what his game had.

#### As built: aircraft on the server

`worldserver`, as written under "Aircraft, jumps and parachutes"; its scripted players are `netwalk/src/airmen.rs`, run by `tools/check-together.sh` (`--only air`: alone) and by `tools/check-saves.sh`.

- **One stick, one rule.** An input that does not count is `Ride::still` for who is at the stick or the wheel, `fleet::still` for all else, and `still_diving` in the air.
- **A crash** is noticed where the ride takes its step, with somebody at the stick or nobody (`Rides::crashed`). Everybody aboard is carried off by the function that a zombie's catch uses (`Island::carried_off`). A wreck goes ten minutes after it has come to lie, not after the last one was in it: one that nobody was aboard any more would otherwise be gone as it landed.
- **A pilot without a line:** the aircraft gets `still` in every step, and only an aircraft does. A car rolls out as before. The same goes for who has a line and has sent nothing for a second (`Player::has_keys`): a browser's page that is not shown sends no inputs, and an aircraft would hang in the air with everybody aboard, a jumper beside it. He keeps his seat, since his line is there.
- **Jumping.** `Seating` has the dive. Whatever asked whether somebody is in a seat now asks whether the figure is off the ground (`Island::is_up`): doors, cupboards, things, fists, getting in. Zombies do not see, hear or catch one in the air. A line that comes back finds the dive as it has gone on.
- **A save** has a player who flew or fell on the ground below (`Island::on_the_ground`): only the server that writes knows that somebody was in the air. A record is taken from a save only if its ride stays, so a lying wreck goes with a restart as well. The format is still 6: no byte of a record's layout changes (kinds and lengths of rides are new), and `check-saves` reads a save that the server of before wrote (`tools/fixtures/save6-vehicles.bin`), its car and bicycle where they were.
- **Heard by zombies:** an aircraft that moves, as a car at its loudest; a crash as a car's, but no `Heard` is sent for it: the players' games sound it from the record that turns into a wreck. A wreck that falls runs no engine.
- **In two browsers:** `netwalk air-carry` puts them beside an An-2 at the end of a runway, so the aircraft step of `check-online-vehicles` runs.
- **Not checked:** that nobody gets into a wreck while it still falls (one that has crashed is not slow, so it is refused as any vehicle that moves; nobody can walk up to one that falls), and going home after two hours for an aircraft (the same code as for a car, which is checked).

#### Boats and the ferry (V4d)

The rules are in `fleetboat.rs`; server and clients call them through `fleet.rs`, as for every kind. Everything of V4a and V4b holds; this says what is different on the water. The physics is the game for one's (`ride::sail`) and is not touched.

**Which there are:** the boats of the game for one: 143 rowing boats, 16 motor boats, the ferry at her landing. They are not found chunk by chunk: `boats::survey` goes once round the coast (0.1 to 0.2 s, when the fleet is switched on) and names 158 berths; a berth's boats are worked out when somebody first asks about a chunk they could lie in (1 to 3 ms). The answer does not depend on who asked when. `Home::n` is the number within the chunk, a `Stand`'s `style` says which kind of boat (`ROW`, `MOTOR`, `FERRY`).

**Solid** while she lies: a small boat is one box, the ferry her hull, rails and wheelhouse, over two or three chunks. Her deck is something to stand on (`World::rafts`), wherever she lies and only while she does.

**The ride** is `BoatRide` (85 bytes). With nobody at the wheel nothing is pressed, and she glides until she is slower than 3 units a second; then she lies there, and a record says so. She stays where she is when the server starts again, on the open sea too.

**Places:** rowing boat 2 (at the oars, looking aft; on the stern bench, facing the rower), motor boat 4 (at the wheel, beside it, two on the bench behind), ferry 8 (in the wheelhouse; seven who stand at the rail and look out). `fleetboat::place_of` says where, how high and which way.

**Getting off** below 90 units a second: ashore, if dry or shallow ground is within a few steps; else on to the ferry's deck, if she lies; else into the water beside the boat, swimming. So that the last one off the ferry finds a deck under him, **the server lets her lie first**: with nobody else aboard and slow enough to get off, the record is put as standing before `fleet::beside` is asked. Who gets off while others stay aboard and no shore is near is in the water.

**Told:** a `Roll` as for a car. `wheel` is the steering, `speed` the way she makes ahead; `pitch` and `roll` carry the oars' place in the stroke and how hard the engine works (`fleetboat::told`, back again with `parts`). How high she floats, her swell, trim and lean each client works out from the water it has: nothing of that is a rule.

**Zombies:** a motor boat and the ferry are heard as a car is, a rowing boat is not. Who sits in a rowing boat can be seen and caught, as on a bicycle; in the other two not.

**Checked** in `stepcheck`'s `boats.rs`, on four builds: a shared world has the boats of the game for one; eleven of them go out and are left, with the same bits in both kinds of world at every step; solid and listed once wherever they lie; whoever gets out stays where he was put; the last one off the ferry stands on her deck.

#### As built: boats on the server

`worldserver`, as written above; its scripted players are `netwalk/src/crews.rs`, run by `tools/check-together.sh` (`--only boats`: alone) and by `tools/check-saves.sh`. Protocol 11; no byte of a message or of a save changed (format 6).

- **Lying first** is done for the ferry only, when the one who gets off is the only one aboard and she is slower than one gets off at: she is stopped dead and `Stands` says so from that step on.
- **Her deck goes with the first one who gets in**, at any place, since a vehicle in use rolls for all. Others on it swim with their next step; one who sends nothing for a second is stepped by the server.
- **A boat that comes to lie** pushes whoever is in her hull out (`fleet::clear`, everybody on foot). The ferry is too big for that (box by box one goes from one part of her into the next), so who swims or wades where she comes to lie is put on her deck. The server sends no message of its own for it: the next `Now` has him there.
- **Swimmers** get into boats and into nothing else (`Rides::board`).
- **A save** has who was aboard a boat ashore or swimming beside her, and who was aboard the ferry at the first place at her rail, on the deck that is there when she lies after the restart.
- **Zombies:** a motor boat and the ferry that move are heard as a car is, and hide who is aboard; a rowing boat does neither. No sound of a grounding, as in the game for one: a boat's `bump` is dropped.
- **For the clients,** in the order of the messages of one step: getting in or off is `Seated`, the report (`Now`, and the driver's `Ride`), then `Stands`. After getting in it has how 4 (rolls), and from it the ferry has no deck. The last one off the ferry gets `Seated` with id 0 and, in the same step, `Stands` with how 1 (stands; it can come twice), while his `Now` already has him on her deck: a client that walks him on from there has to take the `Stands` first.
- **Not checked:** zombies and boats (they would have to come to the water by chance), somebody forced off the ferry last, somebody swimming where a small boat comes to lie, a place that a forced way out finds no room for, and going home after two hours (the same code as for a car).

#### As built: boats seen, heard and rowed

The keeper of the game for one, `Boats`, is kept in a shared world too, with what `boatshown.rs` adds. Nothing moves a boat there: it draws what the records, `convoy.rs` and one's own going ahead (`Led::boat_shown`) say.

- **Lying:** the seed's are still meshes as at their berths, a record's rides the swell. A few chunks are asked a frame, again when their records change. How high a boat floats, her swell, trim and lean are the game for one's, worked out by each client.
- **Others':** the oars, the propeller's work and the rudder from the report; the turning, which is not told, from the headings of one picture and the next.
- **One's own** is shown as in the game for one: oars or wheel by its keys, the chase camera, the wake, the sounds. A passenger's too; at the ferry's rail the figure stands.
- **Figures and names:** the rower in the rowing pose, others sit with their hands in the lap, seven stand at the ferry's rail. The names are one line over the boat.
- **F and R:** between a boat and another vehicle the game for one's choice. F says "Row", "Drive boat" or "Take the wheel" (the ferry), and "Get in" when somebody is at it; R "Take the oars" or "Take the wheel". Who swims is offered boats only.
- **Sounds:** the engines of the nearest two motor boats or ferries of others, and the oars of the nearest rowing boat of another within 120 m.
- **One wake:** the renderer takes one line, so only one's own boat leaves one. Another's motor boat and ferry leave none.
- **Checked:** `carcheck`'s `boats.rs` (no server); `netwalk/src/boatlive.rs` on the real one (`check-together.sh --only boatlive`), where on a line that loses nothing no `Ride` differs from the game's own, and getting off the ferry last corrects nothing; pictures by `tools/sea-shots.sh`.
- **Not checked:** walking a ferry's deck across the border of two chunks as such, climbing from the water on to a lying ferry's deck with the game, a gamepad.

#### The loose ends (V4e)

Protocol 12; the save stays format 6. The rules are worldlib's (`cardrive.rs`, `fleet.rs`, `felled.rs`), checked in `stepcheck`'s `fences.rs` on four builds. What the driver's own game can know goes into the step that both ends run; the rest only the server decides, and the driver is corrected as by any `Ride`.

**Through fences.** In the step, and without the step changing the world or remembering anything (`cardrive::Lets`): nothing stops a car that gives way at its speed (fences, hedges, benches and small posts from 170 units a second, lamps, trunks and sheds above 250, as in the game for one), **and nothing that can give way stops it that it is in already** at the start of the step. A thing the car is in now and was not before is broken, and the car keeps 0.86 of its speed for each. So the drive is the same to the bit whether the world has been told that the fence lies or not, and a driver who goes ahead needs no luck with the timing.

- The server fells what was broken when everybody has moved (`World::fell`), and tells everybody `Broke` as it tells of a door: a report in that step, `Broke` right after it. The client fells it then, and walks and drives the steps since again. Splinters and the crack its own game shows at once.
- A list says what lies: at most 512 things in the world, by kind and exact place. The chunks' lists are the seed's without them, each in its old place, the same whenever and in whatever order they fell. The world's edits, its stamp and the seed's bicycles, which are worked out from where fences stand, do not change. On a client the picture alone is built a second time without them.
- If the list is full the fence stays, and the car goes through it all the same.
- They stand again after 2 h, when nobody is near, **and when the server is started anew**: they are not in the save.
- A car that only leans on one pushes it over after 11 steps with the pedal down (`leans_on`): the server's to say.

**A car that is stuck.** The server counts the steps in which a car is driven and stays where it is (`fleet::stayed`; the handbrake is no driving). After 30 it stands on the nearest free ground with room to go on (`fleet::works_free`, the rule of the game for one). The count is not in the ride's bits, so neither the message nor the save changes.

**A car that waits with somebody in it is solid** (`HELD`, a new `how`, 6): after 30 steps at rest, cars only, and not while another car in use is in it. To its own steps its box is not there (`Way::own`, by its exact place, on both ends). It rolls again from the end of the step in which it has moved. The record keeps `ROLLS`; `HELD` is only for `fleet_put` and `Stands`.

**Who is in the way of a car that moves** (`fleet::Bumper`; after the vehicles have moved, on the server only): somebody on foot is pushed aside, out of its middle line, by half of what the car goes and 3 units a step, walls permitting; not hurt, whatever the speed. A zombie falls at 3 m/s or more, by the way a punch takes, and the car keeps 0.9 of its speed for each; a slower car pushes it aside. Everybody near hears the thud (`Heard` 5), the driver too.

**The server's console**: `vehicles` (each record: its number, what, where, how, who sits in it), `home NUMBER` (that one goes back to its place if nobody sits in it, whoever is near), and their number in `status`.

#### As built: the loose ends, the rules and the players' side

- **The rules** are `cardrive::drive_on` with a `Way`, `fleet.rs` ("a car against what is in its way") and `felled.rs`. The game for one drives by the same function without a `Way`, and its numbers are what they were. `stepcheck fences` runs their part alone (25 s).
- **Shown** (`splinters.rs`): planks, a falling trunk or post, and a crack, by the pieces of the game for one. One's own as soon as one's game goes ahead through it; another's on `Broke`, thrown the way of the nearest car that moves, within 100 m. If the server should not agree, the planks have flown and the fence stands.
- **The picture** of the chunk is made again without the thing by the queue that makes chunks, so a few frames after `Broke`, twice the work of one chunk. What is solid changes at once.
- **A picture of it** without a server: `bash tools/sea-shots.sh fence`.

#### As built: the loose ends on the server

`fences.rt` has the list of what lies; the rest is in `rides.rt`, `horde.rt` (zombies), `island.rt` (`make_way`: people) and `keeper.rt` (the console's words). Its scripted players are `netwalk/src/loose.rs` (`check-together.sh --only loose`) and the lane `runs` of `check-horde.sh`.

- **The order in a step:** everybody moves; who is in the way of a car is pushed; what was broken is felled; what the keeper sends home goes; a car that waits becomes solid or rolls again; the zombies move, and fall. Then the report, the records and `Broke`. What has lain long enough stands again one a step at most.
- **Only the server** pushes people and zombies and slows the car for a zombie, so a driver who runs one over is corrected by one `Ride`, and somebody who is pushed by the reports while it lasts. Nothing else of the drive is corrected, through fences too, with 100 ms of delay and 40 ms of unevenness.
- **Who holds a car against one that waits** is put on free ground after a second, as one who holds it against a wall is.
- **A car left where a fence lay** is in it when the fence stands again. That does not stop it: nothing that gives way stops a car that is in it already.
- **The console** (`console.html`) lists the vehicles that somebody has touched, with a button that sends one home.
- **Told to 3 km:** cars, since they are drawn as far ("Seen from very far away"); boats and aircraft to 6 km, bicycles to 1 km.
- **The count of a stuck car** begins anew with an input that does not count (one that came too late, or of another turn).
- **Not checked:** somebody who arrives while a car waits, getting in and out of one that waits, a walker under a car as it becomes solid, `home` on a vehicle with somebody in it, the limit of 512, and the two hours in real time (the lane makes seconds of them).
- **For the owner to change:** what was broken stands again after a restart; people are pushed and not hurt, however fast the car.

### In steps

Each is merged by itself and leaves a game one can play, but V4a and V4b go together ("The wiring").

| | What | Who sees what | Check |
|---|---|---|---|
| V4a | Records, places, the save, resets; cars and bicycles on the server; `fleet` | nothing yet in the game | `check-server`, `check-saves`; `netwalk` rides through a town with a bad line |
| V4b | The client: driving ahead and being corrected, others in and on them, their sounds | cars and bicycles together | `check-together` with two in one car; `check-online` |
| V4c | Aircraft, passengers, jumps, parachutes; vehicles with nobody at the wheel | flying and jumping together | `check-together`: one flies, three jump |
| V4d | Boats and the ferry; whoever drives into the sea | everything | the same, in the surf |
| V4e | Fences, freeing a stuck car, a waiting car that is solid, people and zombies in the way, the console's words | cars that can be driven hard | `check-step`; `check-together` and `check-horde` with a car |

Each protocol number is a new one for staging, so staging gets V4b, V4c, V4d or V4e as the owner says, not each step. (Aircraft before boats: the owner, 26 December 2026.)

**What to measure in V4a:** steps with 16 driving through 16 towns (rooms are made round an eye: a car needs walls and not rooms, so an eye in a vehicle should ask for none), and with 4 aircraft (V3: 3 % of a core each).

**For the owner to change:** players are not hurt by other players' cars; 2 h until a vehicle goes home; every airfield has its own An-2 and helicopter, so there are many of them on the island. In the air (V4c): the parachute opens by itself in every shared world, which has no hardcore mode yet (alone it does not in hardcore); a hard landing does nothing short of what kills; a crash carries everybody aboard off.

## Back again, and never stranded

The owner, after flying (26 December 2026): the plane one jumps out of seems to vanish, it should go on and crash; vehicles should come back after a while like other things; and who flies to the southern island can be stranded there, the ferry was at neither dock.

**What had happened.** The empty aircraft did fly on and crash, but it was drawn only as far as the chunks are, about 750 m: ten seconds after the jump it was gone from the picture. In the game for one, a car, a bicycle or a boat stayed where it was left for good, the ferry too, and the two aircraft at whatever airfield they were left. (A shared world has sent used vehicles home since V4a, and every airfield there has its own two aircraft.)

| | In the game for one | In a shared world |
|---|---|---|
| Goes home, unseen | 30 minutes after it was left (`homing.rs`, `AFTER`) | 2 hours after |
| Unseen means | nobody within 360 m of where it is or of its place; 1.5 km for aircraft and the ferry | nobody near |
| A crashed aircraft | a new one stands on its spot after 10 minutes, nobody within 150 m | the same |

- **A way off the island.** A motor boat always lies made fast at the isle's landing, in both modes (`boats.rs`, `MOORED`), the ferry goes home like the rest, and in the game for one the two aircraft wait at the isle's airfield when one comes there without them (`flight.rs`, `looks_in`). Each comes back when it was taken.
- Vehicles that are sent home are the player's own; nothing of it is a rule of the walker's step, and the world's stamp is the same. Boats of the seed were added at the end of their list for the same reason.
- `carcheck` has a line for each kind (`h.car`, `h.bike`, `h.boat`, `h.fly` and the others): never early, never where one could see it.

## Seen from very far away

The owner: vehicles should be drawn from very far away. Cars, bicycles and boats were drawn within 7 chunks (210 m), aircraft that stood within the view (750 m).

| | Drawn to | There it is, at 1080 lines |
|---|---|---|
| Cars, boats | 3 km | 2 pixels long |
| Aircraft, the ferry | 6 km | 3 and 6 pixels |
| Bicycles | 600 m | 3 pixels |

- **The list** (`worldlib/src/afar.rs`): what stands beyond the chunks its keeper draws, each once: never drawn twice, never missing. The seed's cars and bicycles are worked out from the seed by the functions the chunks use, nearest first, by tiles of 8 x 8 chunks. What the player moved comes from the keepers, what others moved from the server's records (every client has all of them). The seed's aircraft of a shared world are asked for by airfield, its boats one berth a frame.
- **Which chunks can have a car** the plans of the towns say, for a whole tile at once (`parkedcars::may_park`): a chunk's context costs 0.3 ms, and only one chunk in fifty has a car. With that it is half a millisecond a frame while the ring fills (about 20 s after the start; the nearest 1.2 km at once), and 5 us a frame after.
- **The drawing** (`worldvk/src/afardraw.rs`): one mesh for a chunk's cars, one for its bicycles, one for each of the others. Where its chunk is there it is an ordinary mesh, beyond it a landmark (`draw_landmark`). A car has a model of its own there, `carbody::speck`: the outline, windows, wheels and lamps of its shape in some 80 triangles, where the lighter of the two models near by has 1,600.
- **What moves** out there (`draw_rolling`): the others' cars are told of to 3 km, boats and aircraft to 6 km, bicycles to 1 km. An empty aircraft in the air is seen to 6 km as well, with somebody in it or not, and so is its wreck.
- Nothing of it is a rule: no obstacle, no sound, nothing in a replay depends on it. Without the distant terrain (`FANG_VK_FAR=0`) there is none of it.
- `carcheck` counts them against every car there is (`f.all`, `f.may`, `f.moved`, `f.shared`, `f.ferry`, `f.sails`); `carcheck sizes` prints what it costs.
