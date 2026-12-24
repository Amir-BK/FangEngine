# The places an island has one of

A radio tower that still transmits, a park before the sword memorial, a port, a fishing village and a ferry to the largest islet. Every island of
the survival game has all of them (nine seeds tried; of sixty more, two had no room for the park and one no road to the far landing). They need the
island's own roads and the public buildings (`FANG_ISLAND=1 FANG_ROADS=1 FANG_CIVIC=1`), as the ski lodge does, and have no switch of their own.

Status: where they stand, their ground, roads, floors, lots and checks are built, and the signal. What stands there is being built, a section below for each.

## Where they stand

`worldgen/src/places.rs` chooses, `isleroads.rs` asks it: the park when the roads between the towns lie, all others when every older road does. Of
what was there only the memorial's road ends elsewhere, at the park's gate. (Farms and signs are placed after all roads, so a few of them moved.)
The choice is the same with and without public buildings; only what stands there comes with them.

| Place | Where | Its ground |
|---|---|---|
| Radio tower | the best hilltop more than 100 m up, 2.4 to 4 km from the start | a yard of 73 by 51 m |
| Park | before the memorial, whichever way the ground falls best | five terraces, 90 m wide, 13 to 34 m apart in height from first to last |
| Port | on open sea beside the largest town or village near a coast | a yard of 156 by 57 m and a quay before it |
| Fishing village | the same by a hamlet | a yard of 78 by 33 m, a jetty |
| Ferry | the main island's shore nearest the largest islet, and the shore across, 2.4 to 5.3 km | a yard of 72 by 42 m, a ramp and a walkway, each |

**A frame for each.** A `Spot` has a place, a level and a direction; `a` runs along the direction, `o` to its left. The tower: `a` to the gate. The
park: from the statue down to the gate. By the water: out to sea, `a` = 0 on the shore line. Every number is in game units (33.33 are a metre) in that
frame, so nothing below knows which way a seed turned it. `Spot::at(a, o)` is the point in the world.

**The sea stays.** `far.frag` draws the same shore line as `island.rs` from the same numbers, so no ground moves within 600 units of it. Piers and quays
are floors over the unchanged sea (`worldlib/src/deck.rs`): solid ones down to the bed, others on piles. One walks on them, swims against them and
cannot row under them. They lie 34 to 40 units above the water, because a boat lets go of its rower only onto ground less than 45 above it.

## How it is put together

- `worldlib/src/landmarks.rs` hands a chunk to every place's file as a `Patch`: where geometry goes, what stops people, the chunk, whether it is a near
  one (`detail`) and whether it is made for the view from beyond the chunks (`far`). **The chunk and the far view call the same function**, so what one
  sees from afar is what is there. A maker adds a thing to the chunk its middle is in (`Patch::holds`) and cuts a surface at the chunk's border
  (`town::clip_chunk`).
- `worldlib/src/wharf.rs` is the one place every rule about houses asks (plan, furniture, walls, roof, supplies, collision). Each kind of house is made in
  a file of its own, with the same functions as `lodge.rs`. A plan is on cells of 16 units; `Make`, `piece`, `block` and `closed_as` are for all of them.
- Far off (`far`), leave out rods thinner than 10 units: they shimmer. Near, small things only with `detail`.
- Nothing here has light of its own but the lamp on the tower. Everything is old, and nobody has painted it for years.
- Letters: `cyrillic.rs` (strokes, all letters and figures) or `civic::letters` (enamel, some letters).

| File | What | Rooms (`SERVICE` +) |
|---|---|---|
| `tower.rs`, `transmitter.rs` | the lattice, its yard; the hall | 57, 70–74 |
| `survive_signal.rs`, `sounds/radio.patch` | the signal, the switch, the long night | |
| `statuepark.rs`, `memorial.rs` | the park; the statue | |
| `port.rs`, `portside.rs` | the harbour street, crane, quay; the four houses | 50–53, 75–79 |
| `ship.rs`, `lighthouse.rs` | the wreck; the light | 58, 85–89; 59, 80–84 |
| `fishers.rs`, `sheds.rs` | nets, racks, boats; smokehouse and boat sheds | 54, 55, 90–94 |
| `landing.rs`, `terminal.rs`, `boats.rs`, `boatmodel.rs` | the landings; the terminals; the ferry | 56, 95–99 |

