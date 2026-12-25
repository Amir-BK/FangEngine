# Forests of branching trees

Part of the richer look (`FANG_VK_LOOK=1`, which every way to start the game sets), without a switch of its own. Trees get real branches, thousands of
leaves and their natural size: 12 to 20 m in a forest and up to 30 m in the high woods, where the plain ones are 4 to 6.5 m. The branching follows EZ-Tree
(github.com/dgreenheck/ez-tree, MIT, Copyright (c) 2024 Daniel Greenheck; the licence is in `THIRD-PARTY-NOTICES.md`), written again for Fang. None
of its textures are used. The species are those of the East European plain. To see it: `tools\fly.cmd`, then for instance `tp 1862500 28500` in the console (F1).

## One mesh a variant, drawn many times

A full tree has 10,000 to 20,000 triangles and 30,000 trees can stand within the chunk view, so no tree is baked into a chunk's mesh.
A few variants of each species are generated once at the start. A chunk only lists its trees (`Chunk::grove`), and each frame every tree
gets the detail its distance needs.

**Leaves thin out without a pop.** The leaves of a variant are one mesh whose blades are in random order, so the first n blades are a
fair sample of the crown for every n. A tree with share `keep` of its blades draws the first `keep * total`; the last quarter of those
are shrinking to nothing, and the rest are larger, so that the crown stays as full. `keep` falls with the square of the distance.
Bark has three meshes. Before a coarser one takes over, the branches it lacks shrink to their axis, so nothing is there to vanish.

**Near leaves are leaflets.** A blade is about half a metre, right from a few tree heights away and cardboard overhead. Within one to two
heights each blade gives way to a spray of five leaflets made from it, one mesh shrinking while the other grows. The blades of pine and spruce are
drawn narrower, since they stand for needles.

**The chunks' trees and the stand-ins give way to each other.** Each tree does so at its own distance from the camera, over the last 22% of the view (at
most 140 m): the stand-in grows inside the crown first, then the leaves, the bark and the shadow go. Where the ring lies follows the nearest
chunk that is missing (`trees.rs`: `Edge`), at once when it comes nearer and slowly when it moves out.
**The first stand-in is the tree itself.** From the chunks out to 1.5 km `farforest::build_woods` lists the
very trees the chunks will have there, and `groves.rs` (`draw_beyond`) draws them with the same leaves, so the chunks' edge, which comes as near
as 440 m in fast flight, shows as little as it can. They throw shadows into the two widest maps (`cast_beyond`, to 990 m), on each other and on the far ground
(`far.frag`: `near_shadow`); leaves beyond the maps get the share of the sun that a crown gets on average. The smooth shape takes over between
1.05 and 1.5 km, where a tree is some ten pixels high, and changes to its lighter form tree by tree round 3 km (`tree_forest.glsl`: `SWAP`).
**Beyond, trees go one by one.** Each has a rank from its spot; `tree_forest.glsl` (`forest_kept`) says what share stands at a distance,
and a tree near the limit shrinks while the others widen. The tiles' bands only leave out what can never be drawn.

## Clearings (`world/worldgen/src/clearings.rs`)

An island has open country: meadows from some hundred metres to a few kilometres wide, on the low ground, through the forests and between them. A forest
lobe is 240 m from the next and what lies between had a tree every 15 m, so that it was all one wood from the air, and of 157 places on three seeds not one had
300 m to put an An-2 down on. With the clearings about one in four has, and half the trees are left (`tools/check-open.sh`).

- `trees` and `rocks` say what share of them is left at a spot, `open` how open it is. A meadow has no rocks either: an aeroplane runs into them. Some have copses.
- Between the woods the trees stand in groups. The mountains keep their woods and rocks.
- Only the spots know (`scatter.rs`: `grows`), and what shows the same trees elsewhere: `farforest.rs`, the tint of the far map, the map on M, `townprops.rs`.
  The zones do not, so the ground, the roads and the towns are as they were. `treecheck-rustc island` compares the chunks with the stand-ins.
- The endless world has none of this and is as it was.

## The generator (`world/worldlib/src/eztree.rs`)

Pure: no Vulkan, no clock, the same result on every run and with both compilers.

