# Island roads

One network of roads for the survival island: it joins every town, the airfields that are left, and every site (nuclear station, laboratory, prison,
base, memorial, water tower), bends round lakes and hills, bridges rivers, and has five kinds of surface.

**The switch** is `FANG_ROADS=1` (`World::set_roads`, `Seed::roads`); with it the island has its rivers and public buildings too.
`survive.cmd`, `survive.sh`, `play.cmd`, `play.sh` and `web/main.mjs` set it, not the program, so old tapes and reports play on the old roads. `FANG_ROADS=0` given to a
script turns it off, and so does `FANG_RIVERS=0`. The endless world of the other modes keeps the lattice's country roads.
`Seed::laid()` is what code asks: roads, rivers, relief and an island. Without it nothing changes, to the bit (`check-frames.sh`).

## Why one network

The lattice (`roads.rs`) is a grid by construction, and a connector that meets water or a slope is dropped, not led round: on six seeds 5 to 8
separate networks, half the connectors gone, the start town of `dead-signal` without a road out. Organic towns alone would have curved
the streets inside the towns and left all of that between them.

## The towns

Every town is organic, here and in the endless world (since 2026-12-23), and as large as the lattice's town of its class (`Seed::grown`, `roads::circle`). The original's circle holds a quarter of the
houses (a town 31 for 125, a village 11 for 60, a hamlet 5 for 23), and houses are Survival's loot; now it is about 110, 50 and 13. `roadcheck houses SEED` counts them.
A large town's plan takes some 12 ms, so all plans are made with the roads, while the world loads (`Cache::ready_isle`).
The endless world makes them as the player goes, in counted steps of some 2.5 ms (`OrganicCache::step`), at most one a frame for the ground nearby and one for the distant view; the open map takes three: the same plan as made at once, to the bit.

## The order

Towns, airfields and sites (placed by the lattice as before, `lattice_of`), water, **then** roads. So nothing moves because of a road. `isleroads.rs`:

A small island with villages gets a network of its own, made the same way (`isles`), without a highway, and keeps one airfield. The hills of the old kind
are still there on such an island, so the far map holds them down along its roads (`farmap::set_water`).

1. goals: town centres, airfield gates, site gates (the south side, where the compounds have theirs);
2. a cost field over the island (slope, water, compounds, runways and what lies under their approach) and cheapest ways between neighbours, main roads first,
   later ones cheaper along earlier ones;
3. smoothing into bends, junctions, the class of each road, then pieces with miters and discs (`cut`), and single houses along country and gravel roads (`farms`);
4. `Entry`: where a road enters a town. `organic::build_organic` takes its gates from these.

`terrain::Cache::roads` keeps it; `Ctx::add_laid` puts its pieces, nodes and lots beside the organic towns' in every chunk, so ground, forest, bridges,
cars and obstacles treat a road as they treat a street. Far roads, far forest, far houses and the map read the network by tile.

| `OPiece::road` | Kind | Half width | Band | Where |
|---|---|---|---|---|
| 0 STREET | street with kerbs | 130 | 25 | in towns |
| 1 MAJOR | highway | 160 | 30 | between the larger towns |
| 2 PAVED | country road | 130 | 30 | other towns, airfields, the big sites |
| 3 GRAVEL | gravel road | 105 | 20 | hamlets, sites |
| 4 TRACK | dirt track | 80 | 10 | water towers, small sites, short cuts |

(33.33 units are a metre.) `along` is the distance along the road at the piece's start, for patterns that carry on from piece to piece.

## Surfaces

How each kind looks in the richer look (`street.rs` lays it and says what the corners carry; `street.glsl` and `look.frag` draw it). The
plain look keeps its flat colours.

| Kind | Surface | Edge |
|---|---|---|
| MAJOR | clean dark asphalt, faint wheel tracks, dashes, a white line along each side that stops at junctions | compact gravel shoulder |
| PAVED | faded brownish asphalt with patches and cracks, worn dashes | broken into the gravel shoulder |
| GRAVEL | two pale compacted wheel tracks, loose darker stones between and beside them | ragged, with stray stones and tufts |
| TRACK | two bare earth ruts, wet in places, grass between and beside them | ragged patches |

