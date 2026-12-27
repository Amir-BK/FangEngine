# Bleak houses: the look of buildings, rooms and things

Asked for by the owner on 2026-12-27: redesign houses and buildings in general, nearer ARMA 2 / DayZ and less like a cartoon; rooms more
convincing and bleak; in time every item redrawn, inside the performance budget; a little more clutter. References and an aesthetic first, no merge.

State: this text, the camera tool (`tools/room-sheet.sh`) and the light switch for it (`FANG_DARK`). **Nothing in the game looks different yet.**
The colours below are a first proposal by eye and have not been tried in the renderer.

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
| [A common Soviet flat](https://www.gw2ru.com/articles/1737-soviet-apartment-photos) and [ten things in every one](https://www.gw2ru.com/history/1588-items-soviet-apartment) | wall unit, round-shouldered ZIL fridge, book table, three-part mirror, carpet on the wall, faceted glass, iron pan, tear-off calendar, padded door | The furniture and the items |

## What makes ours a cartoon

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
8. A room must still make sense: no window blocked, everything in reach (`tools/check-rooms.sh`).

## Colours (proposal)

| | |
|---|---|
| Outer walls | dirty cream `c9bfa6`, ochre `b8975e`, cement `9b988f`, faded green `9aa58c` |
| Roofs | red-brown sheet `7a4a40`, rust `6d4f3f`, asbestos grey `8a8a84`, slate `55585a` |
| Frames and trim | grey-white `b9b7ab`, grey-blue `7f8f95`, brown `5d4636`. Needs a colour of its own: `Pal.marker` is also the paint on runways |
| Inner walls | whitewash `c9c4b0`; paint olive `7c8358`, blue-green `6f8a83`, brown `7a4b33`; paper grey-green `8d917a`, old rose `a5857a`, mustard `a08a58` |
| Ceilings, floors | stained `b9ae8a`; grey plank `7f7a70`, ox-blood boards `6e4536`, parquet `8a6844`, lino `7b7a63` |

## How, without paying in triangles

The fullest chunk has 63,668 of the 65,000 triangles walkcheck allows for rooms, so what can be done in the shader is done there.

- **Window light** (a design, not built): the light block (`LkDay`) is about 2 KB, and a browser has to allow 16. Add the windows and doorways of the one or
  two nearest houses as soft area lights, each with the room it lights, so that nothing leaks through walls, and work the light out per pixel.
  Farther houses keep today's even light, with a soft change between. It needs no vertex data. A boarded window could then darken its room.
- **Height on a wall**: the grain byte is read on level faces only, so on walls it is free. It is one number per triangle, not a gradient: enough to
  tell the shader where the floor is, and so to draw the painted part, a paper's border and damp at the foot.
- **Flat litter** (paper, leaves, stains) in the floor's material. Standing litter (bottles, boxes, plaster) only near the player, drawn only: never in
  `slot.pieces` or `furnish.rs`, which decide loot and layouts for client and server.
- Everything hangs on `pal.rich`; the constants in `world/worldgen/src/colour.rs` stay as they are (worldcheck compares them).
- New shapes are paid for by simpler old ones. Furniture stays inside its box, and its doors and drawers in step with where loot lies.

## Clutter, as built

`world/worldlib/src/clutter.rs` puts what was left behind into the rooms of the homes, the barracks, the police station and the school: at most 1,500 triangles a storey and
3,000 a house, in a mesh of their own (`world/worldvk/src/clutterdraw.rs`) for the four open houses nearest the camera. Nothing collides with it, and loot, layouts and
the server know nothing of it. A thing that would come within 10 units of where loot lies, stand on a piece of furniture or close a way between two doors is left out.
`FANG_CLUTTER=0` draws none; `bash tools/wsl.sh tools/check-clutter.sh` checks it (`world/cluttercheck`).

## Pictures

Six views while working, all of them for a final sheet, from the same places before and after (`VIEWS=FILE`), and in three lights: power on
(`GAME=FANG_TIME=11:30`), power out (the default) and by torch at night (`GAME="FANG_TIME=23:00 FANG_DARK=2"`).

Faults of the camera tool to mend first: the view of a back may stand inside another building (it did for the first house), and the eye may stand too close to a
window. The first pictures also have the line of keys in them; the script now turns it off. So the "before" pictures have to be taken again.

## Order

1. Mend the cameras, take "before" again.
2. Palette, wall finishes and window light together, on one house. Judge it with the owner.
3. Weathering outside; windows, eaves, doors.
4. Furniture: two or three pieces as samples, then the rest of the 27 kinds.
5. Clutter.
6. Items last: 84 of them, and in every reference they carry least of the mood. Changed sizes mean that client and server are deployed together.

For the owner to decide: light from the windows makes rooms by day brighter near them and darker in the corners, so it changes what a survival player can see.
