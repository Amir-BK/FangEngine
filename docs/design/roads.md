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
- Gravel and earth lie just under asphalt. Where they join it (also at a town's gate) they are carried onto it:
  gravel as an uneven tongue of the road and thrown stones, a track as mud off its two ruts.
- At a town's gate the road takes the street's width over 220 units (gravel and earth over 140), both are mitred, and the pavement
  grows from nothing over 110. A wide street inside the town comes to the next piece's width over 150. Only with `Seed::laid()`.
- Far off (`farroads.rs`, `laid_colour`) each kind has one colour, what the near surface averages to; a track's strip is narrower.

## Checked

`roadcheck plan SEED out.png` measures and draws it: no town cut off, no crossing without a junction, no piece in a lake, no road that ends in nothing.
`roadcheck spots SEED` prints places worth a picture.
