# Destruction: trees, houses, fire, sieges

Asked for on 26 December 2026: the breaking that is there is liked and is to grow. Trees are not to vanish, houses are to be destructible, fire is to spread, and zombie sieges need mechanics and rules. Added on 27 December: buildings and vehicles are to be destroyed by collisions, and there are to be grenades and other explosives.

**Status:** D1 (trees), D2 (houses) and D3 (collisions) are in `master` since 27 December 2026; D4 (explosives) and what a falling tree does to a house are built and wait for the owner; the rest is a plan. The owner answered the four questions of the plan on 26 December 2026 ("Decided", at the end). Each slice is shown with pictures before it is merged.

## The idea

Everything that stands has a strength already: wall pieces, doors, boards, cubes, furniture, trees, fences. What is missing is that more than the player's hands can take from it, and that something comes of it when enough is gone. So this adds **causes** and
**consequences**, and no second way of breaking.

- **One entry.** `harm(what, how much, by what)` in `worldlib/src/survive_harm.rs` passes a blow, a falling tree, a fire or a zombie on to the code that breaks that thing today (`hit_wall`, `hurt_piece`, `wear_fort`, `wear_block`, `hack_door`, `hit_thing`). That code stays as it is.
- **Consequences feed each other.** A tree falls on a house, fire eats its walls, a crowd breaks in, and the house comes down by the same rule each time.
- **With nothing broken nothing changes**: pictures, fingerprints and tapes stay as they are, as with every slice of breaking so far.

| | Today | To be |
|---|---|---|
| Tree | falls for 1.3 s as a picture, lies 5 s, sinks into the ground; the wood lies at the foot at once | falls on what is in its way, stays as stump and log, is chopped up for its wood |
| House | walls break piece by piece; the house stands however few are left | gives warning, comes down, leaves rubble |
| Vehicles | a crash is a noise; car and driver are as whole as before | what is hit gives way by its material; the car wears out, smokes and dies, and its driver is hurt |
| Explosives | none | grenades, pipe bombs, charges, and what in the world goes up when it is shot |
| Fire | a puddle of 14 s that burns zombies and nothing else | goes from thing to thing, with the wind, against the rain |
| Zombies | beat on doors, boards and cubes; all go for the same door; walls and fences are safe | spread round the house, press together, break weak walls; a siege has a beginning, waves and an end |

## Trees

1. **The cut shows.** Where one strikes, a notch of light wood grows. In the last quarter of its strength the tree creaks with every blow: the warning.
2. **It falls away from the blow**, slowly at first. The time goes by its height: 1.3 s for 3 m, 2.4 s for 12 m, 4.7 s for 30 m. It is cut through where it was struck, 40 to 80 cm above the ground, and turns over the rim of its stump until something stops it: the ground, a roof, a rock, a car, a base.
3. **It hits what is under it**, once: a walker or a feral is dead, a brute loses half, a person loses 60 of 100 under the trunk and 15 under the crown. Fences, posts and lamps go down. On a house it comes to rest against the wall, breaks the pieces it strikes (up to 3 of the top row) and
   stays leaning there. The crash is heard as today, 480 units times its size.
4. **A stump and a log stay.** The log lies along the ground with its crown. It has one length for every 3.3 m (2 to 8). A length takes a quarter of the blows a common tree bears (a hatchet or a fire axe 2, a crowbar or a hammer 4, a bat 6); then it goes and its wood lies there: one piece, and in the first one to three lengths of the crown one more for
   the boughs. So a piece of wood costs about three blows, as before, and a tree is worth two to three times as many pieces and as many blows.
5. **It slows, and stops nobody on foot.** One clambers over a log at 0.4 of one's speed and through its crown at 0.6; so do zombies, and nobody needs a way round. Only where a thick trunk lies too high to climb (46 units) and too low to walk under (52) does it stop a body: of 205 trees 4 % of their length, never more than 27 % of one. It stops cars, and shots that go low: cover for who lies or crouches. So a belt of felled trees is worth something and is never a wall that cannot be broken.
6. **How long.** A log stays as long as its tree is gone: for the session, and beyond it near a base (a line `log` in `fang-base.txt`). At most 120; then the one farthest from the player goes.

### Trees that break, and what they do to a house

Asked for by the owner on 27 December 2026: "trees falling down should have a chance to crack in the middle and break to multiple pieces, would be EXTRA cool if it'd happen where they actually impact the ground or buildings (and if they could BREAK buildings wow that would be sweet, dependong the building I guess, but at least some damage)".

**The trunk breaks where it strikes.** Measured on 550 trees: they are 2 to 29 m tall, half of them over 16 m. On open ground a tree meets it with the last quarter of its length, with the trunk at most 60 cm above it before that; one that falls on a house strikes eaves or ridge at 40 to 90 % of its length.

| What it strikes | Where it breaks | How likely |
|---|---|---|
| An edge (eaves, ridge, rock, car, cube, a bank) with more than a fifth of it, and more than 3 m, in the air beyond | just beyond that edge | 0.9; 0.5 for one under 6 m |
| The ground, with its whole length | between 0.42 and 0.75 of its length | 0 up to 7 m, 0.5 at 16 m, 0.65 at most |

