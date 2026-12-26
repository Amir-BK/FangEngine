# More kinds of buildings

Shops, places to eat, petrol stations, blocks of flats and farms with barns, all of them walked into like the houses (`houses.md`), with
supplies that fit. Ceilings came first and are done: `houses.md`, "How high a storey is".

## What a kind is

A kind is a `civic` code on an ordinary lot, as the police station is. There is no second system: `Seed::civic` turns the kinds on (survival does), and
without it nothing changes. Each has a plan (`HousePlan`), furniture, a shell (near, closed and from afar), a sign and a row of supplies.

| Code (`worldgen::civic`) | Where | Storeys x height | Inside | Supplies |
|---|---|---|---|---|
| 20 `SHOP` | towns, by the centre; villages one | 1 x 130 | sales floor with rows of shelves and a till, store room and office behind | food, drink, soap, batteries, tape |
| 21 `DINER` | towns, by the centre, on a street of its own if there is one | 1 x 120 | dining room with tables, a counter, kitchen, lavatory | food, drink, a knife |
| 22 `FUEL` | towns and larger villages, a `through` lot away from the centre | 1 x 120 | kiosk with a till and shelves, store room; outside a canopy over two pumps | tape, scrap, batteries, snacks, water |
| 23 `FLATS` | towns only, one to three by size | 4 x 100 | a stair in the middle, two flats a landing: living room with kitchen, bedroom, bathroom | what a house's rooms have |
| 24 `BARN` | beside some farmhouses along the island's roads | 1 x 200, pitched | one hall, a hay loft with a ladder, workbench, shelves | twine, scrap, tools |

Signs are in Cyrillic like the rest: ПРОДУКТЫ, КАФЕ, АЗС. `civic.rs` `sign` has Д, Е, У, Ф, Ы since slice 1 and still lacks Г.

## Rules

- **Nothing that stands moves.** `civic::assign` gives out its kinds in order, so the new ones come after `PLAYGROUND`. A town's station and school keep
  their lots, and a lot that gets no kind keeps its house as it was.
- **Predicates, not comparisons.** The code asks `civic >= NUCLEAR` (part of an outpost), `civic >= sites::CONTROL` (drawn by `sites.rs`) and
  `civic == 0` (the house planner made it). Codes from 20 up answer all three wrongly. Each becomes one named function, in a commit that changes nothing,
  before the first kind. `sites::STORE` is the airfield's store hut and has nothing to do with `SHOP`.
- **Height** comes from `sites::storey(civic)`. No other place may name one.
- **From afar** a record holds walls of 128, 228 or 328 (a house) or 100, 190 or 280 (a section, always flat). A building of another height is two records
  that overlap, the upper one ending at the real top, the lower one flat. No new bits in the record.
