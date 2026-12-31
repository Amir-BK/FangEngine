# Scenes: units, orders and a cinematic camera

Asked for on 27 December 2026: something like ARMA's mission editor. An island by parameters, units on it (people, vehicles, zombies) with instructions, splines for
cameras, vehicles and patrols, and a cinematic camera with a focal length; to film the game, and as a step from a game to an engine. Made for agents first, usable by people.

**The idea.** A scene is one text file. The game plays it (`FANG_SCENE=FILE`), a script films it (`tools/film.sh`), an agent writes it. An editor in the game, when there is
one, writes the same file, as the pointer writes the lines of an edit file (`edits.md`). So there is one truth, it can be read in a diff, and nothing can be made by hand that an agent cannot make too.

- **Real units, not puppets.** A person of a scene is an NPC (`npcs.md`): it walks round things and through doors, its rounds fly and kill. A scene only presses its buttons, and with `fight` it lets go of them.
- **Vehicles are on rails.** They follow their path exactly, speed up and slow down as a car does, lean on the ground under their wheels, and an aircraft banks as its bend asks.
  The same film twice is the same film. They run into nothing, so the path has to be clear. A driver that steers by itself is a later piece.
- **The same frames give the same film.** Time is the sum of the frames' steps, nothing asks a clock, all dice have fixed seeds.

## The file

`world/scenes/example.scene`:

```
island film-one km 3
origin airfield
time 18:20
weather clear
length 14

path runway -110 0, -40 0, 20 1, 48 6
path crane 30 -14 up 1.2, 46 -9 up 2, 56 -4 up 4

vehicle jeep suv at -110 0 paint 2
person ann at 62 14 face 200 role scavenger gun rifle
person bo in jeep seat 0

at 0 jeep drive runway speed 60
at 7 ann walk 52 11
at 11 bo leave
at 12 bo walk ann

shot 0 to 5 on crane look jeep lens 28 to 50 ease
shot 5 to 9 ride jeep -7 2 1.8 look jeep lens 35
shot 9 to 14 at 40 14 up 1.5 look ann lens 50 aperture 2 focus ann
```

