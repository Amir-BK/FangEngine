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
| `world/worldlib/src/survive_npcs.rs` | `Npcs` in `Survival`: who there is, their step, coming and going, being hurt and dying |
| `world/worldlib/src/survive_npceyes.rs` | the eyes and ears: from the world to a View |
| `world/worldlib/src/survive_npchands.rs` | the body's hands: shots, blows, reloading, taking, bandaging, boarding up |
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
foe was last known, a way out, the middle of the zone.

**Controls**: ahead and aside (-1 to 1), turn and tilt (radians in this step), sprint, sneak, aim, fire, reload, act (E: take, open, search, work), which hand (keep, gun, blade, bandage, food), and which place it goes to.

**Rates.** The body takes the 30 steps a second of `walker`. The eyes look 10 times a second while there is a foe and 4 times else, each NPC in a step of its own; the driver answers in every step with what it last saw, so that aim is smooth.

## Levels, natures and mixes

A `Skill` is one row of numbers, and there are four: **rookie, regular, veteran, elite**. Every number has a name (`npc::NAMES`), and the console, the arena and `FANG_NPC_TUNE` set it by that: `npc tune veteran reaction 0.3`.

| Group | Numbers |
|---|---|
| Senses (the body's) | `sight`, `view` (half the angle), `notice` (seconds), `hearing`, `memory`, `night` |
| Aim | `reaction`, `swing` (radians a second), `first` (error of the first lay), `settle` (seconds until it is gone), `steady` (what stays, wandering), `track` (seconds behind one who moves), `patience` (fires at this chance of a hit), `head` |
| Aim with flying rounds | `lead`, `range` (error in judging distance), `windage`, `correct` (how much of an error it takes out after a miss it saw) |
| Trigger | `burst`, `pause` |
| Nerve | `courage`, `caution` (use of cover), `press` (closes in or stays off), `flank`, `heal` and `flee` (health at which it does) |

A **nature** bends the nerve and says how it meets the player: *friendly* (never shoots first), *wary* (keeps away, warns, and shoots who comes on or lays a gun on it), *hostile* (shoots on sight, if it thinks it can win).

A **role** is what it does with its day: *scavenger* (goes from house to house and takes what is useful, for real: it is then gone), *builder* (picks a house, boards up its windows, bars its doors and stays in it), *bandit* (with a band: its
leader goes, the others keep near it, spread and flank), *fighter* (only fights: for the arena).

A **mix** is a share for each level. A band draws each member from its mix and its leader from one level higher; a mode has one, which grows harder with the nights lived; a round of battle royale would have one for all its bots.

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

**What must hold** (`npccheck aim`): the true lay hits; in every case a better level hits no less often a second, and elite clearly more often than rookie, in both kinds of ballistics; and a moving target at 50 m and beyond is hit less with flying rounds (but
for the shotgun, whose cloud finds what its line of five misses). The duels of the arena will ask the same of whole fights.

**Numbers of `npc.rs` that the check sets itself, and that the table should take:** `burst` 6, 4, 4, 4 and `pause` 0.9, 0.55, 0.5, 0.45 (else a regular gets off fewer rounds a second than a rookie, and an elite's pistol never comes back to rest between
shots), and `lead` 0.65 for a regular.

## What a weapon does to a person

One scale for everybody, `npc::harm`: a weapon's damage is made for zombies (a walker has 2.1), a person has 100 health, and a mode's `flesh` is how much of that one point of damage takes. It counts between player, NPCs and bandits alike, and is
the number battle royale's first step (players hurt players, [modes.md](modes.md)) will need. A blow of a zombie does to an NPC what it does to the player. Stance counts: one who sneaks is lower to hit, one who lies much lower.

## In the game

- **Strangers** live on the island, few of them: scavengers, builders in a house of their own, a camp of bandits here and there. They belong to a chunk, by the world's seed, and are awake within about 2 chunks of the player; the others stand
  still where they were, like the zombies.
- **Raids** are bands of bandits sent after the player. They come from out of sight to where the player was heard, search, and go away when they find nobody.
- Zombies hear, hunt and bite NPCs as they do the player, and NPCs shoot them; a kill by an NPC is not the player's.
- A dead one lies there with its bag, to be searched like any body.
- An NPC says little, in words over its head: a wary one warns before it shoots.

| `mode.rs` | Arcade | Hardcore |
|---|---|---|
| `strangers`: how many live there (1: as designed) | 1 | 0.6 |
| `raids`: bands are sent after the player | yes, from the second hour of a life | no: somebody sent after the player is not hardcore's way |
| `flesh`: health one point of a weapon's damage takes | 18 | 26 |

These are first settings for the owner to change.

## Trying them out

Console: `npc bandit veteran 3`, `npc scavenger`, `npc builder wary`, `npc list`, `npc clear`, `npc tune LEVEL NAME VALUE`, `npc watch` (what the nearest knows and wants, over its head).

The arena needs no window and no graphics card:

| `bash tools/npc-arena.sh` | Answers |
|---|---|
| `duels` | win share, hit share and time to kill for every pair of levels, by weapon, distance and ballistics |
| `bands` | how often a lone player of each level lives through a band of each size and mix |
| `royale` | last one standing, among bots of mixed levels who start with nothing in a small town and a zone that shrinks: who wins, how long, what with |
| `lives` | a scavenger alone: how long it lives, and what it dies of |

**What the arena does not say yet.** Its world is the ring of chunks round one eye, about 180 m each way. A round of battle royale 3 km across needs the world of a server (`World::for_many`) and is not covered.

## Hooking up a model

See "Hooking up a model" at the end, written with slice D.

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
