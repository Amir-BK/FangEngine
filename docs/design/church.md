# The church

Asked for by the owner on 29 December 2026: "we're definitely missing a church on the island".

One in every town, one in the larger villages (size 5 and more), none in a hamlet. (A large town gets two: `cities.md`, on its own branch.)

## What it is

The village church of Bohemia and Chernarus: a plain plastered nave with a steep roof, its gable to the street, and over the front door a square tower
with a bell, a dark sheet-metal helmet and a cross. It is the highest thing in a village and what one steers by.

Game units (33.33 are a metre). The lot is a town's; `church::spec` takes its own footprint out of it, in the middle, front edge where the house's would be.

| Part | Measure |
|---|---|
| Nave | 352 wide, 480 to 560 deep (what the lot has), one storey, walls 190 to 210 high, ridge along the depth, rise about half the width |
| Tower | 144 to 160 square, at the front in the middle, flush with the front wall or up to 20 proud of it; its walls end at about 520 |
| Belfry | the top 100 to 120 of the tower: one arched opening a side with a sill, slats partly gone, a bell on a beam |
| Helmet and cross | a waisted sheet-metal helmet of eight sides, to about 680, a cross to about 740 (22 m) |
| Choir | the last third of the nave's depth, a step up, the altar at the end; a small room for the priest (sacristy) beside it with a door of its own |

## Rules

- **Every part of it is entered.** From the front door through the tower's foot into the nave; from the nave up to the organ loft over the entrance; from the
  loft up into the belfry, where one stands beside the bell and looks out through all four openings. The way up is ladders or a stair, whichever the code has.
- **Nothing is lit and nothing rings.** Candles are burnt down, the bell hangs still, the clock (if any) has stopped.
- **It is furnished as what it was**, and as ours are now: left in a hurry (`bleak.md`). Two blocks of pews with an aisle a body and a half wide, some pushed
  aside; an altar with a cloth, a pulpit, a font, a confessional, a side altar with candle stumps, a harmonium in the loft, a hymn board; blankets
  and a camp kettle where somebody slept. Solid things: statues, crucifix and candlesticks are shapes closed from all sides, never flat plates on a wall
  (the owner's rule after the memorial).
- **One level of detail.** Built from the same sources as the rest: `shapes.rs`, the wall and roof materials of the old buildings, letters from `cyrillic.rs`,
  weathering from `upkeep.rs`.
- **It is worth a visit, not a raid.** Supplies as poor as a house's: candles are not an item, so cloth, a bottle of wine if there is such an item, a tin,
  matches or a torch, a bandage in the sacristy. Survivors hid here.
- **The churchyard.** On the lot beside and behind the nave eight to twenty old gravestones (stone, some leaning, some iron crosses), an iron gate in a low wall if the lot has
  room. They stop a walker and a car as a garden's things do.
- **Nothing that stands moves.** `civic::assign` gives the church out last, so every other kind keeps its lot.

## From afar

The nave is a distant house like any other (`farhouses.rs`: it is no narrower than its smallest box, 320). The tower is too slim for one of those boxes. It is drawn as the
landmarks are (`worldvk/src/landmarks.rs`): the chunks' own geometry, drawn exactly while its chunk is not, so nothing changes on the way there. The houses' tiles say
which steeples are near enough, as they do for the country's sites (`TreeField::sites`).

## Codes

`civic::CHURCH` = 40. Kinds of rooms `SERVICE` + 40 to 44: nave, porch, sacristy, loft, belfry. (28 and 29 are taken by the large towns' blocks.)

## As built

- **Code.** `worldlib/src/church.rs` (plan, furniture, what stands in it, collision, supplies), `church_looks.rs` (outside and inside), `churchyard.rs`; the
  hand-off is `wharf.rs`'s. Checks: `civiccheck` (the church's part and the towns' kinds), `walkcheck church`, `roomcheck` (`check-rooms.sh`, the `church` rows).
- **Lot.** A lot at least 480 deep and 400 wide, within 0.6 of the radius if one fits, on a through street if one is there. On the five check seeds every town
  and every village of size 5 and more has one, all near the middle and on a through street.
- **Measures.** Nave 352 wide, 480 to 560 deep, walls 200; tower 160 square, flush with the front; its walls end at 520, the helmet at 680, the cross at
  740. The belfry's floor is at 412.
- **The way up** is two ladders: from the nave to the organ loft (at 108 over the floor, 216 deep), and from the loft, inside the tower, to the belfry.
  The roof is cut round the tower and the church has no ceiling there.
- **From afar.** Out to `FANG_VK_HOUSE_KM` (3 km) the church is its own mesh, as every house is (`housemesh.rs`), steeple and all. Beyond that the nave is a
  distant house, and the steeple (what stands above the eaves) is a landmark, drawn exactly while neither the church's chunk nor its mesh is. It is listed
  with the houses' distant tiles (`farhouses::build_tile_and_steeples`), and drawn to about 3.5 km.
- **Cost in triangles** (one church): doors and windows about 370, the outside with the steeple and the churchyard about 2900, the inside about 3500, the
  steeple from afar about 1500.
- **Churchyard.** A low wall beside and behind the nave with a gate, about fifteen graves. It stands 516 wide: the lot rule allows lots of 400, but every
  church of the default island stands on one of 520 or more.
- **The belfry's arches.** One stands at the front and side ones; the back one, over the ladder's shaft, is looked through from across it.
- **Destruction, untested.** The church is a plaster house to the destruction code. The tower's walls are not among the walls that break, and nothing of
  burning, breaking or bringing down a church has been tried. A church that is down has no steeple from afar; one that is only damaged keeps it whole.
- **Left out.** The dead follow up a ladder as anywhere, but are not expected to
  go from the nave to the belfry, two ladders one above the other (read from the code, not tried). The belfry's ladder is climbed from the loft only.
