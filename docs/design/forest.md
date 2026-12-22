# Forests of branching trees

`FANG_VK_FOREST=1` (needs `FANG_VK_LOOK=1`; off by default, and then every frame is what it was). Trees get real branches, thousands of
leaves and their natural size: 12 to 20 m in a forest, where the plain ones are 4 to 6.5 m. The branching follows EZ-Tree
(github.com/dgreenheck/ez-tree, MIT, Copyright (c) 2024 Daniel Greenheck), written again for Fang. None of its textures are used.

## One mesh a variant, drawn many times

A full tree has 10,000 to 20,000 triangles and 30,000 trees can stand within the chunk view, so no tree is baked into a chunk's mesh.
A few variants of each species are generated once at the start. A chunk only lists its trees (`Chunk::grove`), and each frame every tree
gets the detail its distance needs.

**Leaves thin out without a pop.** The leaves of a variant are one mesh whose blades are in random order, so the first n blades are a
fair sample of the crown for every n. A tree with share `keep` of its blades draws the first `keep * total`; the last quarter of those
are shrinking to nothing, and the rest are larger, so that the crown stays as full. `keep` falls with the square of the distance.
Bark has three meshes, swapped where the difference is hidden in the crown.

## The generator (`examples/worldlib/src/eztree.rs`)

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
  Broadleaf 6,000 to 8,000 blades, pine 7,000 to 9,000. Their order is a shuffle.

## Checks

`examples/eztreecheck`: the contract above for every variant, a hash of all of them, and pictures drawn by the software renderer.