## The radio tower

**The tower.** 150 m of steel lattice after Shukhov's in Moscow: six stacked sections, each a hyperboloid of straight members leaning both ways between
two rings, narrowing from a radius of 600 units at the foot to about 60 at the top, a platform with a rail and a short mast on it. Its silhouette has to be read at 4 km from the
start, so the members are thick (radius 12 to 20 at the foot, not under 10 anywhere but on details). Rust red and a white that has gone grey, in bands. One walks in
between its feet, on their concrete blocks. An aeroplane must not fly through it: every section stops what goes into it as a ring or a cylinder, and nobody
on foot is stopped where there is air. A feeder cable runs on low trestles from the hall to a hut in the middle of the foot.

**The yard.** A fence of concrete panels with a gap at the gate and one where it has fallen, a lorry that never left, two dishes on the ground, cable drums, a fuel
tank for the generator.

**The lamp.** Red, on the mast, from dusk to dawn: lit for two seconds, dark for three, going up and down over half a second. **Never faster**: flashes harm some people (the
siren's rule in `survival.md`). It is seen from as far as the tower is. While the tower is switched to full power it stays lit.

**The hall** (`transmitter.rs`), two storeys, brick, tall windows, РАДИО over the door. Downstairs one high room with the transmitter: a row of steel cabinets with
dead dials along the back wall and one that is lit, a gap in the row where the main switch is (`transmitter::SWITCH`), the generator's room beside it. Upstairs the
operator's room: a desk with a radio set and a Morse key, a bed, a stove, tins; a map on the wall. Somebody lived here for a long time. Supplies: batteries, tape, tins, water, a torch.

## The signal

- **What is on the air.** A hum, day and night: a low buzz of a second and a pause, over and over, as if somebody had to know that it is still there. Every
  minute or so it stops, and a message comes in Morse. Then the hum again. All of it from the synthesiser (`sounds/radio.patch`): no recordings, no voice.
- **Hearing it.** In a car, one key turns the radio on and off. Far from the tower there is noise with the hum under it, near it the hum is clear. As good as
  the reception is, so much of the message can be read: it is written on the screen letter by letter, in step with the Morse, and letters that were lost
  in the noise are dots. Under the open tower one hears the hum without a radio. In the hall the loudspeaker plays it.
- **What it says.** In this order, one after another, the last ones over and over:
  1. `ANYONE. THIS IS THE TOWER.`
  2. `DO NOT ANSWER THE DOOR.`
  3. `THEY COME TO THE HUM. SO WE KEEP IT ON.`
  4. `WHILE THEY STAND HERE THEY ARE NOT WITH YOU.`
  5. `MISHA. PAPA IS NOT AT THE DOOR.`
  6. `ONE MORE NIGHT AT FULL POWER AND SOMEBODY WILL HEAR US.`
- **The switch.** E at the switch in the hall turns the tower to full power, and off again. The lamp stops blinking, the hum gets louder and deeper. The game says
  once what that means: `FULL POWER. THEY WILL ALL HEAR IT.`
- **The long night.** ZombieGame's nights had a beacon that brings the whole horde; ours never had one, so a night brings half of it (`night::pulse_size`). A pulse that
  falls due while the tower is at full power and the player is within 200 m of it brings all of its pulse. Everywhere else nothing changes.
- **The answer.** Who was there for all three pulses, with the tower at full power, and lives to see the dawn, gets an answer: the hum stops for the first time, and Morse
  from somebody else: `WE HEAR YOU. LOOK` and the side of the sky and the distance. There a crate comes down, 1 to 1.5 km off, that holds about three times what others do, and is marked on
  the map. The tower goes back to its hum. Another long night brings another crate.
- It is a function of the game's clock and the seed like everything else, so a session replays. Online the switch does nothing yet, and says so.
- Two of the notes found in drawers already point here: "Nobody is coming with the crates to help us…" and "They came all at once, from the river side. We thought it was
  singing." One more, in the operator's room, names the switch.

**As built** (`survive_signal.rs`, the rules in `survival/src/signal.rs`, `sounds/radio.patch`; checked by `survivalcheck signal`):

- R in a car is the radio (pad: X); on is kept from car to car, not into a new life. Without a tower (continent, no public buildings) it gives noise alone.
- Morse at 12 words a minute; the longest message takes 49 s, so the 60 to 90 s are the hum *between* messages. The tower's own come in order as they
  are listened to (a message counts when half its letters could be read), then the last three over and over. The line stands under the notes' place.
- Under the tower (42 m from its middle) and in the hall it is heard without a radio, clean.
- The answer starts at dawn and is repeated until somebody has heard it or been at the crate. There is one such crate at a time: a later answer
  moves it. It holds what three crates do, has no guards of its own, and finds its exact place when one comes near.
- The hall's note is in the first drawer opened in the hall, outside the other notes' order.
- Online there is no signal yet; at the switch the screen says that it does nothing.
- Console: `tower on|off`.

## The park

After the way up to the statue at Volgograd, in our own forms: nothing here copies a sculpture. 270 m from the gate to the statue, five terraces (`Park::terraces`, 0 is
the statue's end), each a slope of `PARK_BANK` = 460 units below the next, over which a stair 600 wide goes up the middle. A walker climbs them; so do cars.

| Terrace | Long | What |
|---|---|---|
| 4 | 800 | The gate: two granite blocks 8 m high with a relief of banners, a low wall between them and the sides, the road's end, room for three cars |
| 3 | 900 | The avenue: a paved way between two double rows of poplars, benches, lamps that are dead |
| 2 | 500 | A small square with a round basin and in it one figure of rough stone, a man who grows out of the rock |
| 2 to 1 | the stair | The ruined walls: on both sides of it, 5 m high and broken along the top, faces, hands and rifles in low relief, shell holes |
| 1 | 2000 | The long pool, 1400 by 300, green, low; six pairs of figures along one side, a long wall like an unrolled banner along the other |
| 0 | 1400 | The round hall, 14 m across the inside or more, one enters it from the terrace: a ring of wall with names, a hole in the roof, in its middle a hand of white stone that holds a torch, and **the flame still burns**. A second door lets one out towards the statue |
| the mound | | A path that winds or a stair up the mound (`MOUND` = 240) to the statue's square |

- **The statue** (`memorial.rs`) has always looked south. It is to look down its park: turn it with `Park::at`'s direction, its obstacles and its far view too, and leave it as
  it is on an island without a park and on the continent.
- The flame is the one thing that has a light of its own besides the tower. (`survive_fire.rs` and `daylight.rs` have fires.)
- Wreaths, fallen leaves in the corners, one figure without its head, a tent somebody pitched in the hall's shelter. Grass and moss between the slabs, and no trees but the planted ones.
- Paving is geometry on the ground's mesh, cut to the chunk, a little above it, as the towns' squares are (`parks.rs`, `paving.rs`).

## The port

The town's port, one street behind the quay: whoever comes down the road stands between the harbour master's office and the warehouse and sees the sea, the crane and the
ship on the beach. The yard is `a` -2500 to -600, the quay -700 to 900, at `o` -1900 to 1900; the pier goes out at `o` 1450 to 1800, the mole at -2500 to -2200 and turns before the
basin (`places::PORT_DECKS`).

- **The harbour street** from the gate at `a` = -2500 to the quay, 260 wide, and along the houses: asphalt, kerbs, rails set into the quay for the crane.
- **The crane:** a portal crane on the quay, 25 m high, one walks and drives under its legs. Its jib points at the sea. Seen from far.
- **On the quay:** containers and crates one can climb on or hide behind, bollards, tyres along the edge, a stack of fish boxes, a forklift, coils of rope, a small
  boat on trestles. Room to walk everywhere, and one stack that is a way up onto the warehouse's roof.
- **The harbour master's office**, two storeys, a bay window upstairs to the sea, ПОРТ on the front: a counter and files downstairs, the office with radio and charts above.
- **The warehouse**, one high hall with a sliding door as wide as a lorry (`barn.rs` has one), rows of racks, a gallery with an office at one end.
- **The fish hall**, tiled, long sinks and tables, a cold room without a window behind it, РЫБА on the front.
- **The light keeper's house**, a small home with a kitchen and a bedroom (worldgen's rooms, as the lodge has them).

## The wreck and the light

- **The freighter** (`ship.rs`): ran ashore beside the quay on the last night, bow to the sea again since a storm turned her. She lies on the beach at `places::PORT_SHIP`, 24 by 10 m, the front of
  the lot is the side to the quay. She must look like a ship from every side: a hull with a sheer and a raked bow, rust, a list drawn on what is outside and never on the
  floors, a wheelhouse with a funnel aft. In at a hole torn into her side at the sand, into the hold; a stair up to the wheelhouse. Cargo that shifted, crew's bunks. Her name on the bow: НАДЕЖДА.
  Supplies: the best of the port, and something that has been waiting in the hold.
- **The lighthouse** (`lighthouse.rs`): at the mole's end (`places::PORT_LIGHT`), 7 m square at the foot, three storeys, white with a red band that has faded, a lantern room with a rail round it from which one sees the whole bay. The light is dead. The door looks along the mole.

## The fishing village

A hamlet's jetty and what belongs to it. The yard is `a` -1700 to -600, `o` ±1300, the jetty at `o` = 0 out to 1700 with a head across its end.

- **Sheds** (`sheds.rs`): two boat sheds of grey boards, wide doors to the water, a boat on a cradle inside, nets and oars on the walls; the smokehouse, tarred black, a low
  chimney, fish on rods in the smoke room, a bench in the other.
- **Outside** (`fishers.rs`): nets drying on poles, racks of split fish, lobster pots, barrels, two boats pulled up and turned over, a slip of logs into the water, a fire place with
  benches, a lamp post at the jetty's end with nothing in it. A track from the gate to the jetty.

## The ferry

- **The landings** (`landing.rs`), alike and mirrored in wear: the road from the gate runs straight down the yard onto the ramp (`places::FERRY_DECKS[0]`), 260 to each side. Lanes painted for waiting cars, two of them
  still waiting, a barrier that is up on one side and down and broken on the other, ПАРОМ over the road, a board with the times, dolphins (bundles of piles) beside the ramp's end.
- **The terminal** (`terminal.rs`): a low hall with a glass front to the water, a ticket window, rows of seats, luggage that was left, a kiosk, lavatories.
- **The ferry:** a third kind of boat (`boatmodel.rs`), 18 by 6.5 m, an open deck with a ramp at each end and a wheelhouse to one side over it. She lies at the ramp on the main island. F takes the wheel, as with every boat. She is slower
  than a motor boat and turns like a barn; a crossing takes six to eight minutes, and one sees the islet grow. Her engine is a low patch of the motor. One steers her into the ramp and walks off.
  Whoever stands on her deck while she lies there stands on it.
- **Later:** the car aboard. The deck is made for it (three metres between the rails), no more.

## Checks

- `tools/check-roads.sh`: on nine seeds all five are there, and a road comes to every gate.
- `tools/check-civic.sh` has the sixteen houses on every seed: level, dry, clear of roads and lots, a way in, rooms and supplies; alone and fast: `build/civiccheck-rustc places SEED`.
- `survivalcheck places`: nothing grows there, one walks dry to the end of every floor, is not held back by the sea, does not get up from the water, and a boat floats beside.
