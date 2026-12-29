# Onslaught

What the owner asked for (2026-12-29): a standard survivor-like. One gun that gets better, cards to pick from at each level, things thrown besides it, a real
gun in the hands with its shots from the muzzle, zombies that break houses down, and a world that breaks as in every other mode.

## How it is built

Two things that were there already, one on top of the other:

- **Survival** (`mode::ONSLAUGHT`, without zombies, residents, loot or hunger to look after) has the body, the gun in the hands, muzzle flash, tracers, grenades,
  bottles, fire, breaking walls, trees, cars, falling houses and their sounds. So whatever breaks in survival breaks here, and what is added there comes here too.
- **The horde** is the cheap crowd of `worldlib/src/onslaught.rs` (`hosted`), up to 1,000 at once. Survival's own zombies think too much for that many.

| File | What it holds |
|---|---|
| `world/survival/src/rush.rs` | The numbers: how many come when, waves, guns, cards, what a blow does to a wall. Nothing about the world. |
| `world/worldlib/src/rush.rs` | A run: start, keys, blasts and fires against the horde, bites, throws, waves, restart. |
| `world/worldlib/src/survive_rush.rs` | The player's rounds against the horde and the world, and the horde's blows on the world. |
| `world/worldvk/src/rushdraw.rs` | The screen. |

The horde touches the world only through survival's `harm`, so there is one way for things to break. The world's hand-made changes are kept at the start and put
back for each run; nothing of a run is saved.

## A run

- It begins in one of the four towns nearest to the start, in turn, with a pistol. Fifteen minutes is "held out"; after that it goes on until death.
- The gun aims and fires by itself at the nearest one in sight. With the left button it fires where the player looks: at a wall, a car, a petrol pump.
- Every kill counts towards the next level (a brute 8, the others 1). A level gives a little health and three cards; the world stands still until one is taken
  with 1 to 3. R deals others, twice a run.
- Cards: the next gun (submachine gun from level 3, shotgun 6, AK-47 10, M1 Garand 14, service rifle 19), damage, rate of fire, piercing, magazine and reload,
  speed, health, healing, armour, faster levels, and what is thrown. A better gun is offered at every second level at least, and something to throw with the first cards.
- Grenades, fire bottles and the air strike go off by themselves where the horde is thickest, never close to the player.
- A wave comes every 90 seconds from one side, with brutes.

## The horde and the houses

Who gets no farther for 0.7 s beats on what is in the way, once a second, until it gives. Trees, rocks and lamp posts are walked round. A brute hits about eight times as
hard as a walker. Blows go through the walls' own strength, so a house comes down when enough of it is gone, and buries who is inside.
At most 8 blows are looked into in one step.

## Measured

Headless, `rustc` build, 2026-12-29: a player that runs in bends and takes the first card every time dies after 3 to 10 minutes (six runs), at level 10 to 32 with 300 to 4,400 kills;
up to 8 houses are down by then. A whole run changes the world in about 100 places of 4,000.
`survivalcheck rush` plays two minutes of it (8 s).

## The plain crowd

`O` without survival (the sandbox, `world`, `FANG_HORDE=n`, `onslaught plain` in the console) is still the old instancing test with its own rules. Pictures and measurements rest on it.
