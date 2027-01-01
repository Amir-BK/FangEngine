# Squad

The owner's idea (30 December 2026): another way to play, "something like an RTS, or … something like Jagged Alliance", with one mission for now, taken as far as it goes without asking.
So everything below that is not in that sentence is a choice that was made for the owner and can be changed. The owner played it the next day ("actually great") and asked for a screen where each of the four is equipped.

## What it is

Four hired hands against eleven who hold the island's walled base, to bring one captive out. One sees it from above. Until somebody sees somebody everybody walks as they like; then it goes in turns, and
walking, aiming, shooting and bandaging take from the same few action points. What makes it that kind of game:

- **The four are not alike.** Brick has the grenades, Magpie the legs, Deacon the long rifle, Stitch the bandages; each has a voice (`survival`'s squad.rs, `says`).
- **A shot is a purchase.** More points make it surer; the pointer says the chance and the price before one pays.
- **The pointer is generous with foes, not with friends.** Near a foe it is on them. One's own are picked only on the figure itself or on their card, so that a click beside a comrade is a step to there.
- **Interrupts.** Points one keeps are worth something in the other side's turn: whoever has some may act when an enemy comes into sight.
- **Loss is for good.** Who dies is gone, wounds bleed until somebody binds them, rounds are counted.

## What they carry

Before they go, **I** on the briefing opens each one's bag in survival's own inventory window ([inventory.md](inventory.md)), with the truck's stores beside it; the cards at the right go from one to the next. The window knows one bag,
the player's, so whoever is being equipped lends theirs to it (`squadkit.rs`, `swap`) and gets it back. What is in the bag when they set out is what counts:

- the weapon in the hands, and the rounds for it; grenades and bandages by their number;
- what is fitted: a scope helps from about 10 m on and hinders close by, a red dot helps everywhere a little, a grip or bipod steadies a burst, a suppressor is heard 18 m far instead of 70 (`sight`, `muffled` in `survival`'s squad.rs);
- a helmet lets 12 % less of a wound through, a vest 18 %. What they wear is seen on them.

What they took along, and what they left in the truck, is there again when the mission begins anew.

## No new place, and no new people

The base, its barracks, tents, firing range and the gap in its wall are the island's own (the seed's), so the world's stamp does not change. The mission's own edits, wrecks to hide behind and rocks before the walls, and the trees
round it taken away because they hide everybody from above, are laid over the world in memory when the mode starts, and are in no file.

Everybody is one of the island's people ([npcs.md](npcs.md)) whom nobody drives but this mode (`Driver::Outside`): body, walk, weapon, blood, fall and voice are theirs, and so are glass, doors and craters.

## How a round is decided

1. The share of the target that is seen from the shooter's eye is measured in the world, with the same rays that stop bullets (`shares`, `exposed`). A friend in the line makes it nothing.
2. `chance` (`survival`'s squad.rs) turns skill, weapon, distance, aiming, crouching and that share into one number. That number is what the pointer shows.
3. The dice are thrown once, and the round is then *laid*: into what is seen of the target, or past it. It is a real round from there on, and a miss strikes what is behind.

So walls, cars and bodies in the way need no rule of their own, and the number shown is the number thrown.

## The parts

| File | What |
|---|---|
| `world/survival/src/squad.rs` | the numbers: who, prices, chances, what they say. No world |
| `world/worldlib/src/squadgrid.rs` | the ground in squares: where one can stand, how far it is, the way there |
| `world/worldlib/src/squad.rs` | who sees whom, orders, turns, interrupts, the mission |
| `world/worldlib/src/squadplan.rs` | what the others do in their turn, and the four when they play by themselves (`squad auto`) |
| `world/worldlib/src/squadview.rs` | pointer, keys, camera |
| `world/worldlib/src/squadpanel.rs` | cards and buttons: where they lie, what they cost, whether they can be had; a click on a button is its key |
| `world/worldlib/src/squadkit.rs` | what they take along: the bags, the truck's stores, what of it counts |
| `world/worldvk/src/squaddraw.rs` | marks on the ground, cards, plates, the briefing and the result |
| `world/worldvk/src/roofcut.rs` | the base's houses without what is above 1.5 m, where somebody is seen inside, or everywhere with V |

An order (`Order`) is the same thing whether it comes from the pointer, the bot or the enemy. The enemy knows what his side has seen or heard and nothing else.

## Checks and tuning

`survivalcheck squad` (in `check-survival`) asks for a way from the truck to everybody, that nobody is seen at the start, and that the bot can play the mission to an end. `GAMES=n` plays n missions and `TRACE=1` prints one.
The bot won 50 of 60, mostly with one to three of the four alive. That is a bot which neither waits in ambush nor uses the gap in the north; how hard it is for a person is not known.

`FANG_CMD="squad auto"` lets the bot play in the full game, for pictures and films.

## Left out

- **Only the ground floor.** Nobody goes up a stair; the base has nothing upstairs.
- **One mission**, no pay, no shop, no choosing the four, nothing picked up from the fallen, and no bag to look into once they are on their way.
- **No saving** in the middle, no gamepad, not online.
- **No lying down** and no facing: everybody sees all round.