```rust
// PINE 0, OAK 1, SPRUCE 2, BIRCH 3, ALDER 4, ASPEN 5, TIMBER 6 (a spruce of a high wood), HAZEL 7 (a bush, never a stand-in)
pub const SPECIES: usize = 8;
pub const VARIANTS: usize = 3;               // of each species
pub const CROWN_R: [f64; SPECIES];           // the crown's radius as a share of the height
pub const CROWN_BASE: [f64; SPECIES];        // where the crown begins, likewise
pub const TRUNK_R: [f64; SPECIES];           // the trunk's radius at breast height, likewise
pub const LEAF_REACH: f32 = 0.06;            // the farthest a corner of a blade is from the blade's root
pub const BARKS: usize = 3;                  // levels of detail of the bark
pub const BARK_REACH: f32 = 0.05;            // the largest radius a bark vertex can tell
pub const RINGS: usize = 4;                  // of a stand-in's outline
pub const FAR: [[[f32; 2]; RINGS]; SPECIES]; // the outline: each ring's height and radius; tree_forest.glsl has a copy
pub const FAR_SHADE: [[f32; RINGS]; SPECIES]; // how light the leaves are there, likewise

pub struct TreeMesh {
    pub bark: [Vec<Vert>; BARKS],            // triangle lists
    pub leaves: Vec<Vert>,                   // six vertices (two triangles) a blade
}
#[derive(Clone, Copy)]
pub struct Vert { pub pos: Vec3, pub normal: Vec3, pub color: [u8; 4], pub mat: u8 }

pub fn tree(species: usize, variant: usize) -> TreeMesh;
```

- **Units.** The foot is at the origin, y is up, the top is at y = 1. The crown's radius (that of 95% of the blades) is `CROWN_R`.
- **Bark** (`MAT_BARK`): `pos` and a smooth unit normal pointing out of the branch; `color[0..3]` a factor for each channel, 200 is 1.0 (a pine's
  trunk is grey below and orange above, a birch's black at the foot); `color[3]` = 128 if the branch is missing from the next coarser bark, plus
  `sqrt(radius / BARK_REACH) * 127`. The trunk
  goes down to y = -0.03 and flares at the foot. Outward faces are counter-clockwise by (b - a) x (c - a).
  Triangles at most 6,000, 1,200 and 60.
- **Leaves** (`MAT_LEAF`): `pos` is the blade's root, the same for all six vertices. `color[0..3]` is the corner's offset from the root,
  each as `(offset / LEAF_REACH * 0.5 + 0.5) * 255`; `color[3]` is a shade, 200 is 1.0: darker inside the crown and under it, lighter
  at the top and outside, and a little random. `normal` is the direction from the crown's inside outwards, leaning up, with some
  jitter, and the same for the whole blade. A blade is a pointed leaf or a short spray of needles, folded a little along its middle.
  5,000 to 9,000 blades; a timber spruce has 3,500 to 5,000, a hazel 3,000 to 4,000.
- **Order of the blades.** Every prefix covers the crown evenly, not only on average: the first 30 blades already outline it, without
  a hole or a lump (a stratified or farthest-first order for the first few hundred, a shuffle after them).
- Bark and leaves are separate meshes because the shader finds a blade's number in `gl_VertexIndex / 6`. Neither has a colour of its
  own: an instance brings the crown's and the trunk's.

## Drawing (`fangvk/src/gpu/grove.rs`, `fangvk/shaders/grove.vert`, `world/worldvk/src/groves.rs`)

- **Lists of a frame, not batches of a chunk.** Each frame `groves.rs` goes through the chunks' trees (a chunk's sphere first, then its
  trees), gives each tree its `keep` and bark level, and sorts them into lists by variant and by the power of two above `keep`. A list is one draw:
  its vertex count is that of the list's largest `keep`, the shader shrinks each tree's surplus blades. At most 24 variants x (9 steps for
  leaves + 3 for bark + 1 for leaflets) = 312 draws, however many chunks.
- **Record**, 40 bytes: foot and height (4 floats, renderer units), cos and sin of the turn, spread (a factor on x and z) and `keep`
  (4 floats), the crown's and the trunk's colour (4 bytes each). They go into a mapped buffer of the frame, as the crowd's do.
- **Push constants**: the scenery's 128 bytes; the fog colour's four floats carry the wind's time, the origin in the world (x, z) and
  the number of blades of the shape.
- **Shadows**: a pipeline of its own (`grove.vert` with `SHADOW`), and casters that name the maps they are for. Each of the four maps has its own list,
  with only as many blades as its texels can show. The lists of the two wide maps serve four frames each, taking turns, with a margin for how far
  the map moves meanwhile.
- **Light** (`look.frag`, material `CROWN`, which `grove.vert` gives the leaves): light falls through leaves and from one to the next, so
  the shaded side and the underside of a crown are deep green, not black.
- `FANG_VK_TIMING=1` prints what the lists cost and hold.

**Cost** (the native Windows program, RTX 5080, 1920x1080, 4x MSAA, 24 chunks, hidden, three 4 s runs each, other programs using the GPU at the
same time): in a forest 6.3 ms a frame without it and 10.5 with it, above one 7.2 and 10.6, on a wooded hillside 6.5 and 10.2. The lists
take 0.2 to 0.6 ms of the CPU; the rest is the GPU's, most of it leaves in the picture near the camera and little of it shadows. The autopilot's circuit, a minute
of flight on a busy machine, twice: 13.7 and 7.7 ms on average without, 17.2 and 13.5 with. (All of this with the first two species. The six cost the
same within the noise: 22 s of the circuit, by turns, 14.8 and 10.4 ms before and 10.9 and 12.0 after.) The high woods, the dried trees and the undergrowth together
draw about as much as the woods before them, since the tall trees stand farther apart: in two high woods 5.9 and 5.4 million triangles a frame, before 5.6 and 5.6.

