# Ladders, and roofs to stand on

Ladders that are climbed on foot, by everybody who walks: in the plain game, in survival and online. They lead to the flat roofs of public buildings
and to a barn's hay loft. Until now a roof was only a lid: nothing stood on it, and nobody walks off an edge by mistake in this game, so a roof one can stand on needs an edge that holds.

## Climbing

- **No key.** Whoever walks forward into a ladder climbs it. Forward goes up, back goes down, the sprint key goes faster, and with nothing pressed one hangs there.
  At the top one goes over the edge by oneself and stands on the roof. From the roof one walks out at the ladder and is on it, and as long as that key stays
  down it goes on down, whichever way the camera looks by then. So it works alike with keys, a pad and online, where a client only says what is pressed.
- **The way** is a line: up the wall to the height of the parapet (`crest`), then inwards over it (`over`). Where on it a climber is follows from
  the place alone, so `Feet` carries two bits more and nothing else: `CLIMBS`, and `HEADS_DOWN` for the key that brought him over the edge.
- **Hands are busy** as in the water: no blows, shots, reloading or aiming, no doors, windows or cupboards. A bite does what it does elsewhere; nobody is thrown off. Nothing below is boarded from a ladder or a roof. What is dropped on a ladder falls to its foot; on a roof it lies where it was dropped.
- **The dead let go** and lie at the foot.
- **Building** (Voxel Build Mode, `survival.md`): whoever takes hold stops building; no block is put in a ladder's way, at its foot, on it or where one steps onto
  the roof; and who falls off a pile beside a ladder falls past it.
- **The camera** is kept from getting between the climber and the wall; within a right angle to either side one looks where one likes.
- **No clip.** There is none for climbing in the library, so hands and feet are put on rails and rungs by the arms' and legs' own
  reach (`survive_held.rs`), from the height alone: they never slide, up, down or standing still.

## Where they are

`worldlib/src/ladders.rs` says from a building's `HouseSpec` alone where its ladder is, so the closed house, the open one, the server and the checks agree.

| Building | From, to |
|---|---|
| Block of flats, shop, diner, school, police and fire station | the back wall, else a side, clear of every door and window; to the roof |
| Barn | in the hall, to the hay loft |

- Only kinds with a `civic` code, so without `Seed::civic` nothing changes.
- A roof has a deck and an edge. The edge stops a walker at the parapet's inside, however low that is drawn. Where there was no parapet there is now a rail.
- A petrol station, power station and the outposts have none: their roofs are full of things.

## What must not change

- **Old tapes.** With no ladder in reach a step is the step it was, to the last bit.
- **The world's stamp.** Saves are compared by it (`walker.rs`), and those on staging hold doors and bags. So decks, edges and ladders are lists of
  their own beside `floors` and `solid`, which the stamp reads, and go into the other half of the handshake (`walker::rules`). A client without ladders is refused; a save is not.

## Zombies

A roof that nobody can get to is a place to shoot from for ever. So zombies climb after somebody they hunt (`survive_foes.rs`, `Zombie::rung`): round the
building to the foot, up, and across the roof; and down again when he has left. Brutes do not.

- Several climb one behind the other, 64 apart, and nobody sets out against one that comes the other way.
- One on a ladder grabs at the legs of a climber who hangs just over it, so hanging there is no refuge; otherwise it neither bites nor pushes.
- It holds on when it is hit, and falls to the foot when it dies.
- One that has lost its quarry gives up as it does anywhere. Those who only heard a noise do not climb.

## Checks

`walkcheck ladders` (up, over, round the roof, down; the way to the foot of every ladder in eight towns), `survivalcheck ladders loft` (the dead, and building by a ladder), `stepcheck`
(the server's step and a client's, on every kind), `tools/check-together.sh` (one climbs through the server, another looks on). `walkcheck ladders views` prints camera positions; the pictures need `FANG_CIVIC=1 FANG_ISLAND=1`.