- **A part that breaks off is a log of its own** (`logs.rs`: `part`, `first`, `end`, `off`), with the whole tree's measures, its own lengths and its own place. So it falls, strikes, is clambered over, stops cars and is chopped up by the code that is there. It may break again when it comes down; at most four parts of a tree, none under 2.7 m.
- **Whether and where is settled when it is cut** (`snaps`), and again when a log falls on or a part breaks off: a break is always between two of its lengths, and how many lengths it has is chosen so that one ends just beyond the edge. So it does not depend on what is loaded when it lands, and a log that is read back is never asked again. All chance is drawn from the tree's place: the same for everybody and in every replay.
- **How it moves.** Beyond an edge it turns on over it until it meets the roof, the far slope or the ground. If it would hang there steeply it comes off and falls to the ground beyond, or in some cases stays leaning. On level ground both parts jump a little, and the farther one slides on 6 to 22 units and comes to lie askew by 4 to 16 degrees.
- **What one sees and hears:** a crack, chips, and two torn ends with long splinters of light wood instead of the flat face of a cut.
- A tree is worth as much wood as before (a piece more or less where it has another number of lengths). 120 trees are kept with all their parts.

**A house takes the blow** (after the houses that come down are merged), in the walls' own measure, rounds (room wall 12, wood 16, render 18, brick 45, concrete 60): `100 * (r / 10)^2 * (length / 700)^2 * 1.5 * (1 - cos lean)`. That is about 25 for a common tree of the forest, 120 for one that stands by a house, 260 for the largest.

1. **The wall under it.** The blow is spent piece by piece from where the trunk strikes, downwards and to the sides: a breach like a V, 1 piece of a wooden wall for a small tree and up to 14 for a large one, 1 to 5 of brick. Concrete only loses its windows.
2. **The house comes down by its one rule** (`survival::collapse`), which gets a load: the blows of the trees that lie on it, divided by about a quarter of what all its outer walls bear. It groans when it has less than 0.6 of its columns plus the load, and falls under 0.4 plus the load. So a wooden house of one storey falls to one large tree, one of two storeys to two, a brick house hardly ever; and who chops the tree away takes the load off.
3. **The roof** breaks open along the trunk, as wide as the trunk and 10 to 25 units on each side, with torn edges and broken rafters, and the ceiling of the top storey with it: from the room one sees the sky and the trunk. Roofs of concrete stay whole. Whoever stands under it in the top storey is hit. A slice of its own: fire and explosives need holes in roofs too.

**As built, trees on houses** (27 December 2026). Rules: `survival/src/timber.rs` (`blow`) and `collapse.rs` (the load); what the trunk does to the house: `survive_timber.rs`; the holes: `worldlib/src/roofs.rs`, how they look: `roofcut.rs`. Checks: `survivalcheck roofs rooflook`; `roofsurvey` fells a tree onto each of 200
houses, `rooftable` prints the numbers. The console: `hole X Y turn D long L wide W`. What came to it while building:

- **The wall takes at most two thirds of the blow, the roof the rest:** 14 rounds for every 3 m of tiles, 24 of a flat roof; one of concrete holds, and so do blocks of flats. The trunk falls on through the hole until it rests on the walls. If the hole would be under 1.2 m the roof holds and the trunk lies on it.
- **Of 200 houses:** a tree of 8 m did nothing to any; one of 18 m tore a hole in 28 of 67 roofs and broke a piece of wall in 18; one of 28 m tore all of 66, on the average over 7 m, broke six pieces of wall, and brought 13 of the houses down at once. Trees of 28 m until it is down, for one, two and three storeys: wood 1, 2, 4;
  render 1, 2, 3; brick 3, and with more storeys never. Who chops the tree away in time takes its load off; the screen says that the house groans under it.
- **In the top storey** a person under the hole loses 25 of 100, a zombie reels, and doors, furniture and what the player built there lose half their strength. A tree that goes through is in the room: chop it up.
- **Blasts open roofs too** (`blast::opens`). Laid on tiles, from the middle to the edge: a grenade 1.7 m, a pipe bomb 2.6, a gas bottle 3.2, a charge or an aircraft 4.3. From the floor under a flat roof only a charge does, 2.7 m; from the storey below nothing.
- **The hole** is cut out of the drawn roof and ceiling, straight down. Round it are the tiles' broken edge, rafters and laths with splinters, the loft with its joists, plaster that hangs into the room, and tiles and laths on the floor. Closed houses in the distance show the same one, and a falling house keeps it. Chimneys that stand over a hole are gone.
  Light, rain and snow come in. Making a house's chunk again costs 0.3 to 0.5 ms more for one hole and 1.1 for three on the largest house.
- At most 8 holes in a house and 240 in a world. Near a base they stay beyond the session (a line `roof`); in a new life the roofs are whole again.
- The step in which a large tree lands on a house takes 5 to 7 ms, once.

**As built** (26 December 2026). Rules: `survival/src/timber.rs`; where a log is and how it falls: `worldlib/src/logs.rs`; what it hits, chopping it up: `survive_timber.rs`; as something in the way: `logwalk.rs`; one entry for whatever a tree, a fire, a zombie or a car breaks:
`survive_harm.rs`. Checks: `survivalcheck timber logs treesounds`. What came to it while building:

- Whoever sits in a car loses 20 under the trunk and nothing under the crown. Under a roof, or beside a cube that holds the trunk up, nobody is hurt; the cube loses half its strength. Zombies that a tree kills count as the player's.
- When what a log leans on goes (a cube is broken, a wall falls), it falls on, and hits again. What hangs in the air beyond a length that is cut comes down with it, and gives its wood.
- A car that fells a young tree (radius under 14) sends it 70 degrees to the side the tree is on, so that it does not run into its own log. A car or a bicycle that a tree has come down on can drive out of it.
- A log counts as something in the way only once it lies. Feet go over it as over a hump, up to 46 units; cars, boats, aircraft and parachutists meet boxes along it; sight and shots meet the trunk, never the leaves; a stump stops neither. Bots look for a way round where a trunk is a wall.
- Felled trees stay felled in a new life, and so do their logs. A tree that is put back (the console's `undo`) takes its log with it.
- 120 logs with 120 walkers cost about 25 microseconds a step; with none felled nothing is asked and every picture is as before.
- The tree that lies there is the one that stood: `grove.vert` turns the same shape about its foot, presses the boughs that would be under the ground flat onto it and leaves out the lengths that have been taken. Stump, cut faces with their rings, splinters, a birch's marks and the axe's notch are `worldvk/src/timberdraw.rs`; the plain look and the software renderer draw a felled tree of boxes (`logdraw.rs`). Thirty lying about the camera cost about 1 ms a frame, one that is cut through 1.2 ms in its first frame.
- In a shared world a tree that a car knocks down still falls as before and vanishes (`splinters.rs`): the server knows no logs yet.

## Houses

First version: a house stands or is down.

1. **What holds it.** The outer walls of the ground floor in columns of 40 units. A column holds while none of its pieces is out. Counted are the columns that can break at all.
2. **Under 60 %** it groans and drops dust with every piece it loses, and the screen says so once. **Under 40 %**, or with two whole sides open, it comes down: 4 seconds of cracking first, time enough to get out of any room on the ground floor.
3. **The fall** takes 1.6 s, with dust, heard at 2,400 units. Who is inside: zombies die, a person loses 80 of 100 and stands on the rubble afterwards. Who is within 60 units outside loses 20.
4. **Rubble** stays: the floor slab, stubs of the corners as high as a man's chest (they stop shots and bodies), beams, and heaps one clambers over at 0.6. Of what was in the furniture a third lies in it, of what was built on it by the player half of the materials.
5. **For the world it is a house that is gone**: the removal `house` of an edit file, which the map, the distant houses, the gardens and the bicycles know already.
6. **Causes.** The player's tools, falling trees, fire, brutes. A car against a wall faster than 40 km/h breaks the piece it hits and the one beside it.

Public buildings of concrete come down by the same rule; the buildings of the airfield, the ship and the lighthouse cannot be broken, as today.

**As built** (27 December 2026). The rule and its numbers: `survival/src/collapse.rs`; the house that cracks, falls and lies, and the ground its rubble makes: `worldlib/src/ruins.rs`; whom it hits, what is left, who runs: `survive_collapse.rs`; its look: `ruindraw.rs` cuts the drawn house into its pieces, `worldvk/src/ruinmesh.rs` shows them; dust: `worldvk/src/dustdraw.rs`; sounds:
`sounds/house.patch`. Checks: `survivalcheck collapse ruinlook housesounds`. The console: `raze X Y` (`cracks`: with its warning; `lies`: rubble at once). What came to it while building:

- **How much one bears.** A wooden home of 19.7 x 12 m has 47 columns, groans when 19 are gone and comes down at 29 (145 blows of the hatchet, 116 of the sledge); one of three storeys with render 52, 21 and 32; one of brick 57, 23 and 35. With two whole sides open: 27 of 65.
- **Who hears it groan runs.** People who are not players leave a house that cracks and come no nearer than 150 units to one that groans; they do not stop at its doors. Zombies know nothing of it.
- **What was in it:** a third of what lay in the furniture (only houses near the player have any), half of what the player built there, and all that was in a storage crate lies on the rubble. A log that leaned on it falls on when it lies.
- **It stays down** for the session, and beyond it near something the player built (a line `ruin`). There are at most 60 heaps; then the farthest goes and leaves bare ground. In a new life the houses stand again, except near something the player built; in a new round of battle royale all of them.
- **The picture.** It is cut along the storeys, the walls' columns and the roof, one slice in each frame while it cracks, so that the fall costs nothing at its start. The pieces fall by a fixed way, tumble and lie on the heap, much of the roof buried. Seen whole to 300 m, coarse to 900 m, small pieces to 40 m.
  One slice takes 1 to 3 ms, a frame of the fall 0.6 ms for one storey and 1.4 for three; one that is razed without a warning costs 5 to 18 ms once.
- **Dust** in the colour of the walls (`Gpu::draw_puffs`: soft balls that are lit, thrown shadow on and fade into what they touch), thin trickles from the eaves while it cracks, then a cloud that swallows the street for ten seconds. Standing in it costs about 0.5 ms of the graphics card.
- 3,476 different houses of eight worlds were taken apart without a fault.
- In a shared world houses do not come down yet.

## Collisions

A car, and what it drives into, measure each other in one unit: the damage of rounds that a piece of wall takes (`breaking::bullets`: a wall between rooms 12, siding 16, render 18, brick 45, concrete 60).

1. **What is hit** takes a blow of `weight * (v / 97)^2`, v the speed across the wall in units a second: every piece that the car's front meets, as wide as the car and two rows high (three for a truck or an ambulance), with the doors, windows and boards in it. If all of them give way the car goes on into the room, with the speed that is left:
   `v * sqrt(1 - strength / blow)`. If one holds, the pieces are worn by the part they took and the car stops or scrapes along, as before. So a common car goes through siding from 42 km/h and through brick from 70, a truck (weight 2) from 30 and 50; at full speed a car ends in the living room or behind it, a truck comes out at the back. Concrete holds, and wears. Cubes, crafted things and
   furniture by the same measure, but furniture, which stands loose, at half its strength. The house then stands or falls by its own rule: some eight runs at a wooden one.
2. **The car** has a condition, from 1 to 0. It loses by the energy it spends: 0.13 when it stops dead from 40 km/h, 0.4 from 70, 0.6 from 84, and as much less as it keeps speed: a wooden wall costs a common car 0.14 and a truck 0.04 (a truck takes 1 / 1.8 of it, an SUV or a pickup 1 / 1.3, a sports car 1.25). A fence, a lamp, a young tree 0.02, a zombie 0.01, a brute 0.04. Rounds count too. A standing car that is hit
   loses as much as the one that hits it.
3. **It shows.** Under 0.6 it has a dent and a broken lamp; under 0.4 it smokes and has 85 % of its top speed; under 0.2 the smoke is black and it has 60 %; at 0 the engine is dead for good and it burns. In arcade a burning car goes up after 5 s, time enough to get out; in hardcore it burns out. What is left is a black shell: cover, and metal for who takes it apart. It stays until the car
   that it was is due to stand where it was parked again (`homing.rs`).
4. **Who sits in it** is hurt by a sudden loss of speed from 32 km/h on: 1 of 100 at 40 km/h, 9 at 52, 35 at 70, 66 at 84.
5. **An aircraft** does not stop at the first wall (`survival/src/plough.rs`, `worldlib/src/survive_plough.rs`). It weighs 4.5 cars, a helicopter 2, and goes on through what gives way to its body, each piece taking from its speed; it tears the roof open where it comes in from above, throws trees and lamps, and stops at what holds. Its wings break what they can and are
   torn off after some fifteen pieces of a wooden wall. At 150 km/h it ends in the house or just behind it. It goes up 6 m after its body went into a wall, or where it stops, not at a sign or a branch on the way; its fuel sets the house alight, and a black, broken wreck stays (`flightlib/src/broken.rs`) until there is a new aircraft. Slower than 32 km/h it only stops, and goes up there.
   Checks: `survivalcheck plough`. The console: `dive [heli] X Y HEADING [METRES UP] [METRES A SECOND] [FROM METRES OFF]`.

In a shared world everything stays as it is: walls do not break there yet. Not yet either: standing cars that are pushed aside, boats that spring a leak, repairs (a wrench and scrap are the obvious way).

**As built** (27 December 2026). The rules and all numbers: `survival/src/crash.rs`; what the front of a car meets in a house, and what gives way: `worldlib/src/crashing.rs`, in the car's own step (`cars.rs`); what comes of it for the things and the driver: `survive_crash.rs`; the look of a bent car: `cardents.rs`.
Checks: `survivalcheck crash`. The console's word `wreck PERCENT` (or `wreck X Y PERCENT SECONDS`) makes a car so much whole.

- **Speeds** (km/h) from which a car goes through a wall between rooms, siding, render and brick: a common car 36, 42, 44.5 and 70, so brick only at the second run, for its top speed is 65; pickup and SUV 32, 37, 39, 62; police 35, 40, 42, 67; sports car 38, 44, 47, 74; truck 26, 30, 31.5, 50; ambulance 29, 33, 35, 56. A common car at 65 stands in the
  room with 49 km/h left and can back out through its hole. Runs at siding until the engine is dead: 4, pickup and SUV 5, police 3, sports car 2, truck 12.
- **Its ends keep what they ran into.** From 0.08 lost at one end that is dented and one of its lamps broken, from 0.3 it is crumpled and both are; the light on the road goes with them. A car that was only shot looks scratched and dusty. The plain look shows none of it.
- **A fence costs 0.012**, not 0.02: 30 m of it were 0.3 of a car.
- **A car that burns is not boarded any more.** Who sits in one is told, has three seconds and then loses 4 of 100 a second for the rest of the 20. Where the mode has `tanks` (all but hardcore) it goes up five seconds after its engine died ("Explosives", below).
- **Standing cars** that are run into or shot are harmed like the others, and become cars that were left there: half an hour later, with nobody near, a whole one is parked there again.
- **Cost:** 0.003 ms a step away from houses, 0.04 ms at a wall.
- Open: only standing cars are harmed by shots, a driven one is not; what is thinner than the gap between two feelers of the car's front (a junction's post) can slip through it; the engine that dies and the fire have no sound of their own.