**Edit mode.** The see-through tree in the hand is no part of a chunk, so `grove::ghost` builds it as plain triangles: the middle bark and
1200 blades. `world/editcheck` compares its foot and height with the tree that the click adds.

**Measuring.** The frames that show distances (`FANG_VK_RANGE`, so `tools/check-pop.sh`) are drawn without the look and so without these trees:
there a tree's pixels have the distance of what is behind it. What pops in a forest is measured by `tools/check-forest-pop.sh`: the camera stands still and
only the point that distances are taken from moves (`FANG_VK_FOREST_SHIFT`).

## The world

- **Switch**: `Pal::forest`, beside `Pal::rich`: `scatter.rs` and `farforest.rs` both have the palette. `tree_style` stays as it is;
  `worldlib/src/grove.rs` makes the tall style from it, and both go through that, so a tree and its stand-in agree.
- **Species** (`grove::species`) follow from the place alone, so a tree and its stand-in agree. Scots pine leads in the woods, in large stands with some
  spruce in them; birch, aspen, oak and alder share the rest; open country has mostly birch and oak; alder stands within 45 m of a lake
  and in swamps, and spruce takes over up the mountains. The shares lean on the forest statistics of Poland and Ukraine. A band
  beyond 1.5 km knows no lakes, so there a shore's alder is some other tree. An edit file's trees keep the plain trees' names: a cypress is
  drawn as an alder, a leafy or autumn tree as an oak, a birch or an aspen.
- **Colours** (`grove::crown_colour`) are muted greens with one pair for each species, shared with the stand-ins.
  `look.frag` leaves out its correction for the palette's vivid greens there (`lk_green`): it made these vivid.
- **Size**: about three times the plain height in a forest and 2.7 in the open, one in six a sapling. More of a forest's spots hold a tree. No tree is above 1020 units (30 m), the most a stand-in's record can say (a step is 4 units).
- **High woods** (`grove::high_wood`): where the conifers rule, old stands of tall trees of one height, 23 to 30 m, with bare trunks and thin crowns high
  up. Most are timber spruces, with dead branches down the trunk, the rest pines. They stand up to a quarter farther apart, so that the sky shows between the crowns.
- **Dried and dead trees** (`grove::dried`): 3 to 9% of the trees are yellow, brown or rust-red with fewer leaves, more of them in patches some 80 m across (up to 60% of the
  spruces, as after bark beetles). One in five of those conifers, and one in ten of the others, is dead: bare grey wood. `GroveTree::thin` is the share of its
  leaves that a tree still has. By the spot alone, so a stand-in beyond the chunks has the same colour (a dead tree is a grey-brown crown there, from 1 km on).
- **Undergrowth** (`scatter::add_undergrowth`, `Grove::under`): hazels, young birches and, in the conifer stands, young spruces, in thickets with open
  floor between them. They are drawn as the trees are, but without stand-ins: they shrink away between 150 and 210 m from the camera. The bushes of the open country are
  hazels too. Fallen trunks with stubs of branches are part of the chunk's mesh. A walker goes through all of these.
- **Beyond the chunks** one shape, four rings and a top, takes the outline of its species in `tree_forest.glsl`. A record's fourth number holds the
  turn (3 bits), the species (3; 7 is a saguaro), the width (4) and the rank (6).
- **Airfields**: no tree within 39 m of a runway, an apron or a track, and beyond the runway's ends trees stay under a slope
  (`Airfield::treetop`), and none is above 17 m within 390 m of a runway, so an An-2 clears them on its climb-out: `aircheck relief forest` flies the circuits.
- **The floor** is brown (`grove::floor`): needles and old leaves with mossy patches, by the share of forest, which chunks and far map both have, so no edge shows; `look.frag` draws
  the needles near the eye. On it stand bilberries and ferns in drifts, some of them dried, and thin grass (`groundcover::cover`).
- **Known limits.** Crowns stop aircraft, not walkers. `townprops.rs` still reckons with the plain trees when it looks for a free spot, so beside
  a town a tree may touch a fence. Falling into a crown is falling through it: there is nothing to climb.
- **Chunks** of both variants list their trees and draw none, so nothing changes at the edge of the detail; the stand-ins take over
  before the edge of the chunk view. The sprays of leaves of the plain trees (`groundcover::crowns`) are left out.

## Checks

`world/eztreecheck`: the contract above for every variant, a hash of all of them, and pictures drawn by a small rasteriser of its own.
`world/treecheck` with the word `forest`: every tree of a chunk has its stand-in of the same species, size and colour, and
the other way round; `leafy` compares the trees listed for beyond the chunks with the chunks' own, number by number. `tools/check-forest-pop.sh` measures popping (no gate).
