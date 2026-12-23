# Island roads

One network of roads for the survival island: it joins every town, the airfields that are left, and every site (nuclear station, laboratory, prison,
base, memorial, water tower), bends round lakes and hills, bridges rivers, and has five kinds of surface.

**The switch** is `FANG_ROADS=1` (`World::set_roads`, `Seed::roads`), off by default; with it the island has its rivers, organic towns and public buildings too.
`Seed::laid()` is what code asks: roads, rivers, relief and an island. Without it nothing changes, to the bit (`check-frames.sh`).

## Why one network

The lattice (`roads.rs`) is a grid by construction, and a connector that meets water or a slope is dropped, not led round: on six seeds 5 to 8
separate networks, half the connectors gone, the start town of `dead-signal` without a road out. Organic towns alone would have curved
the streets inside the towns and left all of that between them.

## The order

Towns, airfields and sites (placed by the lattice as before, `lattice_of`), water, **then** roads. So nothing moves because of a road. `isleroads.rs`:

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

## Checked

`roadcheck plan SEED out.png` measures and draws it: no town cut off, no crossing without a junction, no piece in a lake, no road that ends in nothing.
`roadcheck spots SEED` prints places worth a picture.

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