### What a car knocks down

**As built** (27 December 2026, after the owner had driven into things: lamps fell to bits, trees only tipped over). Rules and numbers: "Struck by a car" in `survival/src/timber.rs`; the flight: `worldlib/src/logfly.rs`. Checks: `survivalcheck knocks`.

- **From 32 km/h on** a tree or a street lamp is torn off its foot. It takes a blow near its lower end, so it flies ahead and turns over as a stiff rod does; a tall one is hardly lifted, its foot is knocked away and its crown comes down over the car. It bounces off ground, roofs and walls, may break in two at the first hard
  blow, hurts whom it meets, and comes to rest within a few seconds: from 5 to 16 m on at 53 to 65 km/h. A slower car pushes it over, as before.
- **The car** loses speed by the weight of what it hits (at least 6 % of it) and condition by the energy, about 0.05 at full speed, and the picture shakes.
- **A street lamp is a log of steel**, whoever brings it down, with a car, a bat or another tree: it falls or flies, lies there with its arm, is in the way, is saved, and is taken apart for its scrap where it lies.
- **A log in the way**, thinner than what a car can fell, is sent off too. A thicker one stops the car as before.
- **One condition for a car.** A bat, a hatchet, a round, a wall and a tree all take from the same one, and so all of them make it smoke and slow. Before, blows by hand had a count of their own. Whoever strikes or shoots a car sees what is left of it, and who drives a harmed one has it as a bar.
- **Smoke stays where it was let out.** The picture keeps the last seconds of a smoking car's way (`Trail` in `worldvk/src/daylight.rs`). Before, the whole plume was placed by the car's speed of the moment, and swung about when it braked or steered. At speed it is thinner, and thinner still near the eye, or it would hide the car from its driver.
- **An airfield's fence** gives way too, a length at a time (`MESH` in `survival/src/breaking.rs`, `carbox::is_mesh`): to a car from the speed that fells a lamp, to a hatchet in 7 to 8 blows, not to fists or knives. It swings down about its foot the way it was pushed (`World::thrown`; the radius of its removal keeps the side) and lies there in folds, its barbed wire sprung loose (`airbase::Laid`),
  while the lengths beside it lean into the gap; whoever likes walks, drives or taxis over it, zombies too. The gate's blocks,
  the bridges' rails and the port's fences stay as they are.
