# Bleak houses: the look of buildings, rooms and things

Asked for by the owner on 2026-12-27: redesign houses and buildings in general, nearer ARMA 2 / DayZ and less like a cartoon; rooms more
convincing and bleak; in time every item redrawn, inside the performance budget; a little more clutter. References and an aesthetic first, no merge.

The owner then chose to try it on one house, and named the control tower and the barracks as the worst buildings of all.

State: built on the branch `bleak-houses` ("As built" below), with pictures for the owner; not merged, not play-tested. All of it belongs to the richer look (`pal.rich`): without
that every frame is byte for byte what it was. **It is only the picture.** Walls, openings, heights, plans, loot, doors and the server's rules are the same, so
an old client and a new one can play together.

## References

Linked, never copied into the repository: the pictures are other people's.

| Where | What it shows | What we take from it |
|---|---|---|
| [Bohemia's first DayZ interiors, PC Gamer 2012](https://www.pcgamer.com/dayz-building-interior-screenshots/) | Chernarus rooms: grey plank floors, dim olive patterned wallpaper torn at the top, stained mustard ceilings, a checked tablecloth | Four to eight pieces in a room and much bare floor. Walls far darker than the windows. One strong colour in a room, everything else dull |
| [It's Winter](https://store.steampowered.com/app/1003360/) | a panel block, its stairs and a kitchen, low-poly with coarse blocky patterns | The proof that our kind of geometry can be bleak: two-tone walls, few colours and light that falls off do it, not detail |
| [School in Kopachi, Commons](https://commons.wikimedia.org/wiki/File:Abandoned_school_in_Kopachi_village_%2811383715465%29.jpg) | olive oil paint to chest height, whitewash above, windows of six panes with a small vent pane, a pipe under the ceiling, iron beds, laths where the ceiling fell | The room to aim for in public buildings |
| [Interiors in Pripyat](https://commons.wikimedia.org/wiki/Category:Building_interiors_in_Pripyat) and [in the Zone](https://commons.wikimedia.org/wiki/Category:Building_interiors_in_the_Chernobyl_Exclusion_Zone), Commons | peeling paint, floors under paper and plaster, overturned furniture | What litter is made of and where it gathers. Further gone than ours should be: our houses were left lately |
| [House 206 in Dvorce, Commons](https://commons.wikimedia.org/wiki/File:Dvorce,_d%C5%AFm_%C4%8D.p._206.jpg) | ochre plaster off in patches down to the brick, a string course, small deep windows, a red-brown sheet roof with thin eaves, brick chimneys | The town house |
| [Farmhouse in Budišovice, Commons](https://commons.wikimedia.org/wiki/File:Budi%C5%A1ovice,_Na_Pov%C4%9Bt%C5%99%C3%A1ku,_opu%C5%A1t%C4%9Bn%C3%BD_d%C5%AFm_01.jpg) | grey-cream render, a red foot, a slate-hung gable, a plain steep roof, thin window frames | The village house |
| [Abandoned houses in the Czech Republic](https://commons.wikimedia.org/wiki/Category:Abandoned_houses_in_the_Czech_Republic) and [Povrly](https://commons.wikimedia.org/wiki/Category:Povrly), Commons | more of both; the country round Povrly is reported to be the model of Chernarus | Proportions |
| [Control tower of DayZ](https://dayz.gamepedia.com/File:Land_Mil_ATC_Big_1b.png), DayZ wiki, and [the airstrip at Krasnostav](https://armedassault.fandom.com/wiki/Krasnostav_airstrip) | a low concrete block with a glazed cab, red and white bands worn off, rails and masts on the roof | The bands as what is left of them, the deck with its rail, grey render |
| Milovice, a Soviet garrison in Bohemia left in 1991: [pictures](https://www.derelictplaces.co.uk/threads/ghost-town-milovice-cz.21563/), [Vice](https://www.vice.com/en/article/the-soviet-ghost-town-in-the-czech-republic), [its airfield](https://www.rferl.org/a/czechia-air-base-milovice-soviet-withdrawal-aeroclub/33363699.html) | brick and render barracks, low sheet roofs, oil paint and iron beds, words on the walls | The barracks |
| [A common Soviet flat](https://www.gw2ru.com/articles/1737-soviet-apartment-photos) and [ten things in every one](https://www.gw2ru.com/history/1588-items-soviet-apartment) | wall unit, round-shouldered ZIL fridge, book table, three-part mirror, carpet on the wall, faceted glass, iron pan, tear-off calendar, padded door | The furniture and the items |

## What made ours a cartoon

Seen in the pictures of the unchanged game (`tools/room-sheet.sh`):

- Outside: salmon and near-white walls, clean everywhere; a thick white band round flat roofs; fat white frames with one bar standing out from the wall.
- Inside: whole walls in teal, navy or yellow; white frames that seem to glow; a navy three-piece suite, floor lamps, a kitchen island, potted
  plants, the same picture of mountains and a sun in every room.
- The light: with the power out every surface of a room gets the same dim light (`lk_room`, `fangvk/shaders/night.glsl`), so nothing shows
  that it comes from the window, and shapes sink into one another.

## Rules

1. Light first. The window is the brightest thing in the room, the wall opposite is lit, the window's own wall and the corners are dark.
2. Nothing pure: no white, no black, no full colour. One accent in a room (a cloth, an armchair, a rug), and it is worn too.
3. Walls have two parts: paint to chest height and whitewash above in halls, kitchens and public buildings; dull patterned paper in living rooms and bedrooms.
4. Wear has a reason: damp at the foot, stains under sills and at eaves, plaster off at corners and low down, dirt along the walls, a clean path in the middle.
5. Left in a hurry, not a hundred years ago: a chair on its side, a drawer out, papers; no jungle, no collapse. (Destruction is another branch.)
6. Thin and deep: window frames set back in the wall, thin bars, a sill; thin eaves with a gutter. No boxes standing out.
7. Planar and slightly angular like the new figures; patterns come from the shader, coarse enough to belong to flat faces.
8. A room must still make sense: no window blocked, everything in reach, and no window low over what one stands on, be it a floor, a gallery or a stair (`tools/check-rooms.sh`).

## As built

### Light in a room

`world/worldlib/src/roomlight.rs` tells the shader the rooms of the two nearest houses, storey by storey, and every opening of each room: windows, doors as far as they stand open, holes,
stairs, less what is nailed over them. For each pixel `fangvk/shaders/roomlight.glsl` works out what comes straight in at the openings of its own room, so nothing leaks through a
wall. What the walls throw back is one number for a room, from the windows' share of its surface and the rooms one can see into.

- The window's own wall and the corners are dark and the wall opposite is lit. A shut door or a boarded window darkens the room behind it.
- With the power out a room without a window is nearly black by day; with it, lamps light it as before.
- From the street a room by day is 30 % as light as from inside, as for an eye used to the daylight; it changes over the last 5 m to the house.
- Beyond 54 m, and for the third house and those after it, a room keeps the even light it had (`lk_room`, `night.glsl`), with a soft change between.

### Walls, floors, ceilings

`roompaint.rs` says which room gets what, by the house's place alone; `rooms.glsl` draws it. No triangle more than before.

| | |
|---|---|
| Walls | patterned paper (stripes, sprigs, damask, rings) in strips that come off from the seams; oil paint to breast height, flaked down to an older coat; tiles, some cracked or gone; whitewash. Each with a skirting board, damp from the floor, stains and cracks |
| Floors | painted boards walked bare, parquet with blocks missing, printed linoleum, small fired tiles; dirt, and sheets of paper left lying |
| Ceilings | whitewash; under the roof in some rooms rain has come through, down to the laths |
| Which | living rooms and bedrooms mostly paper, kitchens oil paint or tiles, bathrooms tiles, halls and all public buildings oil paint in one colour a house |

### Outside

Render comes off in pieces down to the brick, more of it near the ground; siding loses its paint board by board; brick is dull with soot and salt; sheet iron rusts from its edges; rain draws streaks, damp climbs from
the ground, roofs have moss and slipped tiles (`rm_outside`, `rm_roof`). Windows sit back in the wall with thin old frames and a sill, some panes are splintered or gone. Gutters, downpipes
and aerials (`town.rs`), lintels and floor courses of concrete on brick houses (`walls.rs`). `farhouses.rs` has the same colours for the distance.

### Tower and barracks

`oldbase.rs`, picture only.

- **Control tower**: grey render with what is left of a red and white band under the cab, so that the field can still be found from the air; strips of glass bricks up the stairs, which now light them; piers and a
  row of windows round the cab, a deck with a rail over it, a plant room of sheet iron, masts, the airfield's letters. In the cab a ceiling at 3.2 m (it was 5.8), dials, radiators, dead tubes.
- **Barracks**: cement render on brick, a plinth and pilasters, a low roof of corrugated sheets with vents, a slab over the door, a plate with the word БАЗА, a fire point, pipes.
- What the picture has and the rules do not: the tower's roof is still a flat 208 wide at the old height (who lands there stands in the air over the deck), its cab windows are as tall as before for a bullet, and on the
  barracks the ridge covers the feet of somebody on the roof by up to half a metre.

### Public buildings

Outside: `oldcivic.rs` has the state's (police, school, fire station, power stations, laboratory, prison, lookout), `oldtrade.rs` shop, cafe and petrol station and what others share with them (letters that hang
crooked or are gone, awnings, posters, bricked-up windows, gutters); port, barn, lodge and the airfield's sheds have theirs in their own modules. Inside, `roomuse.rs` tells the furniture what its building is for: school desks
in classrooms, steel lockers for wardrobes, goods, spares or binders on shelves instead of books, oilcloth only in homes and the cafe. Sheds have bare boards and a concrete floor.

### How weathered

Asked for by the owner on 2026-12-27, also for scenarios that are less of an apocalypse. A building is drawn as it was built, and `upkeep.rs` lays the years on it by a level of its own:

| Level | |
|---|---|
| `KEPT` | in good order: paint, plaster and roof whole, every letter in its place, panes in the windows, nothing lying about |
| `WORN` | lived in and in need of paint: streaks, a little plaster off, most panes whole |
| `LEFT` | nobody there for years: the look described above, and what the game has |

A world has one number, `World::set_decay`, from 0 (all `KEPT`) over 50 (all `WORN`) to 100 (all `LEFT`, as without it). Between those each building draws its level by its place, so a street has some of each, and a higher
number never makes one of them better. The owner's choice, 27 December 2026: the mode
or the scenario says it. A mode has `decay` (`mode.rs`; Battle Royale 60, as its people left not long ago, the others 100), a scene file a line `weathering N` ([scenes.md](scenes.md)), which goes before the mode's; `FANG_DECAY=0` to `100` goes before both.
No single building can be given a level by name, and an online server's mode does not reach the picture (both modes that a server has say 100).

- `upkeep::own` gives the palette of one building with its level, `upkeep::mark` tells the shader: the highest bit of a triangle's material and the lowest two of its red. A building that is `LEFT` has no mark, so it is drawn as ever (at most 5 of 255 apart, on 84 of 576,000 pixels, in dark panes: rounding).
- In `rooms.glsl` the wear goes by `rm_kept`: it moves the thresholds that were there, no pattern more. What is drawn asks `upkeep::left(pal)`: anything new that is damage does so too.
- It is the state of a building and not its style: a kept one still has the dull colours of its time. Furniture is the same old furniture; items, cars, fences and streets do not know of it.
- Only the picture: one climbs and shoots through a whole pane as through an empty frame.

### Furniture

`oldfurniture.rs`: 25 of the 27 kinds have new shapes, in the same boxes, with the same drawers and shelves, so loot lies where it lay. One of each kind costs 1,926 triangles,
2,086 before (`furnishview count`).

| Kinds | Now |
|---|---|
| sofa, armchair, chair, coffee table, table | a divan in worn cloth, open wooden arms, a kitchen table under oilcloth |
| bed, nightstand | an iron bedstead, ticking with stains, a grey blanket |
| wardrobe, dresser, bookshelf, desk, shoe cabinet | dark veneer, some doors ajar, half-empty shelves |
| fridge, stove, bath, basin, toilet | round shoulders, chipped and yellowed enamel, rust under the taps |
| TV, pictures, mirror, rug, plant, lamps, coat stand | a tube set, a tear-off calendar and a few quiet pictures, a dead plant |
| counter, sink | old shapes, duller colours |

### Things that lie about

`olditems.rs` (and `oldarms.rs` for the arms and what is fitted to them). Every thing but clothes (dirty ones too), hats and packs now lies there as something worn, inside the room that the loot's rules give it. A gun, blade or tool on the
ground is the shape in the hand, only duller, so it is known again. All 84 together have 8,425 triangles: 7,629 after the first sample, 6,213 before this look began. `bash tools/item-sheet.sh` pictures them.

| State | Which |
|---|---|
| New shape | food and drink, medicine, all cartridges, tools and materials, the canteens (a blue band shows how full), the fire bottle, the hunting rifle, the nail bat, what is fitted to a gun |
| Shape in the hand, colours dulled | the other guns, the bat, knife, hatchet, spear, machete, fire axe, crowbar, sledgehammer |
| Aged colours only | dirty clothes |
| As before | clothes, hats and packs, whose colours are the figure's and belong to its redesign (branch `faces`) |

### Clutter

`world/worldlib/src/clutter.rs` puts what was left behind into the rooms of the homes, the barracks, the police station and the school: at most 2,600 triangles a storey and
5,200 a house, in a mesh of their own (`world/worldvk/src/clutterdraw.rs`) for the four open houses nearest the camera. Nothing collides with it, and loot, layouts and
the server know nothing of it. A thing that would come within 10 units of where loot lies, stand on a piece of furniture or close a way between two doors is left out.
`FANG_CLUTTER=0` draws none; `bash tools/wsl.sh tools/check-clutter.sh` checks it (`world/cluttercheck`).

### What it costs

Against the game before (`1f592323`), 2026-12-27:

| | before | now |
|---|---|---|
| Work of a frame in the picture, counted in instructions of the software driver: living room, barracks, street | 5.52, 2.59, 5.66 G | 5.92 (+7 %), 2.76 (+7 %), 5.60 (-1 %) |
| Work of the main thread a frame; of the rules (`count.sh`) | | the same (0.3 M of 26 M more; 0.04 %) |
| Graphics card by its own timers, RTX 5080, 4x MSAA, near land only: room, kitchen, street, barracks | 2.6, 1.7, 1.9, 1.5 ms a frame at 2560x1440 | 0.3, 0.4, 0.5, 0.1 ms more; at 3840x2160 up to 0.9 ms more, in the street and the barracks no clear difference. Other programs had the card too, so roughly |
| The same with the whole view, 1920x1080 through WSL: room, street, barracks | 13.5, 13.9, 11.4 ms | +5, +2, 0 %; the same program twice differs by 3 to 5 % |
| Start of the native game, main thread | 101 G | 90 G: the pipelines without a time of day are no longer made |
| First visit in a browser: compiling | 11 s | 11 s (it was 16 before trees, plants and people got a shader without walls) |
| Rooms of one chunk over walkcheck's 65,000 triangles | 14 checks fail | 11 of the same (older than this work) |

The public buildings, the items and the weathering setting (later the same day) add nothing one can measure on the same card, between `af4445bd` and
`a1a5b646`: the room, the street, the barracks, the shop's front and the harbour office are at most 0.02 ms a frame slower. The other public buildings and the insides of public rooms were not timed.

What costs is the pattern of the walls, per pixel and close by. A card a quarter as fast pays about four times as much; if that is too much, the first things to leave
out are the second look-up of `rm_piece` in `rm_outside` (the shadow under loose render) and the cracks.

## Not done, or seen and left

- Fences, grass, hedges, sky, parked cars and the figure are now the most cartoonish things beside the houses.
- Rooms are four to six times as large as real ones, so they look empty however they are furnished: in nine homes a living room has 71 m2 in the middle, a bedroom and a hall 82, a kitchen 55, a bathroom 27
  (`roomview` prints them). That is the biggest step still missing towards ARMA's rooms.
- The transmitter's hall, the lab's benches and the plaster ceilings over board walls in sheds are the weakest of the public rooms; the fish hall still has tiles under its shelves.
- A heap of clothes reads worst of the clutter. A dead fridge far away shows a dim slot under its shoulders.
- The checks of rooms and clutter ran with the default weathering only; the one of planes at 0, 50 and 100.
- The transmitter's front keeps its bright sign and white trim.
- With the houses that collapse and the bunker (`master` of 27 December 2026) it was tried in pictures and by their checks, not played. A bunker keeps its own concrete; no weathering reaches it.

## For the owner to decide

1. **The tower's height.** It is 31 m; a real one of the kind has two or three storeys. Lower means other stairs, floors and loot, for client and server together, and the field is harder to find from the air.
2. **The barracks as a building**: a corridor with rooms on both sides and a real pitched roof one can stand on, instead of five rooms under a flat one. Rules again.
3. **Smaller rooms** in the house plans, more of them to a house. Every house changes, with its doors, loot and saves.
4. **Light and seeing.** By day a room is darker from the street and in its corners, so who is inside is harder to see, and duller things are harder to spot. Loot and rules are as before.

Then, without the owner: more kinds of clutter, and what is under "Not done".

## Pictures

`VIEWS=tools/bleak-views.txt LIGHTS="day dark night" bash tools/room-sheet.sh NAME [PATTERN]` takes them from the same places before and after: by day with the power on,
with the power out as in survival, and by torch at night. `BIN=` names another build of the game for "before".
