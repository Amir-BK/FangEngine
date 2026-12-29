# The places an island has one of

A radio tower that still transmits, a park before the sword memorial, a port, a fishing village and a ferry to the largest islet. Every island of
the survival game has all of them (nine seeds tried; of sixty more, two had no room for the park and one no road to the far landing). They need the
island's own roads and the public buildings (`FANG_ISLAND=1 FANG_ROADS=1 FANG_CIVIC=1`), as the ski lodge does, and have no switch of their own.

Status: all of it is built; a section below for each, with what was left out.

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
| `statuepark.rs`, `statuepark_stairs.rs`, `statuepark_trees.rs`, `statuepark_figures.rs`, `statuepark_poses.rs`, `statuepark_reliefs.rs`, `statuepark_hall.rs`, `memorial.rs` | the park; its stairs; its trees; its figures; its walls' reliefs; the hall and mound; the statue | |
| `port.rs`, `portside.rs` | the harbour street, crane, quay; the four houses | 50–53, 75–79 |
| `ship.rs`, `lighthouse.rs` | the wreck; the light | 58, 85–89; 59, 80–84 |
| `fishers.rs`, `sheds.rs` | nets, racks, boats; smokehouse and boat sheds | 54, 55, 90–94 |
| `landing.rs`, `terminal.rs`, `boats.rs`, `boatmodel.rs` | the landings; the terminals; the ferry | 56, 95–99 |

**Finding them.** The map (M) names all of them and the ski lodge, over every town's name, but shows no more than 2 km each way when it is opened: the wheel zooms out.
On the first seed the port is 8 km from the start. `landmarks::named` is the one list, for the map and for the console: `tp tower`, `memorial`,
`port`, `village`, `ferry`, `lodge`.

## The radio tower

**The tower** (`tower.rs`). 150 m of steel lattice after Shukhov's in Moscow: six stacked sections, each a hyperboloid of straight members leaning both ways between
two rings, narrowing from a radius of 600 units at the foot to 72 at the top, a platform with a rail and a short mast on it. It has to be read at 4 km from the start,
so the members are thick (radius 20 at the foot, never under 10). Rust red and a white gone grey, in bands. One walks in between its feet, on their concrete blocks,
into a hut in the middle that the feeder reaches from the hall over low trestles. What flies into the lattice hits it at any height, up the middle there is air,
and nobody on foot is stopped where there is none of it.

**The yard.** A fence of concrete panels, СТОЙ beside the gate, two panels down; a lorry that never left, two dishes on the ground, cable drums, barrels, the
generator's fuel tank.

