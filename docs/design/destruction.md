# Destruction: trees, houses, fire, sieges

Asked for on 26 December 2026: the breaking that is there is liked and is to grow. Trees are not to vanish, houses are to be destructible, fire is to spread, and zombie sieges need mechanics and rules.

**Status:** D1 (trees) is built and waits for the owner; the rest is a plan. The owner answered the four questions of the plan on 26 December 2026 ("Decided", at the end). Each slice is shown with pictures before it is merged.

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
2. **Under 60 %** it groans and drops dust with every piece it loses, and the screen says so once. **Under 40 %**, or with two whole sides open, it comes down: 3 seconds of cracking first, time enough to get out of any room on the ground floor.
3. **The fall** takes 1.6 s, with dust, heard at 2,400 units. Who is inside: zombies die, a person loses 80 of 100 and stands on the rubble afterwards. Who is within 60 units outside loses 20.
4. **Rubble** stays: the floor slab, stubs of the corners as high as a man's chest (they stop shots and bodies), beams, and heaps one clambers over at 0.6. Of what was in the furniture a third lies in it, of what was built on it by the player half of the materials.
5. **For the world it is a house that is gone**: the removal `house` of an edit file, which the map, the distant houses, the gardens and the bicycles know already.
6. **Causes.** The player's tools, falling trees, fire, brutes. A car against a wall faster than 40 km/h breaks the piece it hits and the one beside it.

Public buildings of concrete come down by the same rule; the buildings of the airfield, the ship and the lighthouse cannot be broken, as today.

## Fire

The world burns in cells of 100 units (3 m, a storey high). Only cells that burn or are being heated exist.

1. **What burns, and how long**: furniture, fences and hedges 20 s, doors, boards and wooden cubes 35 s, wooden walls and what is inside a house 45 s, trees 40 s times their size, logs 60 s. **Not**: brick, render, concrete, metal, rock, roads, grass. In a brick house all that is inside burns and the shell stays.
2. **How it spreads.** A burning cell heats its neighbours: up three times as fast as sideways, down a third. A wooden cell catches after about 8 s, so a wooden house of two storeys is wholly alight in under a minute and down in about three.
3. **Wind** makes it up to 2.5 times as fast downwind, and from a strength of 0.4 carries sparks 10 to 25 m: that is how a street burns. **Rain** makes everything harder to light and at half strength stops any spreading in the open. Without weather it is calm and dry: fire stays in its house unless something stands within 6 m.
4. **What it leaves.** Each thing goes by the entry above when its time is up: fences and furniture are gone, wooden walls get holes, and the house comes down by its own rule. A tree stays as a black trunk.
5. **Who is in it** burns as today. A burning zombie sets alight what it beats on. In a house with three cells alight the smoke takes 2 health a second from who stands upright, and nothing from who sneaks.
6. **Putting it out**: a bottle of water for one cell; a gap of 6 m; stone and metal; rain.
7. **Bounds.** At most 160 cells burn at once and at most 3 houses; what is over that waits. Nothing catches farther than 160 m from the player. Every thing burnt outdoors takes one of the 4,000 changes a world can hold, so fire stops lighting things there when fewer than 1,000 are left.
8. **What starts it**: a fire bottle. A campfire within a metre of something wooden, after a minute.

## Sieges

A siege is a crowd that knows where somebody is and cannot get at them. The rules of the crowd hold wherever there are zombies; the course of a siege is arcade's.

**The crowd**

1. **It spreads.** Everybody takes the cheapest way in, as now (way, plus what the door or the boards still bear), but a place with its front row full costs 400 more for each one who waits there. The front row: a door 3, a window 1, a hole 2, a length of wall 4. So twelve come at three to five places, not at one.
2. **It presses.** Those who wait push: the blows on that place count 15 % more for each of them, at most double.
3. **It breaks weak walls**, last of all, as they bear the most. In a walker's blows a piece: a fence 4, a wall between rooms 12, siding 24, render 36; brick 72, and only from brutes; concrete never. Two pieces make a way in. (A door bears 6, with a plated beam 33, a window with four planks 16.)
   Four walkers are through a wooden wall in about 25 s, a brute through a brick one in about a minute and a half.