- **Every building can be entered, on every storey.** No dummy doors.
- **Furniture** uses the kinds there are (`BOOKSHELF` as a shop's shelf, `COUNTER` as the till). A new kind of piece is a slice of its own.
- **Cost.** The largest house of three storeys has 35 000 triangles inside, and the frame that makes it takes 4.7 ms. A block of flats may have 50 000 and 6 ms
  (`walkcheck time`). If it is over, the landings and bathrooms lose furniture first.
- **Zombies** live in shops, diners and flats as in houses, and the number for a block of flats goes by its footprint, not its storeys, until balance is looked at
  (`tools/survival-balance.sh`).

## Slices

One after another: they meet in `civic.rs`, `town.rs`, `farhouses.rs` and `survive_loot.rs`. Each ends with its row in `civiccheck` (found on the first seed, front door,
all rooms reached, supplies), `walkcheck` and `farhousecheck` passing, pictures of the outside, the inside and from afar, and this file saying what was built.

1. **Ground work, shop and diner.** The predicates; two-record buildings from afar; a new module `worldlib/src/premises.rs` for plans, furniture and shells.
2. **Petrol station.** The canopy and pumps are props of the forecourt with collision; cars can drive under (clear height 130).
3. **Flats.** The stair hall of `civic::plan`, flights that turn about at a landing ([stairs.md](stairs.md)), balconies as scenery.
4. **Farms.** A barn as a second lot of a `FARM` house (`isleroads.rs`, `farms`), a yard between them, a fenced field. Farms exist on islands with roads only.

## What was built

### Slice 1: shop and diner

`world/worldlib/src/premises.rs` has their plans, furniture, shells and colours; `civic.rs` hands them on to it. `civiccheck` finds them in grid and organic
towns and lays both out on 42 lot sizes from 512 by 320 to 800 by 620; `walkcheck` walks into one of each in both kinds of town; `farhousecheck` has a pass with
the public buildings on.

- **Lots.** A town has two shops and one diner, a village one shop, a hamlet none. All three take the lots nearest the centre, a `through` street counting
  as 0.3 of the town's radius. The diner does not look for a street of its own.
- **Shell.** One storey (shop 130, diner 120), flat roof with a parapet, a band over the windows with the sign, a striped awning, wide windows to the street,
  a back door into the store room or the kitchen. The walls take one of four colours of their own, by the lot's wall colour number.
- **Inside.** A shop: the sales floor with shelves along both ends and up to three rows of back-to-back shelves a side (none on a narrow lot), the till by the
  door, the store room with shelves and a fridge, the office. A diner: the counter across from the door with two stools, sets of a table and two chairs, the
  kitchen, the lavatory. A lot under 360 deep has no stools and no plants.
- **Supplies** are rolled apart from a house's: 3 to 6 things in a shop, 2 to 4 in a diner, one a piece of furniture.
- **From afar** a flat record with walls of 128 and on it the real one, its foot raised by 30 (shop) or 20 (diner).

As in the other public buildings, the editor's moves inside do not see the inner walls.

### Slice 2: petrol station

Its plan, furniture, kiosk and forecourt are in `premises.rs`, its paving in `townprops.rs`, and `forecourt_collision` puts what stops into the chunk.

- **Lots.** A town has one, a village of size 6 and more one, a hamlet none. The lot is at least 480 deep and 0.6 of the town's radius from its centre,
  on a `through` street if there is one; with no such lot, no station. `assign` hands it out after every other entry (`civic::ORDER`), so nothing that stands moves.
- **The lot.** The kiosk keeps the back edge of the house's footprint and is small (340 to 420 wide, 200 to 240 deep, by the lot's size). The front of the
  footprint and the setback are the forecourt. Lots and pads are as they were.
- **Kiosk.** One storey of 120, flat roof, a blue fascia with АЗС. A sales room with the till facing the door and shelves at both ends, a store room behind with a
  table, a fridge and a back door. 2 to 4 things: tape, scrap, batteries, snacks, water.
- **Forecourt**, in units ahead of the kiosk's front: a canopy from 50 to 290, as wide as the kiosk and 40 more, clear for 140, top at 160; two steel posts
  and two pumps (red and yellow, boxy, with a hose) on an island at 170; a price board on its own pole at 315, beside the canopy. The paving is as wide as the
  canopy and runs from the kiosk to the street. A car drives in from the street, along the street side of the island and out; the gap between the island and
  the kiosk is free too.
- **Collision.** Posts, pumps, board and pole are boxes of a new kind, `KIND_STAND`: walkers, cars and shots stop at them, and no bush grows into them.
  The canopy is a `rooftop` box: walkers and cars go under it; the camera, aircraft and shots do not go through it, and there is
  nothing under it (the line-of-sight test takes no 40 of slack below a `rooftop` box, as it does below a building). A car now ignores any `rooftop` obstacle (the others
  are masts and chimneys over walls it cannot pass anyway). No car is parked in the station's approach.
- **From afar** the stand-in is kiosk and canopy as one box (as wide as the canopy, from the kiosk's back to the canopy's front, top at 160), two records like a
  shop's. So beyond the chunks the space under the canopy looks solid. The map shows the kiosk alone.
- **Editor.** A click on the canopy is a click on the station. Removing it takes the kiosk, canopy, posts, pumps and board; the paving stays,
  as before every public building.

