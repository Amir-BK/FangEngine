# Ways to play survival

One set of rules, one island, and a small table that says what a mode has: `world/survival/src/mode.rs`. Nothing else asks which mode it is; the rules ask for one of its properties.

| | Survival Arcade | Hardcore Survival |
|---|---|---|
| Number, key | 0, `arcade` | 1, `hardcore` |
| `hunts`: somebody is sent after the player (bands, hordes, brutes, the night's pack, the one that follows, the one waiting in an empty house) | yes | no |
| `crates`: supply crates | yes | no |
| `rewards`: a kill gives stamina, kills in a row a second wind, rounds or a crate; the screen says "Killed" | yes | no |
| `mercy`: softer bites in the first minute and when nearly dead; a bandage and a fire bottle at the start; a pistol, a bat and an evening start after a death | yes | no: every life begins at 08:00 with a bat, food and water on the ground ahead |
| `guides`: the screen points to the nearest door, car, crate and crowd | yes | no |
| `ballistics`: bullets take time, drop, lose speed and drift ([aiming.md](aiming.md)); the setting "Advanced Ballistics" can say otherwise | no | yes |
| `sway`: how much a gun wanders in the hands, Shift holds the breath ([arms.md](arms.md)) | six tenths | in full |
| `fast`: walkers 98 plus or minus 22 units a second, ferals 172, 14 in a hundred are ferals | yes | no: ZombieGame's own, 75 plus or minus 10, 145 and 8 in a hundred |
| `beacon`: the radio tower's switch works: full power calls the whole night's pack there, and who holds out gets an answer and its crate ([landmarks.md](landmarks.md), "The signal") | yes | no: the tower hums and sends as ever, its switch is dead |
| `appetite`: how fast food and water run down, beside ZombieGame's | 1: water lasts half a day of the clock (15 minutes), food two thirds | 0.5: water lasts a whole day (30 minutes), food a day and a third |
| `markers`: the map's markers stand in the world too; the setting "Markers in the world" can say otherwise | yes | yes, for now |
| `strangers`: how many other people live on the island, beside what is designed ([npcs.md](npcs.md)) | 1 | 0.6 |
| `company`: seconds without anybody near until somebody comes by | 240 | never |
| `raids`: bands of bandits are sent after the player | yes | no |
| `flesh`: the health that one point of a weapon's damage takes from a person, the player too | 18: six hits of a pistol, four of an AK, two of a Mosin | 26: four, three, one |
| `decay`: how weathered the buildings look, 0 kept to 100 left for years ([bleak.md](bleak.md), "How weathered"); the picture only | 100 | 100 |
| `voxel_build`: Voxel Build Mode, T builds with cubes (`survival.md`) | yes | no |

**Onslaught** (4, `onslaught`) is a mode here too, a round with nothing kept: what it has besides is in [onslaught.md](onslaught.md).
**Airlift** (5, `airlift`) is one too, flown and never on foot: [airlift.md](airlift.md).
**Squad** (6, `squad`) is one in turns, seen from above, with nothing kept and no zombies: [squad.md](squad.md).

**The same in both:** the zombies that live in towns and houses, what they see and hear, their cries, the two on duty in a police station; loot; doors, bars, windows, wardrobes, fire bottles, sirens; dark nights and the narrow
torch; the radio tower's hum and Morse; the map; the hit marker; the shelter that a car gives. These are the places to look when hardcore is to be harder still.

In hardcore a night is dark and nothing more: nobody comes because it is night. What makes it dangerous is that the player sees nothing and the light and noise they make carry as they always did.

## Choosing one

- **Launcher:** Game Mode, Survival Arcade or Hardcore Survival. A settings file says `mode=survival` (arcade, as it always meant) or `mode=hardcore`.
- **Without the launcher:** `FANG_SURVIVAL=1` is arcade, `FANG_HARDCORE=1` beside it hardcore, `FANG_TEST_MAP=1` beside it the Test Map, `FANG_ROYALE=1` Battle Royale, `FANG_ROYALE_ZOMBIES=1` beside that Zombie Royale (all below).
- **Voxel Build Mode** follows the mode; `FANG_VOXEL_BUILD=1` or `0` turns it on or off in either, also from the launcher. (The owner, 25 December 2026: cubes of 1.2 m clash with the look of the game and are not the
  building that was meant for it, so hardcore is without them. The name leaves room for another build mode later, more in the way of Project Zomboid. Breaking things is in both.)
- **Building with blueprints** ([player-building.md](player-building.md)) is in both modes; "Blueprint building" in the settings (Game) turns it off, and `FANG_BLUEPRINT_BUILD=0` or `1` wins over that. Where there are no cubes, T is its key.
- **A server:** `--mode arcade` or `--mode hardcore` when it is started (`tools\server.cmd --mode hardcore` for one on this machine). It says its number in the `options` of Here and Welcome, bits 1 to 3; the list of servers
  and the console show it. It is not kept in the save. A server's zombies go by `fast`, so hardcore's are slower and fewer of them are ferals. Crates and fights are not on a server yet (slice 5 of
  [multiplayer.md](multiplayer.md)): that slice must ask the mode what it may do.
- **Checked** by `survivalcheck hardcore`: a day and a night of both side by side.

## The Test Map

For trying things out without looking for them: Test Map in the launcher, `tools\testmap.cmd`, or `FANG_TEST_MAP=1` beside `FANG_SURVIVAL=1`. It is not a `Mode` of its own, so a server does not have it: it is arcade's rules with nobody sent
after the player, on an island of 1.5 km radius (`worldlib/src/testmap.rs`). `FANG_ISLAND_KM` still makes it larger.

- **At the start,** on the airfield's apron: every car shape, every bicycle, a full stack of every item in rows by kind, and the aircraft the airfield has. A new item or bicycle lies there by itself; a new car shape needs its line in `CARS`, or `survivalcheck testmap` fails.
- **At the nearest shore** that suits them, a few hundred metres away: a rowing boat, a motor boat and the ferry. `tp boat` and `tp boat ferry` in the console (F1) lead there, `tp spawn` back.
- **Nobody lives there** and nobody comes at night; `zombies 6` brings some. Hunger, thirst and wounds are as in arcade.
- **After a death** all of it is laid out again.

## Battle Royale, alone against bots

The launcher's last Game Mode but one, `tools\royale.cmd`, or `FANG_ROYALE=1` beside `FANG_SURVIVAL=1`. In `mode.rs` it is `ROYALE` (2, `royale`), not in `ALL`: a server cannot play it yet. It has arcade's numbers for sway, speed, flesh and
bullets; no zombies, strangers, raids, crates, rewards, mercy or guides; buildings that look left not long ago (`decay` 60); no building, whatever a switch or a setting says; food and water do not run down; nothing of a base (`keep.rs`) is read or written.

- **The island** (`worldlib`'s `royale.rs`). Every round has a small one of its own, made from its seed: a town of 90 to 180 houses in the middle, country and lakes round it, 1.9 to 3.7 square kilometres of land, nowhere more than 1130 m from the
  middle. (The owner's idea, 26 December: smaller, and since islands are made by rule, a new one each time.) All of it is loaded before the round begins (`World::load_island`, some 3000 chunks, `World::rmax` 64 so that they keep their slots), so every bot walks,
  shoots and is shot wherever the player is. That costs 1 to 2 s before each round and about 70 MB. Rooms open only near the player, as elsewhere: a bot far from him lives on what lies out of doors and on the dead.
- **The drop** (`airdrop.rs`). The player and 19 bots ([npcs.md](npcs.md); of 100, about 35 rookies, 35 regulars, 20 veterans, 10 elites) sit in an An-2 with a jacket, trousers and a daypack. It flies at 45 m/s, 400 m up, straight over the island within 200 m of
  its middle: a line and the time, no flight model. Space or F jumps once the coast is passed; 9 s before the far coast everybody still aboard is put out. The fall and the canopy are those of any jump (`skydive.rs`), but that the canopy opens by itself at 150 m. Six bots in ten make for the
  town, the others for places within 450 m of the line; they steer the same canopies, land within 40 m of where they meant to, can be seen and shot on the way, and are bots like any other once down. Nobody in the aeroplane can be hurt.
- **Weapons** lie about, 48 places in the town and 90 over the island (a gun with its rounds, at every third a bandage and a bat or hatchet), and most are in the houses. A bot without a gun goes for the nearest that lies open within 270 m, as a player does by the gold light over it.
- **What the houses hold** (`loot::round_room`; the switch is `shelves.round`) is a table of its own, as nobody eats or builds: guns, each with three magazines of its rounds, the strong ones rarer; rounds, bandages, medkits, things to strike with, parts for
  guns, now and then a large pack. One room of every ground floor has a gun for certain, open on the floor; in all it is between 2 and 3 a house. The owner found no weapon in the first version, which had survival's tables (food, water, a pistol in 8 of 100 bedrooms).
  A gun that lies open within 45 m has a thin gold light over it, indoors and out (`royaledraw::lights`): a pistol on a dark floor by day was next to invisible. Walls hide it, and one in a cupboard has none, so that a look inside still pays:
  one cupboard in three at home, nearly half in public buildings (`ROUND_SHUT`). By survival's rule it was one in twenty, and the owner took them all for empty.
- **The circle** (`world/survival/src/royale.rs`: pure, integers, a seed and a time say everything, so that it can become plain Rattle). Each next circle lies wholly in the last.

| Stage | It stands | It closes | to a radius of | Outside, health a second |
|---|---|---|---|---|
| start | | | 1200 m, the whole island | |
| 1 | 90 s | 120 s | 500 m | 1 |
| 2 | 70 s | 60 s | 200 m | 2 |
| 3 | 60 s | 45 s | 100 m | 3 |
| 4 | 45 s | 40 s | 35 m | 5 |
| 5 | 30 s | 30 s | nothing | 8 |

  Its clock begins 75 s after the last can have jumped, about 2 min into the round, so a round is over after 12 minutes at the latest. The seed of the circles is drawn again until each lies mostly on land and the last on a dry place. Bots know the next circle, as the
  player does from the map, and set out in time. In six rounds of bots alone all had come down and most had a gun after 90 s, half were gone after 2 to 5 min, and one was left after 8 to 10 min 30; the circle took none or one.
- **The hands** (the owner, 30 December 2026). Q and E lean out (`Mode::leans`; [aiming.md](aiming.md), "Leaning"); one backpack at a time, and weapons and what heals take free keys of the hotbar by themselves (`Bag::round`; [inventory.md](inventory.md), "In a round").
- **The end.** A death gives the place (bots left, and one) and who did it: a bot's name, level and weapon, or the circle. The last one alive is told that he won. Should the last bots and the player fall in the same step, the player has won.
  Enter begins the next round, on another island with other loot.
- **On the screen:** no food and water; how many are alive, the player's kills, when the circle moves or stops, and outside it the way back; on the map (which opens at the nearest view that shows it) this circle in white, the next in orange and, while one is aboard, the aeroplane's line; in the world a see-through wall 18 m high (`royaledraw.rs`).
- **Seeds.** `FANG_ROYALE_SEED=N` names the first round's; without it a window takes the clock's and a picture or check 1. A tape has it.
- **Checked** by `survivalcheck`'s parts `royale`, `royaleidle`, `royaleloot`, `royalefar` and `peek` (the hands).
- **For the server (R1 to R5 below):** the circle's rule (R3) and its table as they are; the order of a round's end (R2): who is left, the tie, the place; the island and the drop: the line and the bots' falls are functions of the seed and the time, but the whole island has to be loaded, and so it needs a host of its own;
  the HUD, map rings and wall (R3) as they are. Not from here: everything about other players (R1, R4, R5).

## Zombie Royale

The owner's idea, 26 December 2026: Battle Royale, but the zombies are still there, are drawn to gunfire and besiege buildings. The launcher's last Game Mode, `tools\zombie-royale.cmd`, or `FANG_ROYALE_ZOMBIES=1` beside
`FANG_ROYALE=1`. In `mode.rs` it is `ZOMBIE_ROYALE` (3, `zombie-royale`): `ROYALE` with three numbers changed (the third: its buildings look left for years, `decay` 100), so everything above holds for it too.

- **`residents` 0.5:** half of those who would live there by ZombieGame's numbers (the country has as good as nobody in survival since 27 December 2026, but here the dead are meant to be everywhere), over the whole island from the start (`foes_everywhere`), not only round the player: some 350 to 550, most of them in the town. Those in houses wait until their rooms open. Nobody is
  added or put away afterwards. With all of them (700 and more) half the bots fell to them within two minutes; with a third they hardly mattered.
- **`gunfire` 3:** a shot is heard by zombies three times as far as elsewhere, about 85 m of a rifle, less of a pistol, a third of it with a suppressor; bots hear as they always did. They go all the way to where it fell.
- **Sieges.** One that comes for a shot out of a house, while who fired is still in there, knows it (`SIEGE`): it is after him for 25 s, seen or not, beats down doors and climbs through windows. Whoever leaves the house in time is not found. Each new shot brings more. (Of bots only those near the player are besieged: elsewhere rooms are not open.)
- **They follow the circle** (`foes_follow`): a few of those outside the next one set out for it each second, until 70, 45, 28 and 20 are in it or on the way, stage by stage. Without that the last circles were the quietest places. The circle does not hurt them.
- **Bots** see them, fight them and are bitten: of 19, four to eight fall to zombies. A round takes about as long as the other's, 7 to 10 minutes.
- **On the screen:** "Zombies killed you" where a bite or its bleeding did, and the zombies killed beside the kills at the end. The dead have nothing to eat on them, but a bandage.
- **Cost:** about 1 ms a frame of simulation more than the same round of Battle Royale, on a busy machine; nothing that shows on the graphics card.
- **Checked** by `survivalcheck`'s parts `royalezombies` and `royalesiege`.

## Adding a mode

A `Mode` in `mode.rs` with the next number (a number once given stays), an entry in `ALL`, and in `settings.rs` if one can play it alone. A server has three bits for the number, so eight modes; a game that does not know a server's number
says "another mode" and can still join, so a mode whose rules an old game would get wrong also needs a new protocol number.

## Battle royale: a plan, nothing built

Written on 24 December 2026, from what the server could do that day. It was to be a mode of a server only: 2, `royale`, since there was nobody to play it against alone.
(Since 26 December there are bots, [npcs.md](npcs.md), and one plays it alone against them: above. A server has none yet, and what follows is the plan for playing it on one.)

**What a round is.** Players gather, are dropped over a part of the island without anything, find weapons in the houses, and are pressed together by a zone that shrinks. The last one alive wins, and the next round begins,
round another town and with other loot.

**What is there already**

| Needed | Today |
|---|---|
| Many players in one world | 32, walked against for a minute: 1.1 ms a step of 33 |
| Loot that nobody can know beforehand | a house's seed comes from the server's secret, and only to who is within 3 chunks |
| Other loot each round | the seed has a `round` in it: one more, and all houses are laid anew |
| Weapons | single player's pistol, shotgun, submachine gun and three rifles |
| A way down | the An-2 flies; there are no parachutes |

**What it waits for**

- **3c, on the ground:** what the dead leave behind.
- **5, fights, needs, death:** shots decided by the server. A player who is shot at is put back to where the shooter saw them, at most 200 ms, as planned for zombies.
- Not for 4 (zombies for many, built), if the first version has none.

**What is new, in order**

| | Slice | Done when |
|---|---|---|
| R1 | **Players hurt players.** A property of the mode, off in arcade. In hardcore the owner decides: DayZ has it, the plan for multiplayer so far does not | scripted duels with 100 ms of delay: both sides agree on who fell |
| R2 | **Rounds.** Gather, drop, play, end, again; a world of its own for each that is never saved; whoever comes late watches | a hundred rounds by script, without a restart and without memory growing |
| R3 | **The zone.** A circle that waits and shrinks, each inside the last; on the map, as a wall one sees, and as harm outside it | the rule is proved: the next circle lies in the last, and ends on land one can stand on |
| R4 | **The way in, and watching.** First a spot of one's own at the edge, later the An-2 and a parachute; after death the eyes of another | two browsers and a Windows exe play a round to its end, hidden |
| R5 | **What others may know.** See below | a client's messages hold nobody it could neither see nor hear |

**Three things that are harder than they look**

- **Cheating matters.** A client is told of everybody within 1 km, also behind walls. Among friends that is no harm; here an altered client sees through houses. The server has the walls, so it can hold back whom one could neither see nor hear,
  but that is a line of sight for each pair, and it must be measured on the staging machine before it is promised.
- **It is the opposite of a world that remembers.** The server's saves, doors that stay as they were left and loot that comes back by the hour are what the other modes live on. A round needs none of it: a fresh `areas`, thrown away
  at the end. So one server process plays either rounds or a lasting world, never both.
- **The island is too large.** Its radius is 10 km and a run is 5.6 m a second: nobody would meet. A round takes a circle about 3 km across round a town, which takes 9 minutes to run through; another town next time.

**For the owner to decide, with what I would take**

| Question | First version |
|---|---|
| Alone or in teams | alone; teams need names, colours and a way to be picked up again |
| How many, and how long | from 8, at most 32; about 15 minutes |
| Zombies in it | none at first. Later those that live there, as in hardcore: a shot that calls them is what would set this one apart from others of its kind |
| Hunger and thirst | off: a round is too short |
| Cars | later: slice 7 of multiplayer |

**When.** After slice 5 of multiplayer, and once hardcore and arcade work on a server: the same parts, tried by friends before strangers. R1 is small once shots are the server's; R2 and R3 are the bulk of it. Earlier it would mean writing fights twice.
