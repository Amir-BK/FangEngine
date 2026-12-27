# Large towns and more kinds of blocks of flats

Asked for by the owner on 27 December 2026: "I've never seen them in game, were they missing from the world gen? it would be nice to have more varieties of apartment buildings and to have 1-2 'large towns' on default sized island".

Status: a design with measurements. Built so far is only the choice of the places (`roads::with_large`); nothing calls it.

## How it is today

- An island of 10 km has 130 to 150 settlements, of which 9 to 22 are towns. All its towns together have 16 to 43 blocks of flats: one in the smallest, three in the largest. A round of several hours can miss them all.
- There is one kind: four storeys, two flats a landing, a flat roof, three colours (`worldlib/src/flats.rs`).
- The largest town has size 9: a radius of 274 m and 118 to 191 houses.

## What a large town is

Size 15, the largest that fits into the lattice of towns (`roads::town_at` has room up to 16). Measured on two islands, laid out by today's rules for streets and lots:

| | Largest town today | Large town |
|---|---|---|
| Radius | 274 m | 446 m |
| Houses | 118 to 191 | 498 to 532 |
| Making its plan, once while the world loads | 13 to 18 ms | 50 to 68 ms |
| Memory of the plan | 65 KB | 195 KB |

An island has room for one in 16 to 68 regions, and finding them takes 3 ms. It gets two, or one if there is no second place far enough from the first (7 km apart, neither within 3.5 km of the start). They take the place of whatever settlement the region had.

**Three rings.** Today a town looks the same in the middle and at the edge. A large one gets

| Ring | Share of the radius | What stands there |
|---|---|---|
| Centre | to 0.3 | town houses with shops below, close together along the streets, towers, the square, police, two diners |
| Middle | 0.3 to 0.65 | slabs and blocks of flats with yards between them, schools, playgrounds, shops |
| Edge | beyond | the houses of today, petrol stations on the roads out |

Of some 500 lots about 90 are blocks and town houses, 25 are shops and public buildings (two schools, two fire stations, three petrol stations), the rest houses. In the centre the gaps between lots go from 60..140 to 0..30 units, so that there are street fronts.

**What it is for.** The richest place of the island and the most dangerous: twice the zombies outside per hectare in the centre, more of them soldiers and police, and good things in the towers' upper floors. Arcade's crates and hordes stay as they are.

## Kinds of blocks

Every one can be entered, and every room makes sense. All are built from `flats.rs`'s flat (living room with kitchen corner, bedroom, bathroom), which gets a second form with two bedrooms.

| Kind | Storeys | Lot | What is special |
|---|---|---|---|
| Block of today | 3 to 5 | 520..800 x 360..620 | three to five storeys instead of always four; loggias or balconies; a flat or a low hipped roof; six colours |
| Town house | 3 or 4 | 400..560 x 400..560 | brick or render, a pitched roof; a shop or a workshop below with a door of its own, the stairwell's door beside it; one large flat a storey |
| Gallery block | 3 or 4 | 700..1000 x 380..460 | one stair at the end, and open galleries along the back to four flats a storey: one can be seen, shot at and cornered there |
| Long slab | 4 or 5 | 1100..1500 x 380..440 | two or three entrances that are not joined inside, except over the roof |
| Tower | 7 | 520..620 x 520..620 | four small flats a landing, a dead lift, a stair; the roof is the best view of the town. Only in large towns, two to four |

Ordinary towns get more too: 2 blocks at size 7, 4 at 8 and 6 at 9, of the first three kinds.

## What has to be watched

- **Cost.** The largest building inside may have 50 000 triangles (`buildings.md`). A tower would have about 80 000: only the storeys within two of the eye are furnished, and the rest of it is walls. A street of the centre has three times the triangles of today's: measure with `count.sh` and `after-merge.sh --time` before the rings are settled.
- **The world changes for every seed.** Saved bases, edit files, tapes and default pictures belong to the old world. The new towns are a property of the seed (`Seed::large`) that only new worlds have; a kept world goes on without them. Client and server are deployed together.
- **What counts by size or class today:** the reach of a town for airfields (`airfield.rs`: 12 000 and 14 400 units are too small), `civic::blocks_of_flats`, `organic::MAX_LOTS` (1400 is enough), `worldmap.rs`, `signs.rs`, `townname.rs` (a large town has a name that sounds like one).
- **Destruction.** A block of flats is rendered masonry or brick; it comes down by the one rule (`collapse.rs`), and one of seven storeys leaves a heap that is higher than `ruins.rs` makes today. The tower is concrete: it only loses windows and pieces of wall.
- **Fire** may climb a slab; at most three houses burn at once.

## Slices

1. The large towns with their rings, from today's buildings. Pictures from the air, of a street in the centre, of the map. Then the owner decides whether to go on.
2. The block's variations and the town house.
3. Gallery block and long slab.
4. The tower.