Where it differs from the plan above: the clear height is 140 (the plan asked for 130 at least), and the price board stands by the canopy, not at the
pavement's edge (at the first grid station 166 units behind it). The towns' paving, as before every public building, is drawn in near chunks only; a far
chunk has one slab for it from the kiosk to the board, and the strip from there to the street appears as the camera comes near. The canopy's ceiling is
lit as a room's is, since lit by the sky a face that looks down takes the ground's colour.

Checks: `civiccheck` (found on the first seed in grid and organic towns, 42 lot sizes, supplies; over four seeds, how many of each new kind every
village, hamlet and town has, that no older kind's lot moved, and that every station's forecourt is clear and paved), `walkcheck` (in, both rooms,
across under the canopy, shots and a zombie there), `carcheck` (under the canopy and out again, and into a pump), `farhousecheck` (the union of the two
boxes, for this kind only), `editcheck` (removed by its canopy).

### Slice 3: blocks of flats

`world/worldlib/src/flats.rs` has the plan, what of it is furnished, the shell and what of the shell stops; `civic.rs` hands them on to it.

- **Lots.** Only towns: one block at size 7, two at 8, three at 9 and more (`civic::blocks_of_flats`). A block wants a lot 600 by 440 or larger, about 0.55
  of the town's radius from its centre, 2 cells or more from the other blocks. `assign` hands them out after every other entry, so nothing that stood moves.
- **Building.** Four storeys of 100, a flat roof in the lot's roof colour (the stand-in has one of those), walls in one of three colours. Panel joints, the
  stair's bay standing a little proud over the front door, a roof over the door, a blue plate with a number, balconies on the upper storeys of the
  living rooms, a roof hut and aerials. The closed block takes its doors and windows from the open one's plan.
- **Inside.** A stair hall in the middle with a front and a back door, flights that turn about at a landing between the storeys ([stairs.md](stairs.md)), a stair window at the back of
  each upper storey. On every storey two flats, left and right: the living room with its kitchen corner at the front, behind it the bedroom and the bathroom.
  The bedroom's door is off the living room and the bathroom's off the bedroom. In half the flats, by a hash, the kitchen and the bathroom are at the end of
  the house, else beside the stair. The plan is in whole cells of about 14, so worldgen's furnishing takes it.
- **Furniture** is worldgen's, less: rugs, pictures, plants, mirrors and lamps; the dining table of the living room; a kitchen's table and chairs unless a body
  gets past them (about one flat in five has them); what stands in the way between the bedroom's door and the front room; and what holds things but has no room
  before it (a nightstand between a bed and a wall).
- **Supplies.** Half of the flats have been cleared out (`flats::EMPTY_SHARE` 50), with nothing in any room. A block holds 25.2
  things on the average where a house of three storeys holds 15.8 (1.6 times).