- **A hedge or a shrub** bursts into leaves, which float down, lie about for some seconds and are gone; no planks (`survive_debris.rs`).
- **A wild bush** and the young trees of a wood's floor (up to 6 m) burst into leaves too, for any car faster than 5 km/h; a slower one parts them. It costs the car up to 8 % of its speed each and nothing of its condition. The larger saplings fall over as well. A blast flattens those within its reach. What is flat stays so until the
  world is left. It is no edit, for a drive through a wood flattens hundreds: `World::flat` keeps the last 6,000 (`brush.rs`). On foot one walks through them as before. Together each player sees only what their own picture flattened. The bushes of the deserts are part of the ground's mesh and stay.
- **A petrol pump** that a car runs into at 26 km/h or more breaks: petrol burns at its foot, and 2.5 s later it goes up as one that was shot does, and takes the other pump along. Who backs off at once gets away with the crash; who stays loses most of their health and nearly half of the car (`Survival::pump_struck`). Slower than that nothing happens.
  Not in a shared world, where nothing goes up yet.
- **Road signs** (signposts, town signs, warnings, kilometre posts, those in the streets, the airfield's at its gate) give way as other small posts do (`carbox::is_sign`) and come off whole: the chunk keeps the
  triangles of each (`signfall.rs`), and the sign tumbles as a stiff body (`tumble.rs`) and lies there, up to ten of them, until the game is left. Nothing collides with it. A stub stays in the ground. A sign on two posts loses its plate with the first.
- **A garden table** goes to pieces too. Bins, hydrants, letter boxes and benches burst as before. **What still stands**: utility poles, hand pumps, wells, the boards of petrol stations.

## Explosives

One rule, `blast(place, kind)`, for whatever goes up. It asks everything round the place once and hands it to `harm` or to the code that hurts the living:

- **The living**: 160 of 100 at the middle, 100 where it says "kills", nothing where it says "hurts", with the square of the way between. Behind a wall a tenth; lying down half. Brutes have more health, so they live through a grenade. It throws the dead.
- **Walls** as rounds do, by how much is left at their distance, and only those that the blast sees. Doors, windows' boards, cubes, furniture, fences and young trees likewise; trees fall away from it.
- **Other explosives** within "kills" go up 0.15 to 0.5 s later. Cars lose condition.
- **It is heard**, very far, and calls whoever lives there. That is its price.

| | Kills / hurts to | Wall damage, to | Heard | Where from |
|---|---|---|---|---|
| Grenade: 4 s after it leaves the hand | 3 m / 10 m | 40, 2.1 m: a hole in wood or render, none in brick | 90 m | military places; a few |
| Pipe bomb: 6 s, and it whistles: zombies run to it | 4.5 m / 12 m | 60, 3 m: brick too, close by | 100 m | made of scrap, tape and shells (arcade) |
| Charge: laid with E, 10 s | 7 m / 18 m | 150, 4.5 m: five pieces wide in brick, four in concrete | 180 m | military places, the port, the power station; rare |
| Gas bottle: shot, or in a fire | 5 m / 13 m | 70, 3.6 m | 110 m | kitchens, the back rooms of shops and diners, camps |
| Fuel drum, petrol pump, burning car | 3.6 m / 10 m | 50, 2.7 m, and what burns catches fire | 90 m | petrol stations, farms, airfields |

- **Throwing.** With G, the key that throws fire bottles already. Held, it swings the arm back and an arc shows where the thing will go (not in hardcore); let go, it flies, up to 28 m; a tap throws at once, as before. The wheel takes the next kind that is in the bag, the right button puts it back. It bounces off walls, floors and trees, rolls,
  and goes through an open door or window. A charge and a gas bottle are laid down the same way: a charge sticks to the wall one looks at.
- **A gas bottle is a thing one can carry**, 4 x 4 cells in the bag: put it by a door, wait, and shoot it. (So nothing new has to stand in the world, whose pictures stay as they are.)
- **People who are not players** run from one that lies near them. Zombies do not know what it is.
- **The one who stands near** is dazed: the picture shakes, and everything sounds dull for 3 s.
- A petrol bomb comes with the fire, in the next part: it needs what burns.

**As built** (27 December 2026). The rules and all numbers: `survival/src/blast.rs`; what is thrown, laid and lit, and what a blast meets: `worldlib/src/survive_blast.rs`; flash, fire, dust, smoke and scorched ground: `worldvk/src/blastdraw.rs`, all worked out from the blast's age; the sounds:
`sounds/blast.patch`. Checks: `survivalcheck blast blastsounds`. In the console `boom grenade X Y` (or `pipe`, `charge`, `gas`, `fuel`, `crash`; `up 60`, `in 3`) lets one go up, `give grenade 5` fills the bag.

| | Kills a person or a walker / a soldier / a brute, to | Hole in siding / render / brick / concrete, pieces wide x high | A common car beside it |
|---|---|---|---|
| Grenade | 3 m / 1.1 m / not | 4x2 / 3x2 / none / none | loses 0.7 |
| Pipe bomb | 4.5 m / 2.7 m / not | 5x3 / 4x3 / 3x2 / none | dead |
| Charge | 6.9 m / 6.3 m / 3.5 m | 8x3 / 7x3 / 8x3 / 6x3 | dead |
| Gas bottle | 5 m / 3.3 m / not | 6x3 / 5x3 / 5x3 / 4x2 | dead |
| Petrol pump, car | 3.6 m / 1.2 m / not | 4x3 / 3x3 / 3x2 / none | loses 0.9 |

- **Four charges bring a home down**, of wood, render or brick, by the house's own rule: two at each end. From the corners it takes five or six. (Counted on
  forty homes of the played island, one to three storeys; one of them, a brick bungalow of 21 m, took six either way, another one five.)