**The lamp.** Red, on the mast, from dusk to dawn: lit for two seconds, dark for three, going up and down over half a second. **Never faster**: flashes harm some
people (the siren's rule in `survival.md`); `survivalcheck places` checks the rate. It is drawn past the mist, so it is seen from as far as the tower is.
`tower::lamp(hour, t, full)` is steady with `full`, the state of the switch.

**The hall** (`transmitter.rs`), two storeys, brick, tall windows, РАДИО over the door. Downstairs one high room with the transmitter: a row of steel cabinets with
dead dials along the back wall and one that is lit, a gap in the row where the main switch is (`transmitter::SWITCH`), the tuning coil, the loudspeaker, a clock
that stopped; the generator's room beside it. Upstairs the operator's room: a desk with a radio set and a Morse key, a bed, a stove, tins, a map of the island,
and a store. Supplies: batteries, tape, scrap, tins, crackers, water (there is no torch among the game's things).

## The signal

- **What is on the air.** A hum, day and night: a low buzz of a second and a pause, over and over, as if somebody had to know that it is still there. Every
  minute or so it stops, and a message comes in Morse. Then the hum again. All of it from the synthesiser (`sounds/radio.patch`): no recordings, no voice.
- **Hearing it.** In a car, one key turns the radio on and off. Far from the tower there is noise with the hum under it, near it the hum is clear. As good as
  the reception is, so much of the message can be read, by one who knows Morse: **no text says what is sent** (the owner, 25 December 2026: the Morse is
  there to be found; until then the letters stood on the screen). Under the open tower one hears the hum without a radio. In the hall the loudspeaker plays it.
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
- **The answer.** Who was there for the second pulse and the last (the first comes as night falls), with the tower at full power, and lives to see the dawn, gets an answer: the hum stops for the first time, and Morse
  from somebody else: `WE HEAR YOU. LOOK` and the side of the sky and the distance. There a crate comes down, 1 to 1.5 km off, that holds about three times what others do, and is marked on
  the map; the line under the clock points to it once the message has been heard. The tower goes back to its hum. Another long night brings another crate.
- It is a function of the game's clock and the seed like everything else, so a session replays. Online the switch does nothing yet, and says so.
- Two of the notes found in drawers already point here: "Nobody is coming with the crates to help us…" and "They came all at once, from the river side. We thought it was
  singing." One more, in the operator's room, names the switch.

**As built** (`survive_signal.rs`, the rules in `survival/src/signal.rs`, `sounds/radio.patch`; checked by `survivalcheck signal`):

- T in a car is the radio (pad: X), for R reloads the gun one shoots out of the window with; on is kept from car to car, not into a new life. Without a tower (continent, no public buildings) it gives noise alone.
- Morse at 12 words a minute; the longest message takes 49 s, so the 60 to 90 s are the hum *between* messages. The tower's own come in order as they
  are listened to (a message counts when half its letters could be read), then the last three over and over.
- Under the tower (42 m from its middle) and in the hall it is heard without a radio, clean; at full power within 200 m, as far as the long night
  reaches, so that whoever held out there hears the answer.
- The answer starts at dawn and is repeated until somebody has heard it or been at the crate. There is one such crate at a time: a later answer
  moves it. It holds what three crates do, has no guards of its own, and finds its exact place when one comes near.
- The hall's note is in the first drawer opened in the hall, outside the other notes' order.
- Online there is no signal yet; at the switch the screen says that it does nothing.
- In Hardcore Survival (`beacon` in [modes.md](modes.md); the owner, 25 December 2026) the tower hums and sends as ever, but its switch is dead and says so: no full power, no long night, no answer, and no note about it.
- Console: `tower on|off`.

## The park

After the way up to the statue at Volgograd, in our own forms: nothing here copies a sculpture. 270 m from the gate to the statue, five terraces (`Park::terraces`, 0 is
the statue's end), each a slope of `PARK_BANK` = 460 units below the next, over which a stair 600 wide goes up the middle. A walker climbs them; so do cars.

| Terrace | Long | What |
|---|---|---|
| 4 | 800 | The gate: two pylons of granite ashlar 8 m high, their cornices closed from below, on each face a banner in folds over two bowed heads, a low wall between them and the sides, the road's end, room for three cars |
| 3 | 900 | The avenue: a paved way between two double rows of poplars, benches of slats on cast sides (one broken), cast-iron lamps with lanterns that are dead (one bent, one without its lantern) |
| 2 | 500 | A small square with a round basin, dry nozzles and a coping of fitted stones, and in it one figure of rough stone, a man who grows out of the rock |
| 2 to 1 | the stair | The ruined walls: on both sides of it, 5 m high and broken along the top, dressed stone with the brick bare above, windows with nothing behind, shell holes; on each a picture in relief that climbs with the stair (going up under fire on one, holding out on the other) |
| 1 | 2000 | The long pool, 1400 by 300, green, low, a coping round it, nozzles that play no more, weed; six pairs of figures along one side, a long wall like an unrolled banner along the other, under its hem a procession in relief, two rows deep, one of them bearing the hem on a pole |
| 0 | 1400 | The round hall, 14 m across the inside or more, one enters it from the terrace: a ring of wall with names cut into plates of dull bronze, a hole in the roof, in its middle a hand of white stone on a stepped plinth that holds a torch, and **the flame is out**: soot in the bowl, a dead burner, candle ends on the plinth. A second door lets one out towards the statue |
| the mound | | A path that winds or a stair up the mound (`MOUND` = 240) to the statue's square |

- **The sword memorial** (`memorial.rs`) faces down the park, or south where there is no park. Its distant view and its obstacles turn with it.
  The memorial, the sentry in the basin and the bronze worker in town squares use the survivors' planar meshes. When a chunk is built,
  `statues.rs` poses the parts once and shades the faces in stone or bronze. The six pairs along the pool are cast from the same parts in poses of their own (`statuepark_poses.rs`: the trunk, the head, legs and arms of two bones, feet and hands), clothed, with carved helmets, shawls, coats, rifles and a flag (`statuepark_figures.rs`); `survivalcheck places` checks that their feet, knees and rifle butts rest on their plinths. The walls' reliefs (`statuepark_reliefs.rs`) are the same figures with their depth pressed flat and sunk into the wall; on the ruined walls what would lie behind the face is pressed flat before it, so that no arm or leg ends in the stone, and a figure's outline has sides back to the wall, so that it is whole from along the stair too; what faces inward or is over the broken top is left out.
  The sentry is that mesh only in near chunks (some 1,600 vertices more in the basin's); from afar he is seven tapered limbs in the same pose.
- Nothing in the park has a light of its own. (The flame burnt at first; the owner put it out on 2026-12-29: nobody has kept a gas main going.)
- Wreaths of fir and laurel (two lean on the plinth, two stand on wire outside), fallen leaves in the corners, one figure without its head, a tent somebody pitched in
  the hall's shelter with a bedroll, a pot over ashes and a rucksack. All of these are closed solids with shared corners (`statuepark_props.rs`), in near chunks
  only; from afar they are plain stand-ins or nothing. Names are invented.
- **Built** in `statuepark.rs` (gate, avenue, square, walls, pool, paving), `statuepark_stairs.rs`, `statuepark_trees.rs`, `statuepark_figures.rs` with `statuepark_poses.rs`, `statuepark_reliefs.rs` (what is carved on the walls), `statuepark_hall.rs` (hall, mound) and
  `statuepark_props.rs` (what one looks at from a metre).
  Paving and treads are cut on the triangles of the ground's mesh and mark `Chunk::lift`, so one stands on what one sees and no grass grows through.
  Nothing wild grows in the whole rectangle of the park (`Places::cleared`); the poplars are planted in rows,
  but they are the forest's own trees (`grove.rs`) with a poplar's outline, one list for the chunks and the distant view (`statuepark_trees.rs`); without the forest's look a plain spindle.
  `survivalcheck places` walks from the gate to the statue and back on two seeds, without jumping.
- **The stairs** are laid, not draped (`statuepark_stairs.rs`): steps of at most 16 cm, level from side to side, a landing half way, a paved floor above and below,
  balustrades. The ground's mesh has a node every 3 m and lies askew to the park, so it is left out under them (`less_ground`), and `World::base` asks the flight
  (`Chunk::ways`) before the mesh. Anything else that must be level on a slope can be made the same way. They are in the world's stamp (`walker.rs`).
- **Left out or other than planned:** the mound has a straight stair, not a winding path; the hall is not `MAT_INDOOR` (in the dead power that would be
  nearly black), it is dark by its tones and the roof's shadow; the pool reflects the sky and is green mostly by its weed.

## The port

The town's port, one street behind the quay: whoever comes down the road stands between the warehouse and the harbour master's office and sees the sea and
the crane. The yard is `a` -2500 to -600, the quay -700 to 900, at `o` -1900 to 1900; the pier goes out at `o` 1450 to 1800, the mole at -2500 to -2200 and turns
before the basin (`places::PORT_DECKS`). Built in `port.rs` (street, edges, lamps, what was dropped), `port_crane.rs`, `port_cargo.rs` (containers, crates,
boat, lift truck), `portside.rs` (plans, furniture, supplies) and `portside_looks.rs` (signs, roofs, outsides). `survivalcheck places` walks the ways.

- **The street** from the road's end to the quay, kerbs, concrete yards beside it; rails in the quay for the crane, bollards, tyres, ladders, dead lamps.
  Those who left dropped suitcases by the pier and a hand cart; a crate still hangs from the crane.
- **The crane:** 25 m, a portal that a lorry drives through both ways, a machine house, a glass cab, a lattice jib to the sea. Seen from far.
- **On the quay:** containers with numbers (two open), crates, barrels, rope, fish boxes, a lift truck, a boat on trestles.
- **The way up:** crates and containers beside the warehouse, no step higher than a walker takes (24), onto its flat roof. They are stood on in the open
  house (`portside::STACK`, `fit`); the containers also stop cars.
- **The office**, two storeys: a counter and files downstairs, upstairs the chart office with a bay over the sea and a radio room. ПОРТ on front and end.
- **The warehouse**, one hall 170 high with windows under the roof: racks, a sliding door that stands open (lorry wide; cars still stop at a house), a
  person's door at each side, a gallery with the foreman's desk up a stair. СКЛАД and 7.
- **The fish hall**, tiled: sinks, gutting tables, a cold room without a window and a store. РЫБА on the front and the end.
- **The light keeper's house:** living room, kitchen, bedroom (worldgen's rooms).
- Left out: maps and a flare are not items, so the office has fire bottles for the flare.

## The wreck and the light

- **The freighter** (`ship.rs`): ran ashore beside the quay on the last night, bow to the sea. She lies on the beach at `places::PORT_SHIP`; the house is her after half (two storeys), and
  the hull drawn round it is about 34 m by 10 m: sheer, raked bow, transom, rust, НАДЕЖДА on both bows, a hatched foredeck with mast, derrick and winch, a boat deck with funnel,
  ventilators and a lifeboat. In through a hole torn in her side at the sand (a hatch hangs in it), into the hold with its shifted crates; a stair up to the crew's cabin and the
  wheelhouse, whose windows look over the foredeck. The best supplies of the port, and somebody is always waiting.
- **The lighthouse** (`lighthouse.rs`): at the mole's end (`places::PORT_LIGHT`), a square white tower with battered corners, about 20 m: three storeys and a lantern room one walks
  into, windows all round, a gallery with a rail, a red dome. A faded red band. The lens is dead. The door looks along the mole.
- Left out: no list (rooms and hull would part), no way out onto the deck or the gallery (a house's upper doorways are windows), not octagonal below the lantern (the walls are a house's).

## The fishing village

A hamlet's jetty and what belongs to it. The yard is `a` -1700 to -600, `o` ±1300, the jetty at `o` = 0 out to 1700 with a head across its end.

- **Sheds** (`sheds.rs`): two boat sheds of grey boards, a wide doorway to the water with its leaves slid aside (and a small door in the side), a rowing boat on a cradle inside, nets
  and oars on the walls; the smokehouse, tarred dark, a low chimney, fish on rods over a cold smoke stove, a bench in the other room.
- **Outside** (`fishers.rs`): nets drying on poles, racks of split fish, lobster pots, barrels, two boats turned keel up, a slip of logs before a shed, a fire place with benches and
  a pot, firewood, a lamp post at the jetty's end with nothing in it. The end of the track from the gate (the road brings the rest).
- A motor boat and a rowing boat lie made fast at the jetty (`boats.rs`, `MOORED`), as a motor boat does at the port's pier and at the isle's landing; the others are on the beaches.

## The ferry

- **The landings** (`landing.rs`), alike, the wear the other way round across: the road from the gate runs straight down the yard onto the ramp (`places::FERRY_DECKS[0]`), 260 to each side. Lanes painted for
  waiting cars, two real ones still waiting in the left lane (`parkedcars.rs`; one can take them), a barrier that is up on one side and down and broken on the other, ПАРОМ over the road, a board with the
  times, benches and left luggage on the walkway, dolphins (bundles of piles) on the ramp's side away from the walkway.
- **The terminal** (`terminal.rs`): a low hall with windows round its end to the water, rows of seats, luggage that was left, front and back doors; off the hall a ticket office, a lavatory and the kiosk's
  store, each with its own supplies.
- **The ferry:** a third kind of boat (`boatmodel.rs`, `FERRY`), 18 by 6.5 m, ПАРОМ-2, an open deck with a short ramp at each end and a wheelhouse to one side over it that one can walk into. She lies with her
  bow at the end of the main island's ramp, beside the walkway. F takes the wheel from the ramp or the walkway. She is slower than a motor boat and turns like a barn; a crossing takes five to ten minutes.
  Her engine is a preset of its own (`sounds/motor.presets`). Whoever stands on her deck while she lies there stands on it (`World::rafts`).
- **Left out:** the car aboard (the deck is made for it, no more); ferry and boats in online sessions (there are none yet); walking on her while she is under way.

## Checks

- `tools/check-roads.sh`: on nine seeds all five are there, and a road comes to every gate.
- `tools/check-civic.sh` has the sixteen houses on every seed: level, dry, clear of roads and lots, a way in, rooms and supplies; alone and fast: `build/civiccheck-rustc places SEED`.
- `tools/check-planes.sh outsides`: no two faces that look different in one plane, on all of it, with the houses shut and opened.
- `survivalcheck ferry`: one steps aboard, the rails hold, F takes the wheel, and she is steered to the islet and home on two seeds.
- `survivalcheck places`: nothing grows there, one walks dry to the end of every floor, is not held back by the sea, does not get up from the water, and a boat floats beside.
