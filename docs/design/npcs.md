# People who are not players: NPCs and bots

Asked for on 26 December 2026: bots that simulate players, to test balance and later battle royale, and enemies in the form of bands of bandits. Their senses, aggression, self-preservation and aim are to be tuned by numbers, in several
levels of difficulty that can be mixed, in both kinds of ballistics. No neural network now, but a controller that one could drive later.

**The idea.** An NPC is a second player: the same figure and step on foot (`walker::walk`), the same needs, bag, weapons and rounds. What makes it an NPC is only who presses the buttons. So whatever a bot does a player could do, and what a bot
finds hard tells something about the game.

```
 world, zombies, people, loot                                           walker::walk, weapons, rounds, doors, loot, planks
          |                                                                                ^
          v                                                                                |
   EYES AND EARS  ------- View ------->   DRIVER: Script, or Outside   ---- Controls ---> BODY
 (senses of its level)  (what it knows)   (a model, a test, a person)    (what a player's  (limits: turning, the gun's
                                                                           hands do)        cone and sway, breath)
```

- **The eyes** make a `View` out of what this NPC can see and hear. A driver never gets anything else: no place of somebody it has not noticed, no health of others.
- **A driver** turns a View into `Controls`. The scripted one (`Script`) has all the skill in it: how fast it reacts, how well it lays a gun, when it runs.
- **The body** does what the Controls say, within what a figure can do. How fast it can turn, the cone of the gun, the sway and the breath are the body's and hold for every driver, a model too.

ZombieGame has nothing to port here: its NPCs are givers of quests without damage or thought. `sim/mob-tactics.js` (a pack takes turns) is about rats.

## Where things are

| File | What |
|---|---|
| `world/survival/src/npc.rs` | the numbers: `Skill` by level, `Nature`, roles, `Mix`, what a weapon does to a person. Pure |
| `world/survival/src/npcio.rs` | `View` and `Controls`, and both as rows of numbers for a model. Pure |
| `world/survival/src/npcaim.rs` | laying a gun: the solution with drop, lead and wind, and the errors of a level. Pure |
| `world/survival/src/npcmind.rs` | `Script`: the scripted driver. Pure: a View in, Controls out, its own dice |
| `world/worldlib/src/survive_npcs.rs` | `Npcs` in `Survival`: who there is, and one step of each |
| `world/worldlib/src/survive_npceyes.rs` | the eyes and ears: from the world to a View |
| `world/worldlib/src/survive_npchands.rs` | the body's hands: shots, blows, reloading, being hurt |
| `world/worldlib/src/survive_npcday.rs` | the day's work: taking, searching, boarding up, eating, bandaging |
| `world/worldlib/src/survive_npccome.rs` | who comes and goes: strangers, raids, the console's `npc` |
| `world/worldlib/src/survive_npcways.rs` | the way to a place, round what stands about and through doors |
| `world/worldlib/src/npcshow.rs`, `world/worldvk/src/npcdraw.rs` | their figures in the picture |
| `world/npccheck` | the arena: duels, bands, last one standing, and the checks; `tools/npc-arena.sh` runs it |

`FANG_NPCS` is one of the switches of the full game (`settings.rs`, `FULL`). Off, nothing of this runs, no dice are drawn and a run is what it was, bit for bit; a tape without the switch plays without it.

## View and Controls

Both are plain structs in `npcio.rs`, with a `VERSION` that goes up when a field changes. Angles are seen from the NPC: a `bearing` is how far it would have to turn to face something, in radians, more to the left (as yaw), and `rise` the
same upwards. Distances are game units (3 cm).

**View**: itself (health, breath, bleeding, food, water, speed, stance, indoors, how far up it looks); the gun (which, loaded, magazine, spare, seconds of reload and until the next shot, the cone it shoots in now); whether rounds fly, and the
wind across and along; how dark it is; when and from where it was last struck, and when a round last went by; up to `KNOWN` 6 others it knows of; up to 3 noises; up to `PLACES` 8 places it could go to; the way to the one it goes to; how far it
could walk in 16 directions; its band.

A **contact** is whom it knows of: what (person, zombie), which side (foe, stranger, friend), bearing, rise, distance, speed across and towards it as judged, seen now or seconds ago, how sure, whether it stands, sneaks or lies, has a gun, and
aims at the one who looks. Of one out of sight it is the last place, which grows old and is forgotten.

A **place** is something to do or somewhere to be: cover from the worst contact (with the side to look round), a thing to take, a body to search, a house not yet looked through, an opening to board up, a post to watch from, the leader, where a
foe was last known, a way out, the middle of the zone. For two minutes after it ran from somebody it is offered no thing, body, house or post whose way leads past where that one was (bandits are).