- **One a step.** What a blast sets off waits its turn, so ten gas bottles in a row go up one after another in a second, and none costs a frame. The step in which a charge goes up between two houses with 40 zombies near takes 1 to 2 ms; the picture of a blast 0.1 to 0.3 ms.
- **A charge is laid with G** like everything else, not with E. It beeps, faster and faster; a pipe bomb's fuse spits, and zombies within 24 m leave what they are at and run to it.
- **Where they are:** 47 grenades in a hundred barracks, 10 in a hundred police stations, in every second hut of an airfield's store and one time in five a charge, on every eighth dead soldier; gas bottles 1.3 to a hundred rooms, in kitchens and the back rooms of shops. In a round of the royale about ten grenades, two charges and a gas
  bottle to a hundred rooms.
- **In hardcore** half as many of all of it, no pipe bombs, no arc in the picture while G is held, and a burning car only burns out. (My proposal; the owner has not said yet what hardcore is to have.)
- **Cars:** in the other modes one goes up five seconds after its engine died, for whoever shot it; the next one in a row, a metre off, keeps a quarter of its condition. Who gets out in the first seconds and runs is safe. A pump that three pistol rounds go into, or a car, goes up, once, burns for half a minute and stays there as a black hull.
- **None in a shared world**: not on the ground, not in a crate, not on the dead.
- **The ring shows where a thing comes to lie**, not where it first strikes: a grenade bounces and rolls some 3 m on. Thrown low along the ground it rolls up to 7.
- `FANG_REDUCE_FLASHES=1`, the switch for gentle lightning, takes the white flash away and keeps the picture still.
- Open: no button for G on a gamepad; the light of a blast goes through walls.

## Fire

What burns is a list of **parts**: a room-sized piece of a house (about 130 units wide, a storey high), a tree, a length of a log, a fence, a cube. Each gets warm, catches, burns for its time and is used up. Only parts that burn or are being warmed exist.

1. **What burns, and how long**: fences, hedges, furniture that stands alone 20 s, boards, cubes and crafted things 35 s, trees 40 s times their size, a length of log 60 s, a part of a house 170 s. **Not**: brick, render, concrete, metal, rock, roads, grass. In a brick house all that is inside burns and the shell stays.
2. **How it spreads.** A part in full flames lights the one beside it in 14 s, the one above it in 5, the one below in 40. What is only warmed a little cools again. A wooden house of two storeys is wholly alight after 50 s, groans after two and a quarter minutes and is down after two and a half.
3. **Wind** makes it up to 2.5 times as fast downwind and carries it over wider gaps (the table below); from a strength of 0.4 it carries sparks 10 to 25 m as well. **Rain** makes everything in the open harder to light, and at half strength nothing there catches. Without weather it is calm and dry.
4. **What it leaves.** Each thing goes by the entry above when its time is up: fences and furniture are gone, wooden walls get holes in the second half of their time, and the house comes down by its own rule. A tree that has burnt falls, and lies as a black log without a crown.
5. **Who is in it** burns as today. A burning zombie sets alight what it beats on. In a house with three parts alight the smoke takes 2 health a second from who stands upright, and nothing from who sneaks.
6. **Putting it out**: a bottle of water for one part; a gap of 10 m; stone and metal; rain.
7. **Bounds.** At most 160 parts burn at once and at most 3 houses; what is over that waits. Every thing burnt outdoors takes one of the 4,000 changes a world can hold, so fire stops lighting things there when fewer than 1,000 are left.
8. **What starts it**: a fire bottle. A campfire within a metre of something wooden, after a minute.

When a neighbour catches from a wooden house that began to burn at 0 (seconds; from a simulation with the numbers above):

| Wind towards it | 3 m away | 6 m | 10 m | 15 m |
|---|---|---|---|---|
| calm | 57 | 88 | never | never |
| 0.2, a breeze | 48 | 58 | 101 | never |
| 0.5 | 40 | 44 | 55 | 101 |
| 0.9, a storm | 32 | 35 | 42 | 53 |

Rain of 0.3 makes the 57 s of the first row 82; from 0.5 on it never catches. A brick house 3 m away does not catch.

**Only round the player.** Houses have rooms, and walls that can break, within about 100 m of the player (`INNER_R`). Fire lives there and nowhere else, so each house that burns has real walls to burn through and nothing has to be kept about others. When the player leaves one behind so far that it shuts (`INNER_KEEP`), it is settled at once: a
wooden house that was half alight is rubble, any other fire goes out.

**Cost.** Each step warms a tenth of the parts. Pieces that have burnt through go together, once a second and house, because the house's chunk is made again for them. The soot on walls is painted in when that happens.

**As built.** The rules: `survival/src/blaze.rs`, `worldlib/src/survive_blaze.rs`. Everything that is hot goes through one entry, `Survival::warm(world, at, wide, share)`. The check: `survivalcheck blaze`. The console: `burn X Y wide W`. `FANG_FAST="30 450 900"` makes 30 steps of the game
for each picture from 450 to 900, for films and pictures of what takes minutes. What came to it while building:

- **How long a house takes.** A real one has more parts than the simulation's: a wooden house of two storeys (734 x 528, 48 parts) is all alight after 114 s, groans at 168, cracks at 194 and falls at 198. A brick one (60 parts) is all alight after 98 s and stands, black inside.
- **What a room loses.** Its furniture after 20 to 50 s, its doors after 35, the roof over it after 60 (four holes a house at most). A third of what lay about or in a cupboard falls to the floor, the rest is gone. All that a house loses goes together every two seconds.
- **Smoke** gets out, and stays out, once a third of the outer walls or two holes in the roof are open.
- **What is hot.** A campfire lights what is a metre away after 58 s, a burning zombie what it beats on after 4, a burning car what is within a metre of it, petrol and gas that go up all they reach. What burns wears a car down, and sets off a gas bottle and a pump.
- **What is left.** A house that comes down burning burns on in four to eight heaps for 60 to 90 s. A wooden house left behind with more than half of it burnt is rubble. Burnt trees fall as black logs, the 24 nearest; of the others a stump stays. Black logs give no wood.
- **Trees have bounds of their own**, or a wood would use up the changes a world can hold: 60 burn at once, 300 an hour. Trees that burn out within a second go in one change.
- **Rain** from half strength puts out what is under the open sky after 8 to 28 s. **Water**: a bottle or canteen for one part, which does not catch again for a minute. What is put out is black and can burn again later.
- **The others.** Zombies hear a burning house, the farther the more of it burns (27 m at most). People leave a house that burns, choose no such house for the night, and take what burns for a wall.
- **Cost.** Three houses and sixty trees alight with sixty zombies: 0.09 ms a frame, and none over 3 ms but where a chunk was made again.
- **Not so.** Animals neither burn nor flee. Fences and trees that rain has put out do not look burnt. A tree more than 120 m away when its fire ends stands unburnt.

**As built, the look.** Every part shows how far it is: first smoke, then flames that climb its wall and come out of windows and roof, then a black wall with embers; the soot is a colour at the corners of the walls, so that it grows over them without a texture. Over a house stands a column of smoke of 27 to 72 m that
leans with the wind, and three of its fires light what is round them. Logs and rubble that have burnt are black. A fire is heard to 150 m. One burning house 27 m away costs the graphics card about 0.1 ms and the processor 0.3 ms a frame. Open: a storm that drives fire through a wood has single frames of 16 to 23 ms; the
software renderer draws soot, but no flames.

## Sieges

A siege is a crowd that knows where somebody is and cannot get at them. The rules of the crowd hold wherever there are zombies; the course of a siege is arcade's.

**The crowd**

1. **It spreads.** Until now everybody goes to the nearest outer door, however strong it is and however many stand there; only windows are weighed against it. From now on each way in has a price: the way there, 100 for each blow it still bears, 700 more for the climb through a window, and 400 for each one who waits there behind the front row. The front row: a door 3, a window 1, a hole 2, a length of wall 4. Everybody takes the cheapest and **stays with it** until it is open or something else gives way (the way is worked out anew every 0.15 s, so without that they would run to and fro between two doors). So twelve come at three to five places, not at one.
2. **It presses.** Those who wait push: the blows on that place count 15 % more for each of them, at most double.
3. **It breaks weak walls**, last of all, as they bear the most. In a walker's blows a piece: a fence 4, a wall between rooms 12, siding 24, render 36; brick 72, and only from brutes; concrete never. Two pieces make a way in. (A door bears 6, with a plated beam 33, a window with four planks 16.)
   Four walkers are through a wooden wall in about 25 s, a brute through a brick one in about a minute and a half.
   The prices keep walls last by themselves: a plain door costs 600, a barred one with a plated beam 4,200, a window with planks and plate 4,700, a way through siding 4,800, through render 7,200.
4. **A breach calls.** Where something gives way, everybody within 20 m goes there for 20 s and leaves the other places.

**As built.** The rules: `survival/src/siege.rs`; what the zombies do with them: `siege_*` in `worldlib/src/survive_foes.rs`; the check: `survivalcheck siege`. What came to it while building:

- **Who chooses what.** Twelve round a wooden house with two doors and six windows, all shut, are at three places after 15 s, at four with the front door barred. One is at a place within 110 units of it; who does not get 6 units nearer in 6 s chooses again.
- **A length of wall** is up to two columns without a door or window on the ground floor, each column as strong as what is left of it; the weaker is beaten first. It counts only if there is a room behind it that leads on to the player.
- **How long it takes.** Four walkers from one side are through siding after 25 s, through render after 54; four from all round need 97 s, as each takes a wall of its own, and twelve 34. A brute is through brick after 99 s. Nobody gets through concrete.
- **Who calls.** Only who beats at its way into a house calls others, every 10 s, 600 units far. Those come to look, and join in only if they find the player.
- **A breach** is a door or window that gives way, and also one that the player opens. Everybody at the house chooses anew then.
- **Fences and hedges** used to stop a crowd for good. Who has been held by one for two seconds beats it down now: a walker in 10 s, three in 7. They leave them alone when a world has fewer than 1,000 changes left, as fire does.
- **Not so.** Walls between rooms are not beaten; behind a shut inner door it is the door they go for.
- **Nights** (`survival-balance.sh`, 8 each on nights 1, 2, 3 and 5): outdoors as before. Indoors with a bat, no door barred, 19 of 32 live to the morning instead of 22.

