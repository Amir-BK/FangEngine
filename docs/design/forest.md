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
very trees the chunks will have there (to 9 km, which only a scope shows), and `groves.rs` (`gather_beyond`) draws them with the same leaves, so the chunks' edge, which comes as near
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
- Bark and leaves are separate meshes because the shader finds a blade's number in `gl_VertexIndex`. `groves.rs` uploads a blade's six vertices as four
  and an index list (`four_a_blade`, `fangvk::mesh::corners_once`), so the number is that `/ 4`. Neither has a colour of its own: an instance brings the
  crown's and the trunk's.

## Drawing (`fangvk/src/gpu/grove.rs`, `fangvk/shaders/grove.vert`, `world/worldvk/src/groves.rs`)

- **Lists of a frame, not batches of a chunk.** Each frame `groves.rs` goes through the chunks' trees (a chunk's sphere first, then its
  trees), gives each tree its `keep` and bark level, and sorts them into lists by variant and by the power of two above `keep`. A list is one draw:
  its vertex count is that of the list's largest `keep`, the shader shrinks each tree's surplus blades. At most 24 variants x (9 steps for
  leaves + 3 for bark + 1 for leaflets) = 312 draws, however many chunks.
- **The nearest first.** The chunks are gone through from near to far (`main.rs`: `chunk_order`), so each list is roughly in that order, and the lists are
  drawn from the finest detail to the coarsest (`TURN`): near leaves hide far ones before those are shaded. Sorting every tree gains nothing on top.
- **Record**, 40 bytes: foot and height (4 floats, renderer units), cos and sin of the turn, spread (a factor on x and z) and `keep`
  (4 floats), the crown's and the trunk's colour (4 bytes each). They go into a mapped buffer of the frame, as the crowd's do.
- **Push constants**: the scenery's 128 bytes; the fog colour's four floats carry the wind's time, the origin in the world (x, z) and
  the number of blades of the shape.
- **Shadows**: a pipeline of its own (`grove.vert` with `SHADOW`), and casters that name the maps they are for. Each of the four maps has its own list,
  with only as many blades as its texels can show. The lists of the two wide maps serve four frames each, taking turns, with a margin for how far
  the map moves meanwhile.
- **Light** (`look.frag`, material `CROWN`, which `grove.vert` gives the leaves): light falls through leaves and from one to the next, so
  the shaded side and the underside of a crown are deep green, not black.
- **The leaves have a shader of their own** (`TIME_LEAVES_FRAG`: `look.frag` with `LEAVES`, only with the time of day, which the game always has). It is the
  same text with the material a constant, so the picture is the same; what goes is the choice among all materials and the sieve that thins out what stands
  between the camera and the player, which never touched leaves. Bark does go through that sieve, so it keeps the large shader.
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

## What the trees cost, and what made them cheaper (27 December 2026)

The owner asked whether impostors (pictures of a tree on a flat card, as other engines draw far trees) would make the game faster now that it is third person.
Hardly: perfect ones that cost nothing and cast no shadow would save 0.2 to 0.5 ms on foot and 1.0 ms above a forest. Three changes that leave the picture as it is save 0.5 ms where a
survival game starts, 2.6 ms in dense forest and 2.1 ms above it; a fourth, far trees as flat outlines, another 0.4 to 0.7 ms.

Scene pass / whole frame of the GPU in ms, one change on top of the other, in the game as of commit `1e7e3bb4`. RTX 5080, 3840x2160, 4x MSAA, 24 chunks, finished builds by turns (A B C C B A) with the forest complete, the median of the
seconds in which no other program slowed the card (17 to 25 of them, 5 to 8 in the last column):

| | On foot where a survival game starts, 10:00 (4.7 M triangles) | On foot in dense forest, 10:00, `tp 1862500 28500`, no island (13 M) | Free camera 45 m above that forest, 10:00 |
|---|---|---|---|
| before | 4.88 / 7.96 | 8.86 / 12.60 | 8.36 / 11.91 |
| index buffers, nearest trees first, a shader for the leaves | 4.35 / 7.42 | 6.46 / 9.96 | 6.49 / 9.79 |
| the far stand-ins as flat outlines too | 4.06 / 7.05 | 5.76 / 9.32 | 5.79 / 9.12 |
| what perfect impostors from 100 m on would save on top of all that, with their shadows (test build) | 0.2 | 0.5 | 1.0 |
| no trees at all, their shadows stay (test build) | 3.74 / 6.74 | 3.16 / 6.78 | 3.00 / 6.22 |