- **Zombies** live in a block as in a house (by the lot, not the storeys), and on any of its storeys. An organic lot is drawn by the chunk of its
  middle, often the next one to its lot's own; `survive_foes::drawn_in` finds that chunk from the building's box, for every building. (Until
  2026-12-24 residents looked in the lot's own chunk only, so those of a house that lay so stayed outside.)
- **Night.** The windows light by flat and by storey; the stair hall on its own.
- **From afar** a flat record with walls of 328 and on it the real one. No balconies or bay there.
- **Collision.** Balconies, the roof over the door and the roof hut are `rooftop` boxes: walkers and cars go under, the camera, aircraft and shots do not go through.
- **Cost.** 35 000 and 39 000 triangles inside in the first grid and organic towns, 42 400 at most over 24 blocks; the frame that makes the chunk takes
  2.6 to 3.5 ms (`walkcheck time`).

Where it differs from the plan above: the flat has no hall of its own: its door opens into the living room. Balconies are scenery and have no
door. A kitchen corner at the end of the house has no window of its own (it is open to the living room, which has two). In narrow bedrooms there is
no nightstand. The editor's placed houses keep 1 to 3 storeys, and as in the other public
buildings its moves inside do not see the inner walls.

Checks: `civiccheck` (found on the first seed in grid and organic towns, 108 lots of many sizes and forms laid out on all four storeys with every room
reached and nothing that holds things out of reach, supplies against houses'; over four seeds, only towns have blocks, one to three, on lots no other kind
had), `walkcheck` (in, up all three flights, all 36 rooms, down and out, in grid and organic towns), `survivalcheck` (a hunter climbs to somebody on the top
storey and comes down from it; those who live in twelve blocks are indoors, on a floor, in no wall, on more storeys than one), `farhousecheck` (two
stand-ins, same eaves and colour). `walkcheck` also walks along a block's front under the balconies, which stop a shot.

### Slice 4: farms

`world/worldlib/src/barn.rs` has the barn's plan, furniture, door, inside and shell; `civic.rs` hands them on to it. `worldgen/src/isleroads.rs` (`barns`)
says where barns stand. The farmhouse is the house along the road that stood there before.

- **Lots.** A barn is a lot of its own (`civic::BARN`, `tx == FARM`), after all houses in the list, so no house's number changes, and only with
  `Seed::civic`: without it there is no pad, no tree is cleared and the map shows nothing. Beside its house, else up to 540 farther back, on either side,
  with a farmhouse's tests of land, slope, water, towns, airfields, sites, roads and lots. It faces the road as the house does, and the way from its door
  to the road passes every lot. Its level is its own ground's, held within 24 of the house's; a place where that leaves the pad more than 10 over or under
  its own ground is not taken, for no bank to stand round the barn. The ground between the two doors rises at most 8 in 20. On six seeds 695 of 1064
  farmhouses have one (65 %; 61 to 69 by seed). No farmhouse and no road sign moves for them.
- **Building.** 420 to 560 wide and 340 to 460 deep, one storey of 200, a pitched roof with the gables to front and back, timber boards in one of two
  dark reds or two weathered browns, a shut hay door in the front gable.
- **Door.** A double door 110 wide and 130 high whose two leaves slide apart along the outside of the wall, worked by E as one door, as a hangar's is;
  zombies beat it down. An ordinary door in the back. Where doors do not work it stands open.
- **Inside.** One hall open to the roof: no ceiling, tie beams with king posts. Over the back a hay loft's edge (136 above the floor) with bales on it, on
  two posts, with a ladder up to it ([ladders.md](ladders.md)). A stack of bales in each back corner and the posts stop walkers. A workbench, two sets of shelves and a
  locker. 2 to 4 things: twine, scrap, tape, cloth, now and then a hatchet.
- **Yard.** Gravel from the road to the door, before the barn and across to the house's door; the house's fence on that side is left out. On the side away
  from the house, where the ground allows (about 19 barns in 20), a field 340 wide with a rail fence, a gap of 140 towards the road, and six rows of one of
  three crops. About 1100 triangles a farm near and 400 far (the gravel and the rows as flat colour, no plants and no fence).
- **Zombies.** None live in a barn. A hunter follows somebody in and out.
- **From afar** two records, as for a shop: a flat one 128 high and on it the pitched one, whose eaves end at the barn's own (walls 218). No big
  door there.

Where it differs from the plan above and from what was asked: 83 farmhouses in 100 are picked for a barn rather than two in three, since about one in
five of those has no room. Behind a few barns (34 of 695) the ground beyond the pad's bank still rises more than 9 in 20, about as often as behind
a farmhouse. The barn's pad is not centred on it: it reaches over the field, for none of it to lie under the farmhouse. `roadcheck`'s
"houses along the roads" now counts barns too.

Checks: `civiccheck` (42 lot sizes; on six seeds' islands every barn level, dry, off roads, water and lots, the ground under its farmhouse unchanged, the
yard between the doors walkable, its door to be walked to from a road, farmhouses and signs as before; two barns a seed built, with their doors and
supplies; the yards of four barns a seed the same from a neighbouring chunk), `walkcheck` (from the yard in, round the hall, the walls and bales hold, out at the back), `survivalcheck` (its door from both sides and from
afar, a hunter in by the open and the shut door and out again), `farhousecheck` (the barns of a farm on the island).
