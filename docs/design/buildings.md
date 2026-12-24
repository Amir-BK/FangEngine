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
| 24 `BARN` | beside some farmhouses along the island's roads | 1 x 200, pitched | one hall, a hay loft's edge as scenery, workbench, shelves | twine, scrap, tools |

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
3. **Flats.** The stair hall of `civic::plan`, flights one above the other as in a house of three storeys (`Flight::hung`), balconies as scenery.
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