It is the GPU that counts: in seven recorded sessions of play (4K, 143 Hz) it needs more than 7 ms in 70% of the seconds, and there a frame is as long as its work and 0.1 ms.
The processor's 3 ms run beside it, and its main thread does the same work as before (counted in instructions: within 0.5%).

1. **Index buffers.** A leaf blade ran the vertex shader six times for four corners, and a bark tube's corner up to six times. Now each corner is worked out once ("Drawing" says how the blades keep
   their numbers). The shadow maps gain too (0.95 to 0.72 ms). In the browser `vkweb.rs` and `gpu.mjs` pass the same on.
2. **The nearest trees first**, by whole chunks and by the level of detail. Sorting every tree, or the tiles and blocks of what stands beyond the chunks, gains nothing on top.
3. **A shader for the leaves** in place of the one that knows every material. One for the bark as well would save another 0.09 ms in dense forest, but bark is what the sieve thins out between the
   camera and the player, so near trees would need the large shader still: left out.
4. **Flat outlines** for what stands beyond the trees with leaves (`tree_forest.glsl`, `trees.rs`: `forest_outline`): 9 triangles in place of a turned solid's 41, and 5 in place of 15 from 3 km on. An
   outline turns to where the camera stands, not to where it looks, so nothing moves when one looks round. An upright one would be a line from above. So it leans: the crown's lowest ring to the camera
   and its highest away from it, by 0.8 of the radius there (the other way when one looks up at it), which covers what the solid did within 5% up to 75 degrees. It has a round crown's normals.

**The picture** of the first three is the same: of 25 views (by day, at dusk and at night, in rain, snow and storm, on foot with a trunk or a bush in front of the player, in a car, from 2 to 600 m up) 22 have the same bits and
three differ in one pixel, where two surfaces are equally far away and the first one drawn wins. So do walking, driving, flying and diving, in every 40th frame, but for at most five pixels of a frame.
Felled trees too (falling, lying, chopped, broken, notched, by day and at dusk): at most 27 pixels of a frame, by 2 of 255.
That is the Linux build on the built-in Radeon. The Windows build on the RTX 5080 draws 13 such views, one of them through the rifle scope, with the same bits, but for one pixel of one of them.
The outlines are another picture, close to the one before: single edges of far trees. At eye height next to nothing differs, from 270 m up 2.2% of the pixels by more than 16 of 255, from 1,800 m,
looking 60 degrees down, 3.4%; the mean colour stays within 0.7. Looking into the sun the far trees are 3 of 255 darker than the solids were, by night and with the sun behind within 2. They do not
pop: in three minutes of flight (`check-pop.sh --motion FANG_VK_LOOK=1`) 751 of 753 events are the same ones and none is new, and from frame to frame the far trees are as restless as the solids were
(within 4%).

**Measuring again.** A run needs about 14 s of lead: the ring of the leafy trees moves out slowly, and before that the forest is not complete and too cheap. `g.prepare` (`FANG_PERF`) is the same work in every
build, so a second in which it takes longer was disturbed. For variants inside one run there is the branch `tree-cost`, never to be merged (`fangvk/src/x.rs`, `world/worldvk/src/cycle.rs`:
`FANG_X="name:bits|name:bits"`; run `tools/shaders.sh` before the build).

**Measured and not worth it:** a pass for the depth first (nothing on top of 2 and 3); one shadow sample a leaf pixel in place of nine (0 to 0.3 ms); a shader of their own for the stand-ins; no `discard`
in the whole scene; less MSAA. Impostors with textures were not built, only bounded as above; they would also need what the engine lacks (mipmaps, textures for each species) and their own answer to
wind, tint, night lamps and four shadow maps.

**What is left** where a game starts is 7.05 ms, about 0.3 of it trees in the picture and 0.5 all shadows: 3.7 the rest of the scene, 2.0 clouds, 0.5 the last pass. The next gain is there. On the
built-in Radeon of a Ryzen (1280x720) the same place took 124 ms before, 114 with all four changes and 111 without trees.

## Through a rifle scope (27 December 2026)

How finely a tree is drawn went by how far away it stands, and so a scope showed the blades of a far tree 4 to 8 times as large as they were meant to be seen: crowns of a few dozen large flat pieces, and from 1.5 km on
the smooth shapes. But the picture in a scope is narrow, 8 times magnified a sixty-fourth of what one sees without it, so there is room for trees as fine as near ones.