**The course** (arcade: the night's pack and the hordes that are there now, with the numbers they have now)

| Phase | How long | What one notices |
|---|---|---|
| Gathering | until all are there, at most 90 s; a shot cuts it short | they stand round the house 10 to 20 m off; the screen says how many |
| Testing | 30 s | single ones at doors and windows: where it will come |
| Assault | until 40 % of the wave are down | all of them, at the 2 to 4 cheapest places; from the third night a brute with them |
| Lull | 45 s | they fall back out of the light: time to mend |
| Over | after the third wave, at 70 % dead, or at dawn | the thanks that a broken horde gives now |

It also ends when nobody has seen or heard the player for 90 s: leaving through the back window is an answer.

**As built, the course.** Arcade only (`Mode::sieges`); the phases: `survival/src/siege.rs`, what is done with them: `worldlib/src/survive_course.rs`. The console: `siege [N]` (12, at most 40), `siege end`.

- **It begins** when a horde, or six or more of the night's pack at once, come for a player who is indoors, in a house of one's own too (`player-building.md`, slice F4). They wait on three sides, 10 to 20 m from the walls, not under a street lamp (6 m) nor near a fire (12 m), and come at once when one of them is seen from nearer than 12 m, or at a shot.
- **Testing:** one every 6 to 8 s. **The assault** goes for the 2 to 4 cheapest ways, and for whatever stands open. At most three assaults; from the third night one brute is with them.
- **The screen** says the phase and how many there are: "They are gathering: 14", "Assault 1 of 3: 14 left", "Lull 37 s: 9 left".
- **It ends** with all of them dead, at 70 % dead, at dawn, 90 s after they lost the player, or 60 s after the player has left. Whoever outlasts one gets the full breath, 25 health (50 if none got in) and a supply crate. For 45 s after that nobody new is sent.
- **Who beats on a door or a built wall** is drawn as far back as it takes for head and arms to stay on their side (`foe_back` in `survive_foes.rs`; the check: `survivalcheck ownsiege`).
- **A doorway whose door was beaten down** can be closed again: hold B inside it, for wood and nails like the patch of a wall. One walker then needs 74 s and 32 blows, not 0.8 s.
- **Nights** (32 each on nights 1, 2, 3 and 5): with a bat in a house as it was found 91 of 128 live to the morning, 68 without sieges, as the waits give time to breathe; in one made fast 109, and 113 without. A night's siege has 8 or 9 zombies.
- **Cost:** 0.1 ms a step on average with 40 zombies, 0.3 at worst.
- **Not so.** They do not fall back "out of the light" but to where they had gathered. No check plays a siege with its brute.

**In hardcore** nobody is sent, as before. A siege is what one brings on oneself: every zombie that beats on something calls those within 600 units every 10 s, so a crowd outside grows for as long as one is inside and heard, and goes away when it is quiet. Lights and fires by night draw them too (PR 12 has that rule for campfires).

## What each mode has

| `mode.rs` | Arcade | Hardcore | Battle Royale |
|---|---|---|---|
| trees, houses, the crowd's rules | yes | yes | yes (nothing is kept) |
| collisions; explosives where they are found | yes | yes, half as many | yes, in the cupboards |
| pipe bombs can be made; a burning car goes up | yes | no | cars yes |
| `spreads`: fire goes from thing to thing | yes | yes | no, until bots run from it |
| `sieges`: gathering, waves, lulls | yes | no | no |

People who are not players are hit by trees, houses and fire as the player is. They run out of a burning house or one that cracks, and take what burns for a wall when they look for a way.

What is broken stays for the session, also after a death, and beyond it only near a base: as with walls and felled trees now.

## Slices

One after another, as they share files. Each is shown with pictures and waits for the owner's word before it is merged.

PR 12 (the camp: a storage crate, a rain barrel) has to be settled before D5: fire and sieges build on two of its rules (a campfire by night draws zombies; they beat on a crate that is in their way) and change the same files. D1 and D2 touch few of its lines.

| | Slice | Done when |
|---|---|---|
| D1 | **Trees**: notch, fall, stump and log, chopping up; `harm` | `survivalcheck timber`; a tree on a zombie, on a fence, on a house, on a slope; pictures of each |
| D2 | **Houses come down**: groaning, the fall, rubble | `survivalcheck collapse`: every kind of house, with somebody inside; the map and the distance agree |
| D3 | **Collisions**: walls and vehicles | `survivalcheck crash`: every kind of car against every kind of wall, the stages of a car, its driver; a wooden house brought down |
| D4 | **Explosives**: the blast, a grenade; then the bomb, the charge and what stands about | `survivalcheck blast`: the table above, cover, a chain, a throw through a window; pictures and a film |
| D5 | **Fire spreads** | `survivalcheck blaze`: a wooden and a brick house, a wood, calm, wind and rain, the bounds; step time with 160 cells |
| D6 | **The crowd**: spreads, presses, breaks walls, calls | `survivalcheck siege`; the nights of `survival-balance.sh` before and after |
| D7 | **The course of a siege** | a whole siege played by script to each of its ends |

Budget as before: under 1 ms a step with 120 zombies awake, no frame over 3 ms because of a rule. A house's chunk costs 3.4 to 5 ms to make again, so fire changes a chunk at most once a second.

**Not in these slices:** a roof or an upper floor that falls by itself; burning grass; fire extinguishers; digging in rubble; mending a house beyond patches; any of it online (slice 6 of [multiplayer.md](multiplayer.md): the rules are kept in pure files so that the server can take them).

## Decided

By the owner, on 26 December 2026:

| Question | Answer |
|---|---|
| In which order? | trees, houses, fire, sieges, with PR 12 merged before fire |
| Sieges in hardcore | only the ones a player brings on themself by noise and light; nobody is sent |
| How far may fire go? | as far as it finds something to burn, the street and one's own base too, within the bounds above |
| May zombies break through walls? | wood and plaster yes, slowly and last of all; brick only brutes; concrete never |

On 27 December 2026 the owner added collisions that destroy buildings and vehicles, and grenades and other explosives. Their numbers, and that explosives come before fire, are my proposal.
