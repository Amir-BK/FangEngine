# The bunker

A command post under the mountains, one on an island that has its own roads (`Seed::civic`). It is hidden by being nothing to look at: a weathered
hut among the last trees, its back to a slope, and in its floor a trap door with a ladder under it. No road or path leads there, the map does not name it, and the
ground over it is ground like any.

## Where

`worldgen/src/bunker.rs` looks for the spot: level enough for a hut, high up, away from roads, water and the ski lodge, with a slope behind it that covers
the whole bunker (87 units, 2.6 m, at the least on the seeds looked at). The hut is the last lot of the island, so nothing else moves for it, but it is a new lot: **the world's stamp changes**,
so saves start afresh and client and server go out together. The bunker is no lot. `worldlib/src/bunker.rs` makes it from the hut's (`below`), and it opens with the hut.

`civiccheck bunker SEED` prints the place; in the game's console `tp bunker` goes there, and `tp bunker N` into it, under lamp N (1 to 9; 1 is by the ladder).

## What is in it

Two storeys of concrete, 24 by 19 m, with a passage from end to end in each and a stair between them.

| Storey | Rooms |
|---|---|
| Upper | entry (the ladder), guard, bunks, officer, infirmary, mess, wash room |
| Lower | command (the map table), radio, power, stores, armoury, pumps |

Things lie about by what a room is for. Five zombies, three of them soldiers, live there (`foe::IN_BUNKER`), also where the hills have none.

## The trap door

- It is a door like the others (`doors.rs`, cut side `HATCH`), so it is kept, shared and heard as they are. `E` works it from beside it and, unlike other doors, from its ladder.
- Shut it is floor: nothing falls, sees or shoots through it, and who climbs under it stops below it. It cannot be barred.
- Open, one walks onto the ladder from any side; nobody falls in by standing beside it.
- A zombie in the hut comes down after somebody if it is open, and one below comes up. Those out on the hill do not find their way through the hut.
- Where doors do not work (the plain game) it stands open.
- The hut's walls can be broken like any, but it never comes down (`ruins::stuff_of`): it is the only way out for whoever is below.

## A house under the ground

Everything asks the terrain how high the ground is, and here that is over one's head. Two things answer it:

- `HouseWalk::buried` and `::well`: no outer faces, no broken walls, floors with a hole and the shaft between them.
- `World::under(x, y, z)`: is this place in the bunker or its shaft? `World::in_earth` and `bare_ground` are made of it, and whoever would
  take the terrain for a floor or a hiding place asks those: the camera, bullets, sight, thrown things, what is put down.

On the hill `under` is false, so there nothing is different.

No daylight gets in: `worldvk/src/daylight.rs` eases to night as the eye goes under. Nine lamps still burn, red ones in the passages. They are the
only lamps that light rooms (`night_scene.glsl`, `nt_room_lamp`); walls do not stop their light, but none is lit through a floor.

## Checks

`survivalcheck bunker` (the hill over it, the trap door, down and up, every room reached, who lives there, hunters through the trap door), `civiccheck bunker SEED` (the place),
`roomcheck list 1 bunker` and `"bunker hut"` (the rooms), `planecheck` (the spot "bunker").