- **A distance counts as much as it looks** (`trees.rs`: `sight`, the tangent of half the field of view to that of the usual 60 degrees; 1 without a scope, where nothing changes). Leaves, leaflets, bark, undergrowth (to 420 m) and the edge to
  the smooth shapes go by it. The far tiles list the trees themselves to 9 km now, not 1.5 (`farforest::WOODS_BAND`), at any time, since the scope may be raised at any moment. Which trees stand still in the wind goes by the real distance as before.
- **A budget** (`groves.rs`: `SCOPE_TRIANGLES`, 5 million, what a wood seen from inside has without a scope). All trees of the picture are put aside first. Then `affordable` finds how many times the leaves that go with their size they can
  have for that: at most 8 times (`FINEST`), in dense forest less than once. It goes by what is in view alone, not by the last frame or by a time, so the same view is always the same picture, and it changes evenly as the view does.
- **Only the circle counts.** `Gpu::seen_square` tells the engine that the rest is black: what lies wholly outside is not drawn, and the ring itself comes first, so that nothing behind it is shaded.
- The view cuts from over the shoulder into the scope, so the change of detail is never seen. Zooming and turning change it evenly.
- **Felled trees** share the budget (`count_logs`) and show out to where they look 300 m away (`timberdraw.rs`: `FAR`). Only the bark that a chopped or broken one has for itself, its stump and its cut ends go by the real distance, or their
  meshes would be made anew each time the scope is raised. Raised towards a felled wood it would ask for all its logs at once: those that only it shows are made ready eight a frame.

**Cost** (RTX 5080, 3840x2160, 4x MSAA, finished builds by turns, both with the three changes above; game as of commit `01b449fe`). It is no dearer than before, because the black is not shaded any more:

| View | GPU before, scene / frame, ms | Now | Triangles of trees before | Now |
|---|---|---|---|---|
| 8 times, the edge of a wood at 900 m | 4.21 / 5.99 | 4.19 / 6.08 | 0.07 M | 5.6 M |
| 4 times, the same | 5.67 / 8.07 | 4.11 / 6.50 | 0.12 M | 5.3 M |
| 8 times, woods at 3 km | 5.21 / 6.44 | 3.89 / 5.11 | smooth shapes | 3.2 M |
| 4 times, in dense forest | 7.07 / 9.32 | 4.17 / 6.44 | 2.3 M | 6.0 M |

The main thread executes 6 to 12% more instructions a frame while one looks through the scope. The longer lists of the far tiles cost 0.55 thousand million instructions once, over the 10,000 tiles made at a start, and 13 to 25 MB of memory (of 1.3 GB), on foot too.

**What it does not do.** Fine leaves glitter more than large pieces did. With the view turning a pixel a frame, so many pixels in a thousand of the trees' change by more than 30 of 255 from one frame to the next: 358 on foot; through the scope
at 900 m 432 (279 before) at 4 times and 265 (119) at 8 times; at 3 to 5 km 242 (132).

Without a scope the picture is the same: 51 of 51 views have the same bits on the built-in Radeon and the six compared on the RTX 5080 too, among them the iron sights.

### Grass and small plants

Without a scope the plants of the ground end 39 to 84 m from the eye (`plants.rs`), so the ground was bare just where one aims. While one looks through a scope `scopeplants.rs` draws the same plants in their place, out to 440 m,
which is as far as the chunks are built with everything.

- **They are made ahead.** One looks into the scope 0.2 s after the tap, and the plants of the 790 chunks round one take 0.4 to 0.6 ms each. So they are made from the moment on that somebody on foot has a gun with a scope in hand: two
  chunks a frame, first those in a cone in front, which are done after 36 frames, then the others from near to far, in all some 400 frames. That is a count and not a time, so a replay has the same pictures. Walking brings a few new
  chunks a second, at the rim, where plants have no height yet. A chunk that comes while one looks grows out of the ground in 0.4 s; to see that, one has to raise the gun the moment it comes to hand and turn at once. A minute after
  the gun is put away they are let go. They take some 36 MB on the card.
- **How many stand goes by how far off they look**, and by nothing else (`plant.vert` with `FAR`): the blades of grass get fewer from where they look 21 m away, all else from 36 m, and the blades that are left are up to 4 times as wide,
  so that the ground stays as green. So turning changes nothing, and walking and zooming change it evenly.
- **Fewer triangles some way off** (`groundcover::far_template`): from where it looks 18 to 30 m away a blade is one triangle and not two or three. The plants of a tile change over one class of ranks after the other, never all at once. Ferns and
  bushes keep their shape: with broad leaves in place of their many small ones they looked like maples and like heaps of dashes.
