# Forests of branching trees

Part of the richer look (`FANG_VK_LOOK=1`); `FANG_VK_FOREST=0` brings back its small plain trees, and then every frame is what it was. Trees get real branches, thousands of
leaves and their natural size: 12 to 20 m in a forest, where the plain ones are 4 to 6.5 m. The branching follows EZ-Tree
(github.com/dgreenheck/ez-tree, MIT, Copyright (c) 2024 Daniel Greenheck; the licence is in `THIRD-PARTY-NOTICES.md`), written again for Fang. None
of its textures are used. To see it: `tools\fly.cmd "FANG_VK_LOOK=1"`, then for instance `tp 1862500 28500` in the console (F1).

## One mesh a variant, drawn many times

A full tree has 10,000 to 20,000 triangles and 30,000 trees can stand within the chunk view, so no tree is baked into a chunk's mesh.
A few variants of each species are generated once at the start. A chunk only lists its trees (`Chunk::grove`), and each frame every tree
gets the detail its distance needs.

**Leaves thin out without a pop.** The leaves of a variant are one mesh whose blades are in random order, so the first n blades are a
fair sample of the crown for every n. A tree with share `keep` of its blades draws the first `keep * total`; the last quarter of those
are shrinking to nothing, and the rest are larger, so that the crown stays as full. `keep` falls with the square of the distance.
Bark has three meshes, swapped where the difference is hidden in the crown.

**Near leaves are leaflets.** A blade is about half a metre, right from a few tree heights away and cardboard overhead. Within one to two
heights each blade gives way to a spray of five leaflets made from it, one mesh shrinking while the other grows. A pine's blades are drawn at half
their width, since they stand for needles.

## The generator (`world/worldlib/src/eztree.rs`)

Pure: no Vulkan, no clock, the same result on every run and with both compilers.

```rust
pub const PINE: usize = 0;
pub const BROAD: usize = 1;                  // oak- and ash-like, also autumn trees and swamp cypresses
pub const SPECIES: usize = 2;
pub const VARIANTS: usize = 4;               // of each species
pub const CROWN_R: [f64; SPECIES] = [0.26, 0.36]; // the crown's radius as a share of the height
pub const CROWN_BASE: [f64; SPECIES] = [0.14, 0.30]; // where the crown begins, likewise
pub const TRUNK_R: [f64; SPECIES] = [0.016, 0.022];  // the trunk's radius at breast height, likewise
pub const LEAF_REACH: f32 = 0.06;            // the farthest a corner of a blade is from the blade's root
pub const BARKS: usize = 3;                  // levels of detail of the bark

pub struct TreeMesh {
    pub bark: [Vec<Vert>; BARKS],            // triangle lists
    pub leaves: Vec<Vert>,                   // six vertices (two triangles) a blade
}
#[derive(Clone, Copy)]
pub struct Vert { pub pos: Vec3, pub normal: Vec3, pub color: [u8; 4], pub mat: u8 }

pub fn tree(species: usize, variant: usize) -> TreeMesh;
```

- **Units.** The foot is at the origin, y is up, the top is at y = 1. The crown's radius (that of 95% of the blades) is `CROWN_R`.
- **Bark** (`MAT_BARK`): `pos` and a smooth unit normal pointing out of the branch; `color` a grey factor, 200 is 1.0. The trunk
  goes down to y = -0.03 and flares at the foot. Outward faces are counter-clockwise by (b - a) x (c - a).
  Triangles at most 6,000, 1,200 and 60.
- **Leaves** (`MAT_LEAF`): `pos` is the blade's root, the same for all six vertices. `color[0..3]` is the corner's offset from the root,
  each as `(offset / LEAF_REACH * 0.5 + 0.5) * 255`; `color[3]` is a shade, 200 is 1.0: darker inside the crown and under it, lighter
  at the top and outside, and a little random. `normal` is the direction from the crown's inside outwards, leaning up, with some
  jitter, and the same for the whole blade. A blade is a pointed leaf or a short spray of needles, folded a little along its middle.
  Broadleaf 6,000 to 8,000 blades, pine 7,000 to 9,000.
- **Order of the blades.** Every prefix covers the crown evenly, not only on average: the first 30 blades already outline it, without
  a hole or a lump (a stratified or farthest-first order for the first few hundred, a shuffle after them).
- Bark and leaves are separate meshes because the shader finds a blade's number in `gl_VertexIndex / 6`. Neither has a colour of its
  own: an instance brings the crown's and the trunk's.

