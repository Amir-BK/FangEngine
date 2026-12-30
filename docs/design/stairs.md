# Stairs

Every building with a storey has stairs that suit it. Until December 2026 there was one kind: nine solid blocks of home wood, in the control tower too.

## Shapes (`world/worldlib/src/stairs.rs`)

A plan says where the hole of a stair is, which way it climbs first and its form (`houseplan::Stair`, `FORM_*`). `Flight` turns that into numbers, and
everything asks it: the walker's height (`surface`), what stops him (`push`), the way over it for zombies and checks (`way`, `ends`, `next`, `begun`),
and the drawing. A flight has its own frame: `u` from the foot edge the way it first climbs, `v` across.

| Form | Where | What it is |
|---|---|---|
| straight | homes, the lodge, the harbour office, the ship, the transmitter, the last flight of the lighthouse, the warehouse's gallery | one run; in homes two steps may stand out into the room (`toe`), or the foot goes round a corner on three winders (`turn`), where no wall or door is near |
| half | flats, police, school, fire, power, the outposts, the fire lookout, the control tower | up, a landing in the middle, and back beside it; over 200 wide the lanes keep to the walls round an open well |
| round | the lighthouse | three quarters round a post, and floor over its foot |

A step is about 7.2 units (22 cm) high, fourteen to a storey of 100. The walker goes up a slope through the middles of the steps, as before.

The upper storey has a rail round the hole, but none where the next flight's banister goes down to the floor (`skirt`). Banisters are solid, and the
zombies' map of a room has them (`Flight::sides`).

Under a concrete stair with a landing the space too low to stand in (under 56) is walled in, in the hall's own paint (`Flight::walled`, `stairlooks::below`): what stops
a walker there is that wall, and shots and the camera stop at it too. Steel and timber ones stay open below.

## Looks (`world/worldlib/src/stairlooks.rs`)

`finish` picks one from the building's kind; a home's comes from its place, so it is the same every time.

| Finish | Where |
|---|---|
| oak, dark, pine, modern | homes: painted risers and turned balusters; stained, with a carpet runner and brass rods; pale wood with coloured risers; planks on two black beams |
| concrete | flats and public buildings: a painted edge on each step, flat bars, in the building's own colour |
| steel | the control tower (yellow rails), the ship, the transmitter |
| timber | the fire lookout, the lodge, the warehouse |
| iron | the lighthouse |

Steps before an outer door have a lip, and iron handrails where there are more than two (drawn only: they stop nobody).

## Looking at them

`bash tools/stair-sheet.sh NAME` takes one building of every kind; `VIEWS=FILE` repeats the views of an earlier run. Checks: `walkcheck` (homes, tower,
lodge), `civiccheck`, `survivalcheck foes`, `sites` and `places` (hunters up and down every form), `check-planes.sh`.