- **Grass lies over grass.** In the open meadow at 8 times 17 million pixels of plants are drawn into a circle of 3 million. Three things make that affordable (added cost on the slope at 8 times): a fragment shader without `discard`, so that
  the card drops what is hidden before it is shaded (1.26 to 0.96 ms); the plants come before the ground, which is dearer to shade and which they hide (0.77); and what hardly changes over a blade, the tones of the meadow, the clouds' shade,
  the haze and where snow lies, is worked out once a corner and not once a pixel (0.34, and in snow another 0.22).
- `groundcover::cover` asks once a chunk whether it is near a beach, not for each of 1,480 spots. It places the same plants (2,764 chunks compared, ten stretches of coast among them) in 34 to 60% of the time away from the coast. The
  plants without a scope gain as much.

**Cost** (RTX 5080, 3840x2160, 4x MSAA, old and new drawing by turns in one run, medians of 110 to 810 undisturbed frames each; the meadow as of `master` `24c7b4ec`, the others as of `6686872e`):

| View | Times | GPU before, scene / frame, ms | Now | Triangles of plants |
|---|---|---|---|---|
| Open meadow, uphill, nothing but grass (the dearest found among 45 random places) | 4 | 4.01 / 5.56 | 4.75 / 6.32 | 0.9 M |
| | 6 | 3.91 / 5.20 | 4.87 / 6.20 | 1.2 M |
| | 8 | 4.04 / 5.07 | 4.95 / 6.03 | 1.2 M |
| The same in the rain | 4 | 4.18 / 7.74 | 4.87 / 8.52 | 0.9 M |
| | 6 | 4.08 / 6.44 | 5.04 / 7.48 | 1.2 M |
| | 8 | 4.20 / 5.21 | 5.17 / 6.23 | 1.2 M |
| The same in snow | 4 | 4.20 / 7.69 | 4.92 / 8.51 | 0.9 M |
| | 6 | 4.05 / 6.40 | 5.06 / 7.47 | 1.2 M |
| | 8 | 4.17 / 5.15 | 5.18 / 6.20 | 1.2 M |
| A slope with trees | 4 | 3.93 / 5.48 | 4.24 / 5.81 | 0.9 M |
| | 8 | 3.83 / 4.82 | 4.17 / 5.19 | 0.9 M |
| In a wood with ferns | 4 | 4.76 / 6.39 | 5.00 / 6.65 | 1.0 M |
| | 8 | 4.34 / 5.49 | 4.84 / 6.00 | 1.3 M |

In a storm, in a blizzard and at night it is much the same: in the open meadow the frame takes 0.7 to 1.1 ms more. (In rain and snow the march through the thick clouds takes up to 2.7 ms
of the frame, with the grass and without.) Fires and lamps are dearer in the grass than on the ground, as every pixel asks each of them: with 8 of them at night the meadow takes 0.8 to 1.2 ms
more, with 48, the most there can be, 1.5 to 2.4. (Street lamps do not burn in survival.) Should that ever be too much, their light can be worked out once a corner too.

For the 400 frames in which the plants are made the main thread needs 0.8 to 1.2 ms more a frame. After that no frame is long because of them: in four rounds of raising the scope, zooming, turning and lowering it no moment was dear in each.

**What it does not do.** Beyond 440 m the ground is bare, as it was. Blades glitter more than bare ground: with the view turning a pixel a frame, 58, 68 and 87 of 1000 pixels of the open meadow change by more than 30 of 255 from one frame to
the next at 4, 6 and 8 times (27, 19 and 19 before; the grass on foot 42); on the slope with trees it is as before (all under a clear sky). Like the plants on foot, they throw no shadows. Under full snow a
meadow was plain white where the plants ended. Now blades stick out of the snow there as they do near by, so it is greyer through the scope than on foot.

**In play** whoever lies in a meadow is harder to find through the scope than on bare ground: of bodies in the grass 90 to 215 m away it hides a third to four fifths, of those who stand less than a tenth. That holds for the player alone.
Computer players and zombies see as far as before, whatever grows there.

Without a scope, over iron sights too, the pictures have the same bits as before: 1,020 frames of 15 walks on the RTX 5080, in a storm, in rain, in snow and at night among them, and 105 frames
in worlds without an island.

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
  hazels too. Fallen trunks with stubs of branches are part of the chunk's mesh. A walker goes through all of these; a car flattens the undergrowth and the wild bushes (`brush.rs`, `destruction.md`).
- **Beyond the chunks** one shape, a flat one of four rings and a top that turns to the camera, takes the outline of its species in `tree_forest.glsl`. A record's fourth number holds the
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