## Drawing (`fangvk/src/gpu/grove.rs`, `fangvk/shaders/grove.vert`, `world/worldvk/src/groves.rs`)

- **Lists of a frame, not batches of a chunk.** Each frame `groves.rs` goes through the chunks' trees (a chunk's sphere first, then its
  trees), gives each tree its `keep` and bark level, and sorts them into lists by variant and by the power of two above `keep`. A list is one draw:
  its vertex count is that of the list's largest `keep`, the shader shrinks each tree's surplus blades. At most 8 variants x (9 steps for
  leaves + 3 for bark + 1 for leaflets) = 104 draws, however many chunks.
- **Record**, 40 bytes: foot and height (4 floats, renderer units), cos and sin of the turn, spread (a factor on x and z) and `keep`
  (4 floats), the crown's and the trunk's colour (4 bytes each). They go into a mapped buffer of the frame, as the crowd's do.
- **Push constants**: the scenery's 128 bytes; the fog colour's four floats carry the wind's time, the origin in the world (x, z) and
  the number of blades of the shape.
- **Shadows**: a pipeline of its own (`grove.vert` with `SHADOW`), and casters that name the maps they are for. Each of the four maps has its own list,
  with only as many blades as its texels can show. The lists of the two wide maps serve four frames each, taking turns, with a margin for how far
  the map moves meanwhile.
- **Light** (`look.frag`, material `CROWN`, which `grove.vert` gives the leaves): light falls through leaves and from one to the next, so
  the shaded side and the underside of a crown are deep green, not black.
- `FANG_VK_FOREST_LEAVES=k` keeps k times as many blades at every distance. `FANG_VK_TIMING=1` prints what the lists cost and hold.

**Cost** (the native Windows program, RTX 5080, 1920x1080, 4x MSAA, 24 chunks, hidden, three 4 s runs each, other programs using the GPU at the
same time): in a forest 6.3 ms a frame without it and 10.5 with it, above one 7.2 and 10.6, on a wooded hillside 6.5 and 10.2. The lists
take 0.2 to 0.6 ms of the CPU; the rest is the GPU's, most of it leaves in the picture near the camera and little of it shadows. The autopilot's circuit, a minute
of flight on a busy machine, twice: 13.7 and 7.7 ms on average without, 17.2 and 13.5 with.

**Edit mode.** The see-through tree in the hand is no part of a chunk, so `grove::ghost` builds it as plain triangles: the middle bark and
1200 blades. `world/editcheck` compares its foot and height with the tree that the click adds.

**Measuring.** The frames that show distances (`FANG_VK_RANGE`, so `tools/check-pop.sh`) are drawn without the look and so without these trees:
there a tree's pixels have the distance of what is behind it.

## The world

- **Switch**: `Pal::forest`, beside `Pal::rich`: `scatter.rs` and `farforest.rs` both have the palette. `tree_style` stays as it is;
  `worldlib/src/grove.rs` makes the tall style from it, and both go through that, so a tree and its stand-in agree.
- **Size**: about three times the plain height in a forest and 2.7 in the open, one in six a sapling. More of a forest's spots hold a tree,
  and broadleaf and pine stand in patches. No tree is above 765 units (23 m), the most a stand-in's record can say.
- **Beyond the chunks** a stand-in grows mostly in width where its band asks for a bigger one. One shape holds a pine and a round crown, and
  the lowest bit of a record's turn says which of the two `tree.vert` draws (the bit above it: a saguaro).
- **Airfields**: no tree within 39 m of a runway, an apron or a track, and beyond the runway's ends trees stay under a slope
  (`Airfield::headroom`), so an An-2 clears them on its climb-out: `aircheck relief forest` flies the circuits.
- **The floor**: under a tall wood stand ferns in drifts with thin grass between them (`groundcover::cover`).
- **Known limits.** Crowns stop aircraft, not walkers. `townprops.rs` still reckons with the plain trees when it looks for a free spot, so beside
  a town a tree may touch a fence. Falling into a crown is falling through it: there is nothing to climb.
- **Chunks** of both variants list their trees and draw none, so nothing changes at the edge of the detail; the swap to the stand-ins is
  at the edge of the chunk view. The sprays of leaves of the plain trees (`groundcover::crowns`) are left out.

## Checks

`world/eztreecheck`: the contract above for every variant, a hash of all of them, and pictures drawn by a small rasteriser of its own.
`world/treecheck` with the word `forest`: every tree of a chunk has its stand-in, and the other way round.