- No drains, manholes or gutter outside the towns.
- Shoulders, gravel and earth have no colour of the ground: `look.frag` writes only some of a pixel's samples (`sk_mask`), so the real
  ground shows. Roads throw no shadows (`shadow.vert`), so what shows is lit as ground. On a bridge's deck nothing is left out.
- Gravel and earth lie nearly on the ground, which shows between their stones and ruts; over the last 80 units they come up to just
  under asphalt. Where they join it (also at a town's gate) they are carried onto it:
  gravel as an uneven tongue of the road and thrown stones, a track as mud off its two ruts.
- At a town's gate the road takes the street's width over 220 units (gravel and earth over 140), both are mitred, and the pavement
  grows from nothing over 110. A wide street inside the town comes to the next piece's width over 150. Only with `Seed::laid()`.
- Far off (`farroads.rs`, `laid_colour`) each kind has one colour, what the near surface averages to; a track's strip is narrower.

## Checked

`roadcheck plan SEED out.png` measures and draws it: no town cut off, no crossing without a junction, no piece in a lake, no road that ends in nothing.
`tools/check-roads.sh` runs it on nine seeds, `--spots SEED` prints places worth a picture, and `--drive` stands a car on both lanes of every road of the game's six
islands: nothing may be in its way. `survivalcheck roads` drives along one road of each kind.

## Signs

Only with `Seed::laid()`. `worldgen::signs` lists them once, when the roads are laid (`Cache::signs`, beside the network; a chunk gets its own in
`Ctx::signs`): where each stands and what it says. `worldlib::roadsigns` and `townsign` draw them, in near chunks.

| Sign | Where | Says |
|---|---|---|
| town sign | about 300 units before every gate, right-hand shoulder; where crowded up to 760, past a junction | the name; struck through on the back |
| signpost | every junction of three or more roads | an arrow plate per road: the nearest town along it, or a landmark's gate if that is nearer (brown), and the distance to the gate in km (tenths below 1). Highways: the nearest town of the first class as a second line |
| warning | 200 to 400 units before the gate of a base, prison, laboratory, the station | СТОЙ! ЗАПРЕТНАЯ ЗОНА; the station has the trefoil |
| kilometre post | each kilometre of highway, on the right going away from the start town | the distance by road from the start town |

"Along a road" never comes back through the junction. The second line is left out where the road is a poor way there (over 1.25 of the shortest and
0.5 km more). A sign stands off every road, out of water, off lots, runways and compounds and clear of the others; signposts are placed first, on the
spot whose plates are least among the trees. A compound or gate no road ends at, or with no room beside it, has no sign. Water towers and lookouts are
not named.

**Afar** (`worldvk/src/landmarks.rs`): the compounds, the station, the water towers and the sword memorial keep their real shape. Each has one mesh for each
chunk it lies in, drawn where that chunk is not there, up to 300 times its radius away. An island's sites are all made at the start; elsewhere they come with
the distant houses' tiles.

`tools/check-signs.sh` checks the placing and drives every arrow to the place it names.

## Airfields

With the roads an airfield is a compound (`Airfield::fenced`, `airbase.rs` in worldgen and worldlib). worldgen's file lays it out once, in the runway's
own frame: `a` along the runway from the apron's middle towards the near end, `b` out from the runway's edge on the apron's side. Meshes, obstacles,
stand-ins, plants and the map read it.

- **Fence**: chain link and barbed wire, `FENCE_OUT` outside the runway and the apron. Past a runway end it stands up to 600 out, nearer where the ground
  rises into the climb-out (`fit_ends`); it is lowered to stay under `headroom`, to 36 at least. None in water. Where two airfields of an islet run
  into each other, one line goes round both.
- **Gate** at `isleroads::field_goal`: posts, open leaves, raised barrier, signs, two blocks a car steers between.
- **Inside**, on the apron: a gatehouse and an arched store (`sites::GATEHOUSE`, `STORE`: one-room plans), a barracks (a `civic::BASE` lot), fuel tanks
  in a bund, floodlight masts, crates, sandbags, three parked cars. Far away the buildings are stand-ins; the fence is not.

`tools/check-airbase.sh` checks it on nine seeds; `aircheck roads` (in `check-air.sh`) parks, taxis and takes off inside it.

## Edits

An edit file made for the grid (`world dead-signal grid`) says so and does not apply on this island (`world dead-signal organic`): the houses stand elsewhere.