- **Places are metres** from the `origin`: the first number along its axis, the second to the right of it. For `origin airfield` the axis is the runway and the middle of the runway is `0 0`. For a town, or `origin X Y`
  (game units, as the console's `where` and edit files have them), the axis points east and the second number is south, unless `turn D` turns it.
- `up M` is the height over the ground or water *at that point*. Between the points of a path the height goes in a curve, and does not follow the ground: right for cameras and aircraft. People and cars are on the ground whatever `up` says.
- A place is `X Y`, `X Y up M`, a mark with metres from it or without (`port`, `port 40 -10 up 3`: in its own frame), the name of a `point`, or a unit's name (where it is at that moment).
- Angles are degrees in the same frame: `face 0` looks along the axis, 90 to its right.
- Names are words of letters, digits, `_` and `-`, and do not begin with a digit. Any line may use a name that a later line gives. `#` begins a comment.

| Line | What |
|---|---|
| `island NAME [km K] [relief off]` | the island: any word is a seed; K is 1.5 to 24, 3 without it |
| `origin MARK\|X Y [turn D]` | what places are counted from; `airfield` without the line. A mark: `airfield`, `town` (the nearest to the middle of the island, or without an `island` line to where a game begins), `middle`, `tower`, `memorial`, `port`, `village` (the fishermen's), `ferry`, `lodge`; of these last ones a small island lacks some. Their axis is the way one arrives, out to sea at the water |
| `edits FILE` | an edit file (`edits.md`) beside this one. Its `world` line names the seed, so for now it only fits an `island` that is one of the game's seeds |
| `time HH:MM`, `weather WORD` | the clock at the start (it goes on, as in the game); a weather that is held |
| `weathering N` | how weathered the buildings are, 0 (kept) to 100 (left for years); without it as the mode has it, 100 in survival (`bleak.md`) |
| `lights on` | street lamps and windows by night: the game has none, for there the power is out |
| `length S` | seconds; without it the end of the last shot |
| `point NAME P` | a name for a place |
| `path NAME P, P, ... [closed]` | a smooth curve through the places |
| `person NAME at P [face D] [role R] [mood N] [level L] [gun ITEM] [with ITEM] [tough] [side N] [wear PART VALUE] [tint R G B]` | `with`: another weapon it carries (more than one: `with` again); `tough`: nothing hurts it, so that a take ends as it is written. Also `in VEHICLE [seat K]` instead of `at`. Those of one `side` are friends. Until it has an order it stands still. `wear`: a part of its outfit as the console's `outfit` has them (`wear body woman`, `wear hair bob`; more than one: `wear` again), then in place of what its bag says; `tint`: its top in a colour of its own |
| `vehicle NAME KIND at P [face D] [paint N]` | sedan, hatch, estate, pickup, van, police, sports, suv, truck, ambulance, plane, helicopter, rowboat, motorboat, ferry (these on water that is deep enough), bicycle, bicycle2, bicycle3 |
| `text "WORDS" at P [face D] [high M] [deep M] [paint R G B] [side R G B] [from A] [to B] [rise S] [level] [drop M [loose D]]` | solid letters that stand in the world, with light, shadow and focus: M metres high, looking towards D (180 without it); from second A to B, coming out of the ground in S seconds. Each stands on the ground under it and leans with the slope, unless they are up in the air or `level`. `drop M`: they are let go M metres up, one after another, fall, bounce, knock against each other and come to rest on the terrain; most stay on their feet and one or two topple, `loose D` turns each up to about D degrees first, so that they tumble and lie as they fell |
| `zombies N at P [within M]` | they stand about there and notice people by themselves |
| `player at P [face D] [gun ITEM]` | somebody plays: outside of the shots the view and the keys are his. Without the line nobody is there, and nobody sees or hurts the camera |
| `at T NAME ORDER` | from second T on; the next order ends the one before |
| `at T zombies hunt NAME` or `hunt P` | all that are up go for somebody, or to a place; they still take who comes nearer |
| `at T time HH:MM [over S]` | the hour goes there in S seconds, always forward: sun, moon, shadows and lamps with it |
| `at T weather WORD` | another weather; it comes in about 8 s |
| `at T clouds N` | they go N times as fast (for an hour that flies) |
| `at T do COMMAND` | a command of the game's console, for what the game does itself: `do place house small {40 10} turn {face 90}`, `do npc bandit 3`. `{P}` becomes the console's numbers for a place, `{face D}` for an angle |
| `shot A to B ...` | the camera from second A to B |

**Orders of a person:** `walk|run|sprint|sneak PATH-or-P`, `hold`, `face P`, `aim P`, `fire P [for S]`, `strike P` (runs up to it and strikes with what it has in its hands), `draw ITEM` (it goes on with what it does), `reload`, `fight` or `live` (its own head takes over, as in the game: it may well run from ten zombies, and a `role builder` takes a house and boards it up), `jump [open M] [to P]` (out of an aircraft; the parachute opens M metres up, 250 without it, and is steered to P), `board VEHICLE [seat K]`, `leave`, `say warn|greet|contact`, `die`.
Somebody who sits and gets something to do on foot (`leave` too) gets out as soon as the vehicle stands.
**Legs and hands at once:** after `walk`, `run` or `sneak` to somewhere may stand `face P`, `aim P` or `fire P [for S]`: `at 9 bo run -13 -1 fire zombies` backs off and shoots (at about half the pace, and straight there, not round walls; who sprints cannot). `low` after `hold`, `face`, `aim` or `fire`: crouched.
For `face`, `aim`, `fire` and `strike` the word `zombies` is a place too: the nearest one that is up.
**Head and face** (beside whatever else a person does): `glance P [eyes D] [over S]` turns the head, and a little the chest, to a place while the body stays, and no more idle looking about; with `eyes D` the head stops D degrees short (to the right positive, -25 to 25) and the eyes go the rest. `glance ahead` turns it back. `smile K [over S]`: 0 to 1, the corners of the mouth up, one more than the other, a brow raised, the lids a little narrowed.
`at 2 ann glance 0 0 eyes -16 over 0.8` and then `at 2.7 ann smile 1` is a look over the shoulder into a camera at `0 0`.
**Orders of a vehicle:** `drive PATH speed K [through]` (km/h; it stops at the end of the path unless `through`, and goes round a `closed` one for ever), `stop`.

**A shot** has one place for the camera: `at P`, `on PATH`, or `ride UNIT AHEAD RIGHT UP` (metres in the unit's own frame); and after it, in any order:

| Word | What | Without it |
|---|---|---|
| `look P [to P]` or `look ahead` | what it looks at, or pans to over the shot; ahead: along the path, or where the unit faces | ahead |
| `lens F [to F]` | focal length in millimetres, on a frame 36 mm wide (full frame), over the shot | 35 |
| `aperture N` | the f-number: with it, what is out of focus blurs | everything is sharp |
| `focus P` or `focus M`, `[to ...]` | what is sharp: a place, a unit, or metres; with `to` the focus is pulled over the shot | what it looks at |
| `tilt D` | so many degrees up from what it looks at, or down (-) | 0 |
| `roll D` | the camera lies over, to the right | 0 |
| `bank K` | on a path: it lies into the bends, 1 as an aircraft would | 0 |
| `shake A` | a hand holds it: 1 is a calm one | 0 |
| `ease` | starts and stops softly: along its path, its zoom, its pan and its focus | even pace |

Where no shot is, the last one holds, or the player has his eyes back. Shots may not overlap. The wide format is the picture's own size: `SIZE=1280x536` is 2.39 to 1, and a lens keeps its width.

**A mistake says so**, as in an edit file: every bad line, with its number, what was expected and what was found; the game does not start (exit status 2). A path that leaves the island or an order for somebody who is dead is no mistake.

**A camera does not go through the ground and does not tremble.** Its path is told by a few points; where the ground between them is higher it is lifted, softly, so that it keeps over half of the height its points have (the log says by how much).
With whom it rides or looks at it goes by a spring, not by every bump of the road and every turn of a head. `shake` turns it, it never moves it. `build/stagecheck-rustc --things FILE.scene X Y R` lists the houses with what they are made of (only wood and render give way to a crowd, and a car comes slower out of brick), and what a car can go through, within R metres of a place. `bash tools/wsl.sh tools/check-camera.sh` measures each shot: the lowest place over the ground, and the trembling in mm.

**A car goes through** garden and farm fences, hedges, the airfield's wire, road signs, benches, bins, lamps, young trees, wild bushes and sheds, with planks and leaves flying, as in the game; trees it can fell fall to the side, and the walls of a house within reach (below) break before it, brick too, for it cannot stop. `at T NAME crash` (an aircraft): the first thing it touches from then on ends its flight. A petrol pump it runs into burns and goes up 2.5 s later. It throws zombies aside, not people.

Who is sent into deep water swims. A wake is drawn for one boat or swimmer, the nearest as the shot begins. `LOG=1` lists the marks of the island in metres of the scene.

**What it cannot do:** people move only where the chunks round them are loaded, about 720 m round the camera; farther off they wait. The blur needs the richer look with its
ambient occlusion (`FANG_VK_AO`), which films have. A scene cannot be entered in the middle: `FROM=20` plays the first 20 seconds without keeping them.

## Where things are

| File | What |
|---|---|
| `world/worldlib/src/stagefile.rs` | the file: `Scene`, its reader. Pure |
| `world/worldlib/src/stagepath.rs` | the curve and its length. Pure |
| `world/worldlib/src/stage.rs` | `Stage` in `Game`: who there is, the orders, the vehicles, the camera |
| `world/worldvk/src/stagedraw.rs` | vehicles and who sits in them on the screen |
| `world/worldlib/src/settle.rs` | letters that stand or fall on uneven ground: a small rigid body solver. Pure |
| `tools/check-camera.sh` | every shot of every scene: over the ground, and steady |
| `world/worldlib/src/letters.rs` | the letters: a heavy sans, drawn in code |
| `fangvk` `Gpu::set_lens`, `post_compose.frag` | the blur |
| `world/stagecheck`, `tools/check-stage.sh` | the checks |
| `world/worldvk/src/offline.rs`, `tools/check-offline.sh` | the frame that nobody waits for |
| `tools/reel.sh` | all scenes of a folder, joined |
| `tools/film.sh` | a scene to a film with its sound, and a contact sheet to look at |

A person sits in a vehicle by being taken out of `Npcs::list` and kept in the `Stage`, so nothing of the simulation knows of it: nobody can shoot who sits.
The vehicles are a `Convoy` (`convoy.rs`), which the keepers of cars, boats, bicycles and aircraft already draw for a shared world.

`FANG_SCENE` implies survival (the NPCs live there). Without it nothing here runs and every frame is as before.

## What a lens is here

The width of the frame is 36 mm: `fov_x = 2 atan(18 / F)`. 24 is wide, 35 plain, 50 to 85 for people, 200 for something far off. The game's own view (60 degrees high) is about a 18 mm lens at 16:9.
The blur of a point is the thin lens's circle, `F * F / (N * (d - F)) * |z - d| / z`, on that frame; it is cut at a fiftieth of the picture's width.
The farther a lens reaches, the more it shows of what is only meant for afar: stand-ins of houses and trees begin 720 m off (`FANG_VK_VIEW`).

## Offline

A game has 16 ms for a frame, so it draws less of what is far and builds what comes into view a little at a time: things pop up before a camera that flies fast or
comes near. A film can wait. `FINAL=1 bash tools/film.sh FILE.scene` takes it as it is to be, slowly: the showcase's 140 s, 7,000 pictures of 1920x1080 with blur, took 68 min, three scenes at once:

- **Nothing is on its way** (`FANG_OFFLINE=1`, `worldvk`'s `offline.rs`): before a frame is drawn there are all chunks of the view in full detail (1.8 km, not 480 m), all rooms
  within 420 m (not 90), all plants, stand-ins and maps. So a picture depends on where the camera is, not on how it came there; `tools/check-offline.sh` tests that.
- **Vehicles** keep their whole mesh (number plates, spokes) as far as they can be made out; in a quick look three times as far as in the game.
- **Detail goes farther:** five times as far as in the game, and more with a longer lens (up to ten): grass to 200 m, whole crowns to the horizon of a street.
- **Four samples a pixel** (`SUPER=2`) on top of the four at edges, so that nothing shimmers.
- **Blur by movement** (`BLUR=5`, in every film but the quick look): a picture is the mean light of five moments in the first half of its time, a film camera's shutter of 180 degrees.

Try with `SHEET=1`, look at a part with `OFFLINE=1 FROM=.. TO=..`, and take the film with `FINAL=1` last. The parts of a long one can be filmed at the same time (`FROM`, `TO`, each with a NAME of its own).

## The showcase

`world/scenes/showcase/` is the film of what the engine can do, as scenes that are filmed and cut separately. `SHEET=1 bash tools/reel.sh world/scenes/showcase` films
them all quickly and joins them (about 6 min); with words (`reel.sh world/scenes/showcase 05 ferry`) only those.
`FILM=1 FINAL=1 bash tools/cut.sh world/scenes/showcase/short.cut` makes the film of a hundred seconds: the list says which seconds of which scene, and how many times as fast, and only those are filmed.
Rehearse it first with `OFFLINE=1 SIZE=640x360` in place of `FINAL=1`: a scene plays out a little differently with other steps, so a sheet at 10 pictures a second does not show exactly what the film will. **Game** is what the game does by itself, only looked at; **staged** is told by the scene.

| Scene | Shows | How | Waits for |
|---|---|---|---|
| `01-title` | 3D title, night to morning, clouds | staged | |
| `02-flythrough` | sea, lakes, forests, town, snow of the mountains | staged camera, the game's island | |
| `03-cars` | all ten cars | staged | |
| `04-sky` | aeroplane, helicopter, two parachutes, sunset | staged; the fall and the canopy are the game's | characters |
| `05-sea` | motor boat, rowing boat, shoreline, swimming | staged; the swimming is the game's | characters |
| `06-ferry` | ferry with people on deck | staged | characters |
| `07-weather` | a day and a night, storm, snow, lit windows | staged | |
| `08-building` | somebody goes to take a house, by his own head (boarding it up needs a camera that stays out of the walls) | game (`live`) | characters |
| `09-night` | a fighting retreat: two run while two shoot, a machete, two cars that drive out through the horde | staged moves, the game's shots, blows and falls | characters |
| `10-placing` | houses, trees and a car placed live | the editor's commands | |
| `11-bicycles` | three bicycles | staged | characters |
| `12-port` | port, crane, lighthouse at evening | staged camera, the game's island | |
| `02-people` | four people from near | staged walk | characters |
| `13-fences` | a police car after a pickup, through gardens | staged drive, the game's breaking | |
| `14-crash` | an aeroplane ploughs into a block of flats and burns; the block comes down | game (`dive`, `raze`) | |
| `15-walls` | a pickup in by one wall of a house, out by another | staged drive, the game's breaking | |
| `16-charges` | a street brought down, house after house | game | |
| `17-fire` | a house burns by night, two get away from the horde before it | game | |
| `18-felled` | a pine falls on a house and opens its roof; the house comes down | game (`fell`) | |
| `19-street` | two run, the horde behind them goes up with the street | staged run, the game's blasts | |
| `20-siege` | the horde is drawn into a house, and the house goes up with it | game | |
| `21-lamps` | a pickup on the pavement takes the lamps with it | staged drive, the game's breaking | |
| not written | animals | game | animals |

Waits for "characters": it can be filmed today, but the new figures (branch `faces`) will replace those in it.

### Destruction

- **The crash.** `at T do dive {X Y} {face D} UP SPEED FROM` sends the game's own aeroplane (`dive heli` the helicopter): it goes on through what it strikes, blows up in there, and its broken wreck burns. It has no wings of a path: from farther off than about 130 m it climbs over what it is to hit, so try with `SHEET=1`. `at T NAME crash` is for a staged aircraft: it goes up where it first touches something, on open ground when its wheels or skids do, and what is left drops on its belly.
- **The collapse.** One crash does not bring a block of flats down: `at T do raze {X Y} cracks` does, some 5 s after it begins to crack.
- **What a crowd breaks.** Zombies take a door or a window before a wall, so a house whose wall is to give way needs all its doors barred, and half a minute.
- **Lamps** fall to a car from 27 km/h on, and it speeds up by 3 m/s each second: give it a run-up of 50 m or more.
- **Empty ground.** `remove all {X Y} within R` (R in the console's units, 33 to a metre) clears it for a scene, but not the saplings of a wood: put a house on those.
- **The camera** stands outside the dust: about 45 m off, and the shot holds 10 s after the blow. Rooms and walls that break exist only within about 100 m of the camera (420 m with `OFFLINE=1`).

## Later

1. **By hand:** F2's pointer sets units, points and shots, a strip along the bottom goes through the time; the same lines are written.
2. **Missions:** `when` beside `at` (somebody is near, dead, has something), what wins and what loses. ARMA's triggers.
3. **Vehicles:** the cable car, and a driver who steers by himself round what is in the way.
4. **More of an island by parameters:** how many towns, how much forest, what weather. The generator has constants where these would be.
5. A fade.