4. **A breach calls.** Where something gives way, everybody within 20 m goes there for 20 s and leaves the other places.

**The course** (arcade: the night's pack and the hordes that are there now, with the numbers they have now)

| Phase | How long | What one notices |
|---|---|---|
| Gathering | until all are there, at most 90 s; a shot cuts it short | they stand round the house 10 to 20 m off; the screen says how many |
| Testing | 30 s | single ones at doors and windows: where it will come |
| Assault | until 40 % of the wave are down | all of them, at the 2 to 4 cheapest places; from the third night a brute with them |
| Lull | 45 s | they fall back out of the light: time to mend |
| Over | after the third wave, at 70 % dead, or at dawn | the thanks that a broken horde gives now |

It also ends when nobody has seen or heard the player for 90 s: leaving through the back window is an answer.

**In hardcore** nobody is sent, as before. A siege is what one brings on oneself: every zombie that beats on something calls those within 600 units every 10 s, so a crowd outside grows for as long as one is inside and heard, and goes away when it is quiet. Lights and fires by night draw them too (PR 12 has that rule for campfires).

## What each mode has

| `mode.rs` | Arcade | Hardcore | Battle Royale |
|---|---|---|---|
| trees, houses, the crowd's rules | yes | yes | yes (nothing is kept) |
| `spreads`: fire goes from thing to thing | yes | yes | no, until bots run from it |
| `sieges`: gathering, waves, lulls | yes | no | no |

People who are not players are hit by trees, houses and fire as the player is. They run out of a burning house or one that cracks, and take what burns for a wall when they look for a way.

What is broken stays for the session, also after a death, and beyond it only near a base: as with walls and felled trees now.

## Slices

One after another, as they share files. Each is shown with pictures and waits for the owner's word before it is merged.

PR 12 (the camp: a storage crate, a rain barrel) has to be settled before D3: fire and sieges build on two of its rules (a campfire by night draws zombies; they beat on a crate that is in their way) and change the same files. D1 and D2 touch few of its lines.

| | Slice | Done when |
|---|---|---|
| D1 | **Trees**: notch, fall, stump and log, chopping up; `harm` | `survivalcheck timber`; a tree on a zombie, on a fence, on a house, on a slope; pictures of each |
| D2 | **Houses come down**: groaning, the fall, rubble | `survivalcheck collapse`: every kind of house, with somebody inside; the map and the distance agree |
| D3 | **Fire spreads** | `survivalcheck blaze`: a wooden and a brick house, a wood, calm, wind and rain, the bounds; step time with 160 cells |
| D4 | **The crowd**: spreads, presses, breaks walls, calls | `survivalcheck siege`; the nights of `survival-balance.sh` before and after |
| D5 | **The course of a siege** | a whole siege played by script to each of its ends |

Budget as before: under 1 ms a step with 120 zombies awake, no frame over 3 ms because of a rule. A house's chunk costs 3.4 to 5 ms to make again, so fire changes a chunk at most once a second.

**Not in these slices:** a roof or an upper floor that falls by itself, and holes in roofs; burning grass; explosives; fire extinguishers; digging in rubble; mending a house beyond patches; any of it online (slice 6 of [multiplayer.md](multiplayer.md): the rules are kept in pure files so that the server can take them).

## Decided

By the owner, on 26 December 2026:

| Question | Answer |
|---|---|
| In which order? | trees, houses, fire, sieges, with PR 12 merged before fire |
| Sieges in hardcore | only the ones a player brings on themself by noise and light; nobody is sent |
| How far may fire go? | as far as it finds something to burn, the street and one's own base too, within the bounds above |
| May zombies break through walls? | wood and plaster yes, slowly and last of all; brick only brutes; concrete never |