**Controls**: ahead and aside (-1 to 1), turn and tilt (radians in this step), sprint, sneak, aim, fire, reload, act (E: take, open, search, work), which hand (keep, gun, blade, bandage, food), and which place it goes to.

**Rates.** The body takes the 30 steps a second of `walker`. The eyes look 10 times a second while there is a foe and 4 times else; between two looks they follow whom they see. The View is made anew and the driver answers in every step, so that
aim is smooth. An NPC cannot lie down yet: Controls has no button for it.

## Levels, natures and mixes

A `Skill` is one row of numbers, and there are four: **rookie, regular, veteran, elite**. Every number has a name (`npc::NAMES`), and the console, the arena and `FANG_NPC_TUNE` set it by that: `npc tune veteran reaction 0.3`.

| Group | Numbers |
|---|---|
| Senses (the body's) | `sight`, `view` (half the angle), `notice` (seconds), `hearing`, `memory`, `night` |
| Aim | `reaction`, `swing` (radians a second), `first` (error of the first lay), `settle` (seconds until it is gone), `steady` (what stays, wandering), `track` (seconds behind one who moves), `patience` (fires at this chance of a hit), `head` |
| Aim with flying rounds | `lead`, `range` (error in judging distance), `windage`, `correct` (how much of an error it takes out after a miss it saw) |
| Trigger | `burst`, `pause` |
| Nerve | `courage` (against people only; from zombies it runs when there are many, or when it is at `flee`), `caution` (use of cover), `press` (closes in or stays off), `flank`, `heal` and `flee` (health at which it does) |

A **nature** bends the nerve and says how it meets the player: *friendly* (never shoots first), *wary* (keeps away, warns, and shoots who comes on or lays a gun on it), *hostile* (shoots on sight, if it thinks it can win).

A **role** is what it does with its day: *scavenger* (goes from house to house and takes what is useful, for real: it is then gone), *builder* (picks a house, boards up its windows, bars its doors and stays in it), *bandit* (with a band: its
leader goes, the others keep near it, spread and flank), *fighter* (only fights: for the arena).

A **mix** is a share for each level: `rookie:3,elite:1`. Who comes by themselves is drawn from one that grows harder with the nights lived (`Mix::after`: 60 % rookies at first, 10 % after a week). A band's grows a third as fast, and after the first night its leader is
better by one level (`npc::of_group`). A round of battle royale would have a mix for all its bots.

## Fight or flight

Whoever is struck or shot at takes the one who did it for a foe from then on, whatever his nature. Out of nowhere he cries out first ("Hey! What was that for?": `npcio::HURT`, which the body says; no driver has it among its words). A round that only goes by is held against
the shooter too, with one exception: a stranger's, where a zombie stands within 9 m, was meant for the zombie. A bandit, and whoever is the shooter's foe already, takes it as meant for him.

`Script::odds` weighs what he has against what the other holds. A gun counts 0.8 wherever the other is, a blade 0.45 and bare hands 0.25 within 7 m, and farther off as little as a quarter of that. His own side counts for more with his level, his health and with every one of his band near by; health down to nothing
takes only half of it, or else nobody would stand after the first blow. Whoever hits from more than 4.5 m away has a gun, seen or not. He runs when the odds are worse than 1.1 less his `courage`, and three things bend that:

- **Heart.** Each has up to 0.2 more or less courage than his level, for life: one rookie runs from what the next stands up to.
- **In a fight already** he leaves it only at odds 0.2 worse; but nobody stands at odds under 0.25.
- **Under `flee`** in health he runs from any person.

Out of breath, with the other in sight within 6.6 m, he turns on him for at least two and a half seconds, whatever the odds, and runs on when he has his breath back. In front of a zombie that bars his way he stands for one second.

Whoever runs has no eyes in his back. He goes on for five seconds after he last saw the other, then turns round while he goes on backwards, and only when nobody is there does he stop to bandage himself (until then even a beginner does not forget from whom he runs; and one who has begun with a bandage drops it to run). With a gun behind him he does not run straight. After six seconds he turns and fights if the odds
have changed (his gun against a bat that is now far off). Once the other has been out of sight for eight seconds he goes on with his day, does not look for him, and for two minutes goes nowhere past the place where he was. Bandits do: they fall back, and come again.

How many of 100 stand up for themselves in the first four seconds, and how many hurt the player before it is over (`struck open 80`: half of them friendly and half wary scavengers; the one with a pistol shoots from 9 m; the player goes after whoever runs, for 25 seconds, and never steps aside, so he is hurt more than a person would be):

| Struck with | He has | rookie | regular | veteran | elite |
|---|---|---|---|---|---|
| fists | what he came with | 100 / 100 | 100 / 100 | 100 / 100 | 100 / 100 |
| fists | a pistol | 100 / 99 | 100 / 100 | 100 / 100 | 100 / 100 |
| fists | a bat | 100 / 100 | 100 / 100 | 100 / 100 | 100 / 100 |
| fists | bare hands | 84 / 100 | 100 / 100 | 100 / 100 | 100 / 100 |
| a bat | what he came with | 78 / 95 | 100 / 94 | 100 / 100 | 100 / 100 |
| a bat | a pistol | 100 / 91 | 100 / 100 | 100 / 100 | 100 / 100 |
| a bat | a bat | 60 / 95 | 100 / 100 | 100 / 100 | 100 / 100 |
| a bat | bare hands | 1 / 91 | 60 / 99 | 100 / 100 | 100 / 100 |
| a pistol | what he came with | 18 / 16 | 78 / 55 | 99 / 89 | 100 / 96 |
| a pistol | a pistol | 64 / 38 | 89 / 81 | 100 / 96 | 99 / 100 |
| a pistol | a bat | 0 / 9 | 46 / 26 | 91 / 79 | 100 / 89 |
| a pistol | bare hands | 0 / 9 | 0 / 8 | 8 / 9 | 14 / 11 |

Those are numbers of the arcade mode; with hardcore's harder weapons those with what they came with stand as often, to within six in a hundred. A rookie with bare hands runs from a bat and is caught all the same, out of breath: that is where his 91 come from. Whether so many should stand is a matter of taste: `courage` in the table of
`npc.rs`, or `npc tune rookie courage 0.2` in the console, for the next that come (it is 0.4; at 0.2 of 100 rookies 42 stand up to a bat instead of 78).

## Aim, in both kinds of ballistics

`npcaim.rs` works out the true lay first: straight at the chest where rounds are there at once; with flying rounds the drop for the judged distance (`ballistics::lift` against the sights' zero), the lead from the time of flight and the judged speed, and the drift
of the wind, the last two from one flight followed with `ballistics::step` and kept until gun, sights or distance (3 %) change. What it answers in each step (`Lay`) is how much to turn and tilt, no more than `swing`, and the chance that a shot fired now hits.

Then come the errors of the level. The gun moves `reaction` seconds after a new target; the lay starts `first` off and closes in with `settle`; `steady` wanders about it and grows with one's own movement, a blow just taken and a tired breath. One who runs
across is followed `track` seconds late, and a change of direction leaves the gun behind again. With flying rounds the distance is judged wrong by up to `range`, and only `lead` and `windage` of what is needed is given.

**Misses teach, in both kinds of ballistics.** After a miss it has seen (`View::fall`), `correct` of what the gun's own straying does not explain is taken out: as an angle for one who stands, as a time held ahead for one who goes across, which turns about
with him. So somebody shooting from far off walks its shots in, one who keeps moving is safer, and a better level learns faster. The body must therefore fill `View::fall` for every shot: radians by which it passed the chest of its mark, as that stood when
the round came by, left and up positive.

**The chance** is its own judgement: what it still has to turn, how unsteady it knows it is, the cone, and the size of the target. It does not know its first error or how far its hand trails. It does not wait for better than it can ever have (a
shotgun's cloud at 50 m), and one who waits long for a good shot takes a worse one.

The cone, bloom, climb and sway of the gun come on top, from the body, as for a player.

**What must hold** (`npccheck aim`): the true lay hits; in every case a better level hits no less often a second, and elite clearly more often than rookie, in both kinds of ballistics; and a moving target at 50 m and beyond is hit less with flying rounds. The duels of the arena ask the same of whole fights ("What they are worth").

Why `burst` and `pause` are what they are: with much longer pauses a better level gets off fewer rounds a second than a rookie, and with shorter ones a pistol never comes back to rest between two shots.

## What a weapon does to a person

One scale for everybody, `npc::harm`: a weapon's damage is made for zombies (a walker has 2.1), a person has 100 health, and a mode's `flesh` is how much of that one point of damage takes. It counts between player, NPCs and bandits alike, and is
the number battle royale's first step (players hurt players, [modes.md](modes.md)) will need. A blow of a zombie does to an NPC what it does to the player. Stance counts: one who sneaks is lower to hit, one who lies much lower.

## Hands, and zombies

`survive_npchands.rs` has the rules of the player: draw (half a second), reload, cone, bloom, sway and climb, wind-up and stamina. What a person is to a shot: `npc::GIRTH` wide and `npc::stature` high, for everybody's pellets, rounds and
blows, the player's too. An NPC draws its dice from its own, so the player's shots and the zombies fall as they would without it.

- **Gun** is the one with the most damage a second times the square root of its reach, of those with rounds. One that has just come has it in hand with a full magazine, which its bag did not pay for.
- **An empty gun does nothing**: unlike the player's trigger, an NPC's does not start a reload. The driver asks for one.
- **Walls.** An NPC's rounds and blows stop at walls and wear nothing: only the player's do, so that nothing of his (what a broken wall says and drops) comes from somebody else's shot.
- **Zombies** go for the player or an NPC, whom they keep (`Zombie::after`). One that knows nobody takes the nearest it sees; else it turns only to one nearer than 0.7 of the way, or when its own is dead, gone or out of reach. One that is
  hit knows who did it. A kill or a hit by an NPC tells the player nothing: no count, no mark, and so far no sound of its own either.
- **Fall**: a shot is meant for the one the NPC sees nearest to the line of its gun, within 0.15 radians. It learns where the round went beside that one when it gets there.

## Ways and cover

`survive_npcways.rs` answers three questions about the ground round an NPC.

**The way.** Outdoors it is searched in squares of 24 units round the walker and the goal (at most 96 a side; a goal farther off is made for half the way). What stands about is grown by the body; water too deep to wade is a wall; the
ground's slope stops nobody, as `walker::walk` has it. The way is pulled straight, and `next` is its first corner. A house is one box out there: who has to get in or out picks an outer door that is not barred or boarded up, and inside it
goes as the zombies do (`route`: the doorways, the stairs, round the furniture), with a cache of its own, so that the zombies' stays what it was. A shut door in the way is opened after 0.4 s; a barred one is a wall. One who gets nowhere for
a second shuts an open door whose leaf stands in the way (`route` takes no notice of leaves, and one with a chair beside it can close half a room; no door is shut on somebody), or else steps aside, and after five times, or where there is no way at all, says `lost` and tries again 4 s later. A plan is made every half second outdoors and every third step indoors. An outdoor search that has seen all its squares without the goal, but ran into their edge, looks once more with the squares all round the walker: the way out of a long yard may lead away from the goal. A gap narrower than 50 units may be taken for shut: it need not have the middle of a square in it.

One whose house is shut up round it, because the player has gone away, stands still until the house is open again (`Npc::within`, `npc_awake`).

**Room.** For 16 ways along the world's yaws, how far a body gets before a wall, furniture, a shut door or deep water, up to 300 units.

**Cover.** Places behind houses, cars, trunks, rocks and posts, where one who crouches (30 and 43 units up) is hidden from the eye, and a step of 40 units to one side gives the line again (`side`: 1 its left, -1 its right, 0 over the top). They
are looked for where the shadows of these things begin. Only outdoors: the walls inside a house are not offered. Fences and hedges hide nobody, because `sight_blocked` does not know them.

`npccheck ways` walks 60 ways in two towns, goes to places of cover and on from them, walks two longer than one search reaches, walks every free direction for a second, makes up fights for cover, bars a house, plants narrow dead ends and a wood with rocks and fences,
and times 24 walking (the times are printed, not judged).

## In the game

- **Strangers** live on the island, few of them: scavengers, builders in a house of their own, bandits here and there. They belong to a chunk, by the world's seed (one chunk in 60 with a house, one in 260 without), turn up out of sight and
  not nearer than 50 m, and are awake within 126 m of the player; the others stand still where they were, like the zombies. Their levels are drawn by the nights the player has lived through. They are not kept over a saved game.
- **Company.** The dice can leave the towns round the start empty, and did in the world of the full game: the three nearest have nobody. So when there has been nobody within 72 m of the player for four minutes, somebody comes by: a group as it would
  live here, from out of sight, 50 to 70 m off, on its way past the player. No bandits before the first raid is due.
- **Never more than 24** at a time. When others are to come, the farthest of those who stand still far off are forgotten for them; a house such a one had boarded up stays so. Nobody turns up or goes away where the player could see it.
- **Raids** are bands of bandits sent after the player: from out of sight, 70 to 90 m off, to about where they are. The screen says from which side. They search for four minutes, go away when they find nobody, and are gone once they are 78 m off and out of sight.
- Zombies hear, hunt and bite NPCs as they do the player, and NPCs shoot them; a kill by an NPC is not the player's.
- A dead one lies there with its bag, to be searched like any body.
- An NPC says little, in words over its head: a wary one warns before it shoots.

| `mode.rs` | Arcade | Hardcore |
|---|---|---|
| `strangers`: how many live there (1: as designed) | 1 | 0.6 |
| `company`: seconds without anybody near the player until somebody comes by | 240 | never: being alone is the point |
| `raids`: bands are sent after the player | yes: a quarter of an hour into a life, then 10 to 17 minutes after the last is over; two at first, three or four after three nights, four or five after six (`npc::raiders`) | no: somebody sent after the player is not hardcore's way |
| `flesh`: health one point of a weapon's damage takes | 18 | 26 |

These are first settings for the owner to change.

## What they do all day

While it knows of no foe, an NPC is offered errands (`survive_npcday.rs`), and what it takes is gone for the player.

- **Things** on the ground within 700 units, seen or in the house with it, and in the house it is in (a front is opened first): a gun better than its own or its first, rounds for it up to four magazines, something to strike with if it has nothing, or no gun and this is better, bandages under 3, food and drink by how
  empty it is and how few it carries (under 3 of each), a bigger backpack, wood and nails for a builder. Everything else stays. What lies in the house it is in comes before the next house.
- **Bodies** within 700 units, of zombies and NPCs, once each: 2.5 s, then the same rule. A dead NPC has all it carried on it, the rounds in its guns beside them, for as long as it lies there; the player searches it with E like any body.
- **Houses** within 1500 units whose things are laid out (those round the player): it goes in, and is done with it when nothing useful is left or after 25 s. It remembers the last 24. What it is on its way to it does not lose from sight when the way
  leads away from it at first.
- **A builder** takes the nearest dwelling for its own, boards up the ground floor windows and bars the outer doors but one, at the player's cost in wood, nails and time, then keeps watch inside, from one place and another. A house that somebody has boarded up is left alone. Short of materials, food or water it goes
  out, no farther than 2400 units from home. In houses that are nobody's it **breaks up furniture** as the player would: what is of wood and large enough gives it wood and nails, by the player's blows, noise and yield
  (`survival::breaking`), with the best tool it has; once it has enough for six boards it goes home and builds on. Hungry or thirsty, with nothing left to find round its house, it wanders off like anybody without a house, and comes back when it has eaten.
- **Who goes with others** keeps behind and beside the one who leads, by where that one walks (in a house and in narrow places at its heels). While the leader is at something, or has less than 9 m to go, the others look for themselves at what
  lies within 13 m; when it walks on they come after it. What one of them goes for, the others leave to it. Builders who came together share a house and work each for themselves.
- **A zombie that gets no nearer** for 6 s, because it stands behind a fence or in the next room, is not waited for: it is left alone for 45 s, unless it gets through or either strikes.
- **Eating, drinking, dressing wounds** takes 1.5 to 2.5 s, and a blow, a shot of its own or running off stops it, as it does any errand.
- **One without a weapon** that knows of a foe looks for something to fight with first (`Mood::Arm`): what lies nearer to it than to the foe, a body, a house. It fights with its fists only when the foe is at its throat (7 m).

`npccheck day` tries each errand with a driver of its own; `npccheck alone` lets builders, a scavenger who begins with nothing and two who go together live as the game drives them, and `npccheck comes` watches who comes by in 20 minutes.

## How they look

Each one that is seen has a `Character` of its own, as the other players of a shared world have (`npcshow.rs` moves and poses it, `npcdraw.rs` draws it). It is the simulation's figure between its last two steps, so it moves
smoothly at any frame rate, and nothing of the picture is read back: a tape plays the same with and without it.

- **Who is drawn.** The 16 nearest that are not behind the eye, none farther than 420 m. A figure is built when one first comes into view, at most one a frame, and dropped after 5 s out of use. Without NPCs none of this runs.
- **Clothes.** What it wears by its bag (`npc::clothes`, `clothes::worn`), so that whoever searches the body finds what was seen on it; colours, hair and skin from its number, the same every time. Bandits wear dark jackets and black trousers, and a cap or a beanie.
- **Arms.** The player's own stances (`survive_held.rs`): the gun is carried low, comes up when it aims and for a second after a shot, follows how far up it looks, is loaded and swung as the player's. A shot flashes at the muzzle, and its streak starts there (`LONG_GRIP`, `SHORT_GRIP` in `survive_npchands.rs`: measured on the drawn figures).
- **The dead** fall as the player's figure does and lie there; one that already lay there when it came into view is not seen to fall. What it held is not drawn: it is in its bag.
- **Words** stand over the head for as long as `said_t`, up to 90 m, two or three ways of saying each thing by the number. No names. They show through walls, as the names of other players do.
- **Watching.** `FANG_NPC_WATCH=1` (`NpcShow::watch`) or `npc watch` in the console writes level, role, health and what it is doing over each head.
- **For pictures.** `FANG_NPC_ACT=aim,shoot,reload,run,sneak,dead,say,side` draws everybody as doing that; the simulation knows nothing of it. With `FANG_CMD`: `FANG_CMD="tp tower; at 897; npc bandit veteran 3" FANG_CMD_AT=2`.

## Trying them out

Console: `npc bandit veteran 3`, `npc bandit rookie:3,elite:1 4`, `npc scavenger`, `npc builder wary`, `npc raid`, `npc list` (each with its place, for `tp X Y`), `npc clear`, `npc tune LEVEL NAME VALUE`, `npc watch` (what they are about, over their heads).

The arena needs no window and no graphics card:

| `bash tools/npc-arena.sh` | Answers |
|---|---|
| `duels` | win share, hit share and time to kill for every pair of levels, by weapon, distance and ballistics |
| `bands` | how often a lone one of each level, and how long somebody who only stands there, lives through a band of 1 to 5 as it comes after 0, 3 and 7 nights: all fight to the end, or with `bandits` as its last word they may run, as in the game |
| `struck` | the player, played by his own keys, goes for somebody who did him no harm: who stands up for himself, who runs, what it costs the player. `build/npccheck-rustc struck watch rookie kit bat 3` follows one, `struck follow rookie 4` stays at the heels of 200 who run |
| `royale` | last one standing: 12 of mixed levels who begin with nothing, weapons lying about in a small town, and a circle that closes: who wins, how long, who kills whom with what |
| `lives` | a scavenger alone: how long it lives, what it dies of, and the longest it stood in one place. `build/npccheck-rustc lives SEED MINUTES builder watch` follows one, a line a second: what it does, needs and could do |
| `soak` | the whole game as it comes, 20 minutes at a time (`MINUTES=60` longer), round somebody who cannot die and goes about the towns on foot or by car: whom one meets and when, what a step takes, who gets stuck, stands about, vanishes in sight or changes his mind five times in a second (`who`: everybody, every ten seconds) |

The last two found what no short check had: a builder with nothing left but crackers who died of thirst about to eat them, survivors who waited eleven minutes for a zombie behind a fence, builders who starved in their own house, and that after half an hour nobody
came any more. Run them after every change to what NPCs do all day or to who comes, `soak` once with `MINUTES=60`.

**In the game's rounds** ([modes.md](modes.md)) the circle starts 1.2 km wide. There a bot is told of the next circle (`Circle::next`, `View::zone`'s `next_outside` and `next_left`) and sets out with a caution-scaled lead time, spreads its target inside the next circle, upgrades weak guns nearby, and lands near scattered ground guns. In a round a hurt or outnumbered `Fighter` disengages to heal instead of fighting to the death, keeps combat inside the safe zone, and in Zombie Royale (`View::gunfire` > 1.5) prioritizes armed humans over distant zombies, kites small packs quietly, and evacuates houses after firing a loud shot indoors. The arena has none of this, so its numbers stand.

**What the arena does not say yet.** Its world is the ring of chunks round one eye, about 180 m each way. A round of battle royale 3 km across needs the world of a server (`World::for_many`) and is not covered. And a bot is not a person: what a level is worth against
somebody at a keyboard has to be played.

## What they are worth

Measured on 26 December 2026. After a change of a number run the table again (2 to 30 s each).

**Duels**, one against one, 16 at each of three distances for six guns, in the open: how many the better one wins, and the seconds until then.

| | regular against rookie | veteran against regular | elite against veteran | elite against rookie |
|---|---|---|---|---|
| rounds at once | 83 % 23 s | 85 % 13 s | 75 % 7 s | 97 % 9 s |
| flying rounds | 85 % 23 s | 88 % 12 s | 76 % 6 s | 98 % 7 s |

By distance they differ more: with an AK two elites are done in a second at 15 m and in half a minute at 80 m.

**Raids**, in a town, from 40 m, both sides knowing of each other: won by the lone one with rounds at once / flying (`bands town 96`), and how long somebody lives who only stands there.

| Nights lived, bandits | regular | veteran | elite | stands there |
|---|---|---|---|---|
| 0: two | 26 / 27 % | 75 / 64 % | 93 / 92 % | 15 s |
| 3: three | 2 / 1 % | 33 / 25 % | 58 / 49 % | 9 s |
| 3: four | 0 / 0 % | 21 / 11 % | 45 / 28 % | 11 s |
| 7: four | 0 / 0 % | 18 / 9 % | 41 / 25 % | 8 s |
| 7: five | 0 / 0 % | 4 / 4 % | 19 / 14 % | 8 s |

That is a fight to the end. Bandits in the game may break off, and mostly some do: with them (`bands town 96 bandits`) a lone one is alive after two minutes in

| Nights lived, bandits | regular | veteran | elite | somebody runs |
|---|---|---|---|---|
| 0: two | 49 / 52 % | 80 / 78 % | 97 / 92 % | 79 % |
| 3: three | 5 / 5 % | 51 / 42 % | 69 / 63 % | 65 % |
| 3: four | 1 / 2 % | 28 / 21 % | 61 / 43 % | 67 % |
| 7: four | 0 / 2 % | 25 / 16 % | 48 / 35 % | 59 % |
| 7: five | 0 / 0 % | 15 / 15 % | 42 / 27 % | 68 % |

So the first raid is a fight one can win, and a later one is not to be met in the open: a house, a door shut in time, a car or a long shot have to make up for it. The bot alone in this table uses none of them but cover. Several guns at once are what kills: with the levels
of a band growing as fast as those of strangers, a raid after a week killed whoever stood in the open in 2 s.

**Last one standing**, 96 rounds of 12 who begin with nothing, half of them with each kind of ballistics. All end with one left, after 2 minutes on average.

| | rookie | regular | veteran | elite |
|---|---|---|---|---|
| wins, of 100 places | 2 | 7 | 17 | 19 |
| finds a gun | 86 % | 88 % | 90 % | 93 % |
| kills | 0.4 | 0.9 | 1.5 | 1.8 |

**Lives**, 50 scavengers of each level for half an hour among the zombies of a town: alive at the end 1 rookie, 6 regulars, 28 veterans, 27 elites, and they last 6, 10, 20 and 23 minutes on average. Against zombies the two upper levels are alike: it is numbers
that kill, a better aim is little help, and `flee` at 12, 30 or 45 makes no difference to an elite. Still open, should levels matter there too. All of 24 builders live through an hour, nine tenths of it behind their boards.

**In the game** (`soak`, six walks of 20 minutes through towns): 12 to 15 come, the first is met after five and a half to eight and a half minutes, then up to 5 scavengers, now and then a builder, and 3 to 8 bandits. In an hour it is
two or three raids and 40 to 50 who come, by car 60 to 90; about half of those one meets are bandits. The NPCs' part of a step never took more than 0.8 ms in seven hours of this: the slow steps, up to 9 ms when a town is entered, are there without them too.

**What they cost the machine** (`npccheck cost`): a step of 16 in a fight takes under 0.1 ms, thirty times a second. In a town with 120 zombies hunting, 12 NPCs among them take the survival step of a frame from 0.11 to 0.26 ms on average, and from 0.4 to 0.8 ms at worst. With NPCs off nothing changes, by the count
of instructions too. Drawing 16 figures takes about 1.4 ms of the processor in a frame, most of it bending their skin.

## Not yet

- They cannot lie down, drive, throw anything, or use a crate from the sky. Their hits wear no walls.
- A house far from the player has no things laid out, so nobody searches it. A builder boards up ground floor windows and bars doors with one beam, nothing above and no metal.
- Cover is offered outdoors only, and fences and hedges do not hide anybody (`sight_blocked`). Whether they can use the ladders is not tried.
- No sound when one searches or picks something up; no flinch when hit; a weapon a dead one held is not drawn, but it is in the bag. Nor are the long guns they carry and do not hold.
- They are not saved: a game loaded again has others.

## Hooking up a model

An NPC does not know who drives it. `Npc::driver` is one of three (`survive_npcs.rs`):

| `Driver` | Who decides | For |
|---|---|---|
| `Script(Box<Script>)` | `npcmind.rs` | the game |
| `Own(fn(&View, &mut Vec<f32>) -> Controls, Vec<f32>)` | a function, and the numbers it remembers between two steps | a small model inside the game |
| `Outside` | whoever steps the game: reads `Npc::view` after a step and writes `Npc::controls` for the next | a model asked for all NPCs at once, training, a test, a person |

**What it gets and gives.** `npcio::Row` writes a View as 386 numbers between -1 and 1 and `controls_from` reads `ANSWER` = 31 numbers as Controls: four values, six buttons (down over a half), and a choice of hand, goal and words (the largest of
each group). `Row::new(true)` gives the name of every column too. Bearings are a cosine and a sine; what is not there is 0. `VERSION` goes up when a column comes, goes or changes its meaning: keep it with the weights, and do not use weights of another.

**The least that runs**, checked by `npccheck model` (`world/npccheck/src/model.rs`, with weights set by hand):

```rust
fn own(v: &View, state: &mut Vec<f32>) -> Controls {
    let mut r = Row::new(false);
    r.view(v);
    controls_from(&network(&r.values, state)) // yours: 386 numbers in, 31 out; `state` for a recurrent one, empty at first
}

let id = survival.npc_spawn(&world, newcomer);
if let Some(i) = survival.npcs.at(id) {
    survival.npcs.list[i].driver = Driver::Own(own, Vec::new());
}
```

From outside, for all at once: after each step of the game `r.view(&npc.view)` for every living NPC into one batch, run the model, and write `npc.controls = controls_from(row)`. The answer takes effect in the next step; a goal in it means the places of
the View it was given.

**Where the weights go.** Into a generated `.rs` file as a `const` array, as the shaders are in `fangvk/src/spv.rs`: it then works in all three builds (Rattle, Windows, browser) with no file to load. The multiplications are plain loops, as linked
crates are not possible here: `layer` in `model.rs` is one layer, checked, with x / (1 + |x|) as its bend. For a tanh or a softmax there are `fang::math::{exp2, log2}`.

**What it may cost.** 24 NPCs at 30 steps a second are 720 answers a second. With two hidden layers of 64 an answer takes 3 µs, row and all, and with 128 it takes 6 µs (`npccheck cost`, built by `rustc`): well under 1 % of one core for all of them. A much larger one can answer in every
third step and hold its answer between.

**What stays the same whoever drives.** The body has the limits: turning, the cone, bloom, climb and sway of the gun, breath, wounds, rounds in the bag. The senses are those of the NPC's `Skill`, so a model sees no more than a script of that level would. What a
model has *not* got is the script's `reaction`, `first`, `steady` and `patience`: left alone it lays a gun as exactly as its numbers allow. To keep levels of difficulty give it the View of some steps ago (`reaction` × 30), add an error to `turn` and `tilt`, or let it
decide only where to go and leave the gun to the script: `Script::think(v)` first, then the model's `ahead`, `aside`, `sneak` and `goal` over it. That last way is the one to try first: it is the smallest model, and the levels stay as they have been tuned.

**A run must stay a run.** Same weights, same input, same bits: no clock, no threads, `f32` and `fang::math` only. Then tapes, reports and the checks go on working. A model outside that is not exact has to be recorded with its answers.

**What to train it on.** The script is the first teacher:

```
bash tools/npc-arena.sh rows build/elite.f32 elite flying 200
```

writes a row for every step of everybody in 200 fights: fight, NPC, 386 columns of the View, 31 of the answer (`f32`, little-endian; `elite.f32.txt` names them). In numpy: `np.fromfile("elite.f32", "<f4").reshape(-1, 419)`. After that it can play itself: `Survival::npcs_alone`
is one step of the arena without anything else (about 10 µs an NPC), `npcs_reset(seed)` begins anew, and `world/npccheck/src/arena.rs` shows how a fight is set up, who won and what it cost. Give its NPCs `Driver::Outside` there and put it through `duels` and `bands` beside the
four levels: that says which level it is worth.

## The server

NPCs are in the game for one and in the arena. A server has no fights yet (slice 5 of [multiplayer.md](multiplayer.md)); its simulation is to be plain Rattle, proved. What helps then: the four pure files know nothing of the world, `Feet` and
`Press` are already what a server steps, and a bot can also be a client: a driver that gets its View from what a server tells and sends its Controls as a Press.

## Slices

| | What | Done when |
|---|---|---|
| A | the pure files, one body that walks, sees and hears, the switch, the fingerprint, `npc` in the console | an NPC walks to a place in a town, off is unchanged |
| B | shots, blows, harm between all, the aim, `duels` | the table of duels rises with the level in both ballistics |
| C | scavenger, builder, bandits, strangers and raids, zombies that hunt NPCs, bodies to search, figures and sounds | seen in pictures and in `npccheck` |
| D | `bands`, `royale`, `lives`, writing down View and Controls, and how to hook up a model | the guide's example runs |

All four are done. Next, when they are wanted: bots on the server once it has fights, a round of battle royale with them, and a first model that decides only where to go.
