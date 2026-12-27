// grove - the branching trees of a chunk (Pal::forest, docs/design/forest.md): which spots hold one, how tall it is, which of eztree.rs's
// shapes it has and what it looks like. A chunk only lists them; the Vulkan example draws the lists. The distant forest (farforest.rs) takes the
// same chance, kind and height from here. Without Pal::forest `chance`, `style` and `air_room` are the plain trees' rules.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::airfield::Airfield;
use worldgen::biome::{DESERT, SWAMP};
use worldgen::colour::{mix3, Look, Rgb};
use worldgen::edits;
use worldgen::hash::{roll, unit, Seed};
use worldgen::noise::{smooth, vnoise2};
use worldgen::relief;
use worldgen::trees::{tree_style, tree_style_of, TreeStyle, AUTUMN, LEAFY, PINE, TREE_BASE_HEIGHT};

use crate::eztree::{self, TreeMesh, ALDER, ASPEN, BIRCH, LEAF_REACH, OAK, SPECIES, SPRUCE, TIMBER};
use crate::foliage;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_TRUNK};
use crate::scatter::{tree_chance, AIR_CLEAR};

pub const TALLEST: f64 = 1020.0; // game units: the most the record of a stand-in can say (farforest.rs)
pub const DENSEST: f64 = 0.72; // the highest chance there is
const TALLER_WOOD: f64 = 3.0; // than the plain tree of the same spot, in a forest chunk
const TALLER_OPEN: f64 = 2.7;
const HIGH_WOOD: f64 = 1.48; // how much taller still the trees are in the middle of a high wood, 23 to 30 m
const GHOST_BLADES: usize = 1200;
// By species, in eztree.rs's order (Scots pine, oak, spruce, birch, alder, aspen, timber spruce, hazel): the height against the plain tree's, the two colours a
// crown is between (sRGB) and the bark's. Muted on purpose: a wood of the Polish or Belarusian plain in late summer, not a jungle.
const TALL: [f64; SPECIES] = [1.10, 0.92, 1.12, 0.98, 0.88, 1.02, 1.12, 1.0];
const CROWNS: [[u32; 2]; SPECIES] = [[0x4c6648, 0x6d8258], [0x54683a, 0x74814a], [0x34503c, 0x4d6a4a], [0x6f8650, 0x93a066], [0x40573a, 0x5a6f46], [0x74866a, 0x949f7c], [0x3b5440, 0x55704e], [0x5a6e40, 0x7f8f56]];
const BARKS: [u32; SPECIES] = [0xb07046, 0x685a4a, 0x624e3e, 0xd6d2c8, 0x544c42, 0x969884, 0x6a5848, 0x6e6252];
// and the same crown dried out: rust-red needles, yellow birches, brown oaks
const DRIED: [[u32; 2]; SPECIES] = [[0x8a6038, 0xa87c4a], [0x7c5c34, 0x9c7a44], [0x74462c, 0x96643c], [0xa88c40, 0xc4a854], [0x7a6438, 0x968048], [0xa89448, 0xc0ac64], [0x74462c, 0x96643c], [0x8c7a40, 0xac9654]];
const BONE: u32 = 0x8d857a; // the wood of a dead tree
const DAMP: f64 = 1500.0; // alders are found this far (45 m) from a lake's shore, most of them close to the water
const AIR_ROOM: f64 = 1300.0; // nothing this tall stands nearer than 39 m to a runway, an apron or a track

// One tree: its foot (x and y local to the chunk) and height in game units, how much wider than its shape it is, its shape, its turn
// (256ths of a circle) and the colours of its crown and its trunk.
#[derive(Clone, Copy)]
pub struct GroveTree {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub height: f32,
    pub spread: f32,
    pub species: u8,
    pub variant: u8,
    pub turn: u8,
    pub leaf: Color,
    pub bark: Color,
    pub thin: f32, // the share of its leaves it still has: 0 is a dead tree
}

pub struct Grove {
    pub trees: Vec<GroveTree>,
    pub under: Vec<GroveTree>, // the undergrowth: bushes and young trees, drawn only near the camera and without stand-ins
    pub low: f32, // the lowest foot and the highest top, game units
    pub high: f32,
}

impl Grove {
    pub fn empty() -> Grove {
        Grove { trees: Vec::new(), under: Vec::new(), low: 0.0, high: 0.0 }
    }

    pub fn add(&mut self, t: GroveTree) {
        self.reach(&t);
        self.trees.push(t);
    }

    pub fn add_under(&mut self, t: GroveTree) {
        self.reach(&t);
        self.under.push(t);
    }

    fn reach(&mut self, t: &GroveTree) {
        if self.trees.is_empty() && self.under.is_empty() {
            self.low = t.h;
            self.high = t.h + t.height;
        }
        self.low = self.low.min(t.h);
        self.high = self.high.max(t.h + t.height);
    }
}

// The share of the spots that hold a tree (scatter.rs: tree_chance).
pub fn chance(pal: &Pal, forest: bool, bi: i32, x: f64, y: f64) -> f64 {
    if !pal.forest || !forest || bi == DESERT {
        return tree_chance(forest, bi);
    }
    if bi == SWAMP {
        return 0.6;
    }
    // tall trees stand farther apart, and the sky shows between their crowns
    DENSEST * (1.0 - 0.24 * high_wood(x, y))
}

// How far a tree keeps from an airfield's surfaces.
pub fn air_room(pal: &Pal) -> f64 {
    if pal.forest {
        AIR_ROOM
    } else {
        AIR_CLEAR
    }
}

// Which of eztree.rs's species stands at a point. Only from what a chunk and a distant tile know alike (the place, the biome, the chunk's
// forest flag, the mountain layer, and `depth`, worldgen's lakes_depth there), so that a tree and its stand-in are one species. Scots pine
// makes most of a wood, in stands of some hundred metres with birch, oak and aspen between them; spruce takes over up the mountains
// and alder on wet ground. In the open stand the trees that seed themselves there.
pub fn species(seed: &Seed, forest: bool, bi: i32, depth: f64, x: f64, y: f64) -> usize {
    let r = unit(x, y, 9);
    let q = unit(x, y, 10);
    if bi == SWAMP {
        return if r < 0.62 { ALDER } else if r < 0.88 { BIRCH } else { eztree::PINE };
    }
    if depth > -DAMP && r < 0.85 * (1.0 + depth.min(0.0) / DAMP).sqrt() {
        return ALDER;
    }
    if seed.relief && r < smooth(((relief::height(seed, x, y) - 900.0) / 2200.0).max(0.0).min(1.0)) {
        return SPRUCE;
    }
    if !forest {
        return if q < 0.36 { BIRCH } else if q < 0.62 { OAK } else if q < 0.80 { eztree::PINE } else if q < 0.92 { ASPEN } else { SPRUCE };
    }
    if q < conifers(x, y) {
        // the odd spruce among the pines, and stands where spruce leads. In a high wood they have grown up side by side and are bare below
        let high = high_wood(x, y);
        let dark = ((vnoise2(x / 2600.0, y / 2600.0, 92) - 0.52 + 0.14 * high) * (2.5 + 1.5 * high)).max(0.04 + 0.08 * high).min(0.55 + 0.33 * high);
        if unit(x, y, 11) >= dark {
            return eztree::PINE;
        }
        return if unit(x, y, 13) < high && !young(x, y, high) { TIMBER } else { SPRUCE };
    }
    // the leafy part: birch, oak or aspen lead by turns
    let lead = vnoise2(x / 2300.0, y / 2300.0, 93);
    let pick = unit(x, y, 11);
    if pick < 0.15 {
        ALDER
    } else if pick < 0.15 + 0.85 * smooth(((lead - 0.30) / 0.36).max(0.0).min(1.0)) {
        if unit(x, y, 12) < 0.78 { BIRCH } else { ASPEN }
    } else {
        OAK
    }
}

// The share of pine and spruce in a wood at a place: stands of some hundred metres.
fn conifers(x: f64, y: f64) -> f64 {
    ((vnoise2(x / 5200.0, y / 5200.0, 91) - 0.5) * 3.4 + 0.66).max(0.08).min(0.95)
}

// How much of a high wood a place in a forest is, 0 to 1: the old conifer stands, where the trees are tall, of one age and bare for half
// their height, so that one sees far between the trunks.
pub fn high_wood(x: f64, y: f64) -> f64 {
    smooth(((conifers(x, y) - 0.48) / 0.27).max(0.0).min(1.0))
}

// Whether the tree at a point is a young one: one in six, and few in a high wood.
fn young(x: f64, y: f64, high: f64) -> bool {
    unit(x, y, 7) < 0.167 - 0.127 * high
}

// The species of a tree an edit file asks for: its names are the plain trees'.
pub fn placed_species(variant: u8, x: f64, y: f64) -> usize {
    if variant == edits::TREE_CYPRESS {
        return ALDER; // a swamp's tree
    }
    if variant as i32 == PINE {
        return eztree::PINE;
    }
    let r = unit(x, y, 9);
    if r < 0.45 { OAK } else if r < 0.85 { BIRCH } else { ASPEN }
}

// The kind and proportions of the tree at a point, whose species is `kind` (it counts only with Pal::forest).
pub fn style(pal: &Pal, x: f64, y: f64, height_scale: f64, kind: usize) -> TreeStyle {
    if !pal.forest {
        return tree_style(x, y, height_scale);
    }
    let plain = if kind == eztree::PINE || kind == SPRUCE || kind == TIMBER { PINE } else { LEAFY };
    let mut t = tree_style_of(x, y, height_scale, plain);
    let high = if height_scale > 1.0 { high_wood(x, y) } else { 0.0 };
    if high > 0.0 {
        // of one age: nearer to the mean of 1 than the plain tree's 0.75 to 1.25
        let roll = t.height / (TREE_BASE_HEIGHT * height_scale);
        let k = (1.0 + (HIGH_WOOD - 1.0) * high) * (1.0 + (roll - 1.0) * (1.0 - 0.45 * high)) / roll;
        t.height *= k;
        t.trunk_h *= k;
        t.trunk_r *= k;
        t.canopy_r *= k;
    }
    grown(pal, t, x, y, height_scale, kind, high)
}

// A placed tree at its natural height: `ts` as it is without Pal::forest.
pub fn raised(pal: &Pal, ts: TreeStyle, x: f64, y: f64, height_scale: f64, kind: usize) -> TreeStyle {
    grown(pal, ts, x, y, height_scale, kind, 0.0)
}

fn grown(pal: &Pal, ts: TreeStyle, x: f64, y: f64, height_scale: f64, kind: usize, high: f64) -> TreeStyle {
    if !pal.forest {
        return ts;
    }
    let mut k = TALL[kind] * if height_scale > 1.0 { TALLER_WOOD } else { TALLER_OPEN };
    if young(x, y, high) {
        k *= 0.30 + 0.25 * unit(x, y, 8);
    }
    let mut t = ts;
    t.height *= k;
    t.trunk_h *= k;
    t.trunk_r *= k;
    t.canopy_r *= k;
    t
}

// The same tree where the aeroplanes climb out over it and come in: kept low there.
pub fn lowered(pal: &Pal, ts: TreeStyle, air: &Vec<Airfield>, x: f64, y: f64) -> TreeStyle {
    let mut t = ts;
    if !pal.forest {
        return t;
    }
    for a in air.iter() {
        let k = a.treetop(x, y) / t.height;
        if k < 1.0 {
            t.height *= k;
            t.trunk_h *= k;
            t.trunk_r *= k;
            t.canopy_r *= k;
        }
    }
    t
}

// How much wider than its shape a tree is.
pub fn spread_of(ts: &TreeStyle) -> f64 {
    // canopy_r is 0.26 to 0.36 of the height by the tree's own roll
    let k = ((ts.canopy_r / ts.height - 0.26) * 10.0).max(0.0).min(1.0);
    0.86 + 0.32 * k
}

// How far a tree has dried out: 0 green, up to 1, and 2 for a dead one without leaves. A few anywhere, more of them in patches some 80 m
// across, where the bark beetle has been at the spruces or the ground is dry. By the numbers its looks are hashed from, so that a tree and
// its stand-in agree.
fn dried(pal: &Pal, kind: usize, gx: i32, gy: i32) -> f64 {
    if !pal.forest {
        return 0.0;
    }
    let patch = smooth(((vnoise2((gx as f64) / 13.0, (gy as f64) / 13.0, 96) - 0.60) / 0.20).max(0.0).min(1.0));
    let (some, more) = if kind == SPRUCE || kind == TIMBER { (0.05, 0.55) } else if kind == eztree::PINE { (0.03, 0.16) } else { (0.09, 0.30) };
    let share = some + more * patch;
    let r = roll(gx, gy, 115) / share;
    if r >= 1.0 {
        return 0.0;
    }
    let dead = if kind == SPRUCE || kind == TIMBER || kind == eztree::PINE { 0.22 } else { 0.10 };
    if r < dead && kind != eztree::HAZEL {
        return 2.0;
    }
    0.45 + 0.55 * roll(gx, gy, 116)
}

// The colour of the ground in a wood (linear), `c0` without it: brown needles under the conifers, old leaves and moss under the others.
// `wood` is the share of forest there; the far map (`fine` off) takes the mean of the patches.
pub fn floor(look: &Look, x: f64, y: f64, c0: Rgb, wood: f64, fine: bool) -> Rgb {
    let w = smooth(((wood - 0.12) / 0.38).max(0.0).min(1.0));
    if w <= 0.0 {
        return c0;
    }
    let high = high_wood(x, y);
    let bare = if fine { smooth(((vnoise2(x / 430.0, y / 430.0, 94) - 0.24) / 0.34).max(0.0).min(1.0)) } else { 0.75 };
    // the needles are redder and darker than the leaves
    let tone = mix3(look.litter[1], look.litter[0], if fine { 0.6 * vnoise2(x / 170.0, y / 170.0, 97) } else { 0.3 });
    let dim = 0.34 - 0.08 * high;
    let tone = [tone[0] * dim, tone[1] * dim * (0.80 - 0.08 * high), tone[2] * dim];
    // (what still grows there is in the shade: moss, not a meadow)
    let k = 1.0 - 0.60 * w;
    let moss = [c0[0] * k, c0[1] * k, c0[2] * k];
    mix3(moss, tone, w * (0.58 + 0.12 * high + 0.30 * bare).min(0.96))
}

// The colour of a crown: the same for a tree and its stand-in.
pub fn crown_colour(pal: &Pal, ts: &TreeStyle, kind: usize, gx: i32, gy: i32) -> Color {
    let r = roll(gx, gy, 111);
    let base = if ts.kind == AUTUMN {
        foliage::mixed(pal.autumn[0], pal.autumn[1], r) // only where an edit file asks for one
    } else {
        foliage::mixed(pal.hex(CROWNS[kind][0]), pal.hex(CROWNS[kind][1]), 0.15 + 0.7 * r)
    };
    let dry = dried(pal, kind, gx, gy);
    if dry > 1.0 {
        return pal.hex(BONE).scaled((0.7 + 0.2 * r) as f32);
    }
    let base = foliage::mixed(base, foliage::mixed(pal.hex(DRIED[kind][0]), pal.hex(DRIED[kind][1]), r), dry);
    foliage::hued(base.scaled((0.90 + 0.10 * ts.tint) as f32), gx, gy)
}

// The tree with its foot at (lx, ly) in its chunk on ground of height h; (gx, gy) are the numbers its looks are hashed from, `th` its
// height as drawn.
pub fn tree(pal: &Pal, ts: &TreeStyle, kind: usize, th: f64, lx: f64, ly: f64, h: f64, gx: i32, gy: i32) -> GroveTree {
    tree_with(pal, ts, kind, th, lx, ly, h, gx, gy, crown_colour(pal, ts, kind, gx, gy))
}

// The same with the colour of its leaves (crown_colour), for a caller that has it.
pub fn tree_with(pal: &Pal, ts: &TreeStyle, kind: usize, th: f64, lx: f64, ly: f64, h: f64, gx: i32, gy: i32, leaf: Color) -> GroveTree {
    let dry = dried(pal, kind, gx, gy);
    let wood = if dry > 1.0 { foliage::mixed(pal.hex(BARKS[kind]), pal.hex(BONE), 0.6) } else { pal.hex(BARKS[kind]) };
    GroveTree {
        x: lx as f32,
        y: ly as f32,
        h: h as f32,
        height: th as f32,
        spread: spread_of(ts) as f32,
        species: kind as u8,
        variant: ((roll(gx, gy, 113) * (eztree::VARIANTS as f64)) as usize).min(eztree::VARIANTS - 1) as u8,
        turn: (roll(gx, gy, 114) * 255.0) as u8,
        leaf: leaf,
        bark: wood.scaled((0.86 + 0.28 * roll(gx, gy, 112)) as f32),
        thin: if dry > 1.0 { 0.0 } else { (1.0 - 0.60 * dry) as f32 },
    }
}

// A bush of the open country or a swamp.
pub fn lone_bush(pal: &Pal, x: f64, y: f64, lx: f64, ly: f64, h: f64, gx: i32, gy: i32) -> GroveTree {
    let size = 50.0 + 70.0 * roll(gx, gy, 55);
    let mut ts = tree_style_of(x, y, 1.0, LEAFY);
    ts.canopy_r *= size / ts.height;
    ts.height = size;
    tree(pal, &ts, eztree::HAZEL, size, lx, ly, h - 0.13 * size, gx, gy)
}

// A plant of the undergrowth, `size` high, in a wood at (x, y) whose numbers are (gx, gy): hazel and young birches under the leafy trees, young
// spruces in the conifer stands.
pub fn undergrowth(pal: &Pal, swamp: bool, x: f64, y: f64, lx: f64, ly: f64, h: f64, gx: i32, gy: i32) -> GroveTree {
    let r = roll(gx, gy, 118);
    let high = high_wood(x, y);
    let needles = 0.18 + 0.50 * high;
    let s = roll(gx, gy, 119);
    let (kind, size) = if swamp {
        (if r < 0.5 { ALDER } else { eztree::HAZEL }, 60.0 + 90.0 * s)
    } else if r < needles {
        (SPRUCE, 34.0 + 130.0 * s * s)
    } else if r < needles + (1.0 - needles) * 0.70 {
        (eztree::HAZEL, 55.0 + 80.0 * s)
    } else {
        (BIRCH, 70.0 + 130.0 * s)
    };
    // (a hazel's stems part a little above its foot, which is why that is in the ground)
    let h = if kind == eztree::HAZEL { h - 0.13 * size } else { h };
    let mut ts = tree_style_of(x, y, 1.0, if kind == SPRUCE { PINE } else { LEAFY });
    ts.canopy_r *= size / ts.height;
    ts.height = size;
    tree(pal, &ts, kind, size, lx, ly, h, gx, gy)
}

// What stops a walker (the trunk) and an aeroplane (the crown too) at that tree, whose foot is at (x, y) in the world.
pub fn obstacle(t: &GroveTree, x: f64, y: f64) -> Obstacle {
    let s = t.species as usize;
    let height = t.height as f64;
    let h = t.h as f64;
    let mut o = Obstacle::circle(KIND_TRUNK, x, y, (eztree::TRUNK_R[s] * height).max(4.0), h - 4.0, h + height * 0.5);
    o.crown_r = eztree::CROWN_R[s] * (t.spread as f64) * height * 0.9;
    o.crown_z0 = h + eztree::CROWN_BASE[s] * height;
    o.crown_top = h + height;
    o
}

// The shapes that `ghost` has needed so far: one takes milliseconds to grow, and the ghost is drawn anew wherever the pointer moves.
pub struct Shapes {
    grown: Vec<(u8, u8, TreeMesh)>,
}

impl Shapes {
    pub fn new() -> Shapes {
        Shapes { grown: Vec::new() }
    }

    fn of(&mut self, species: u8, variant: u8) -> &TreeMesh {
        let mut at = self.grown.len();
        for i in 0..self.grown.len() {
            if self.grown[i].0 == species && self.grown[i].1 == variant {
                at = i;
            }
        }
        if at == self.grown.len() {
            self.grown.push((species, variant, eztree::tree(species as usize, variant as usize)));
        }
        &self.grown[at].2
    }
}

// The tree as plain triangles, for the thing in the hand of edit mode: the middle bark and fewer, larger blades, as grove.vert draws a
// tree some way off.
pub fn ghost(b: &mut Batch, shapes: &mut Shapes, t: &GroveTree) {
    let shape = shapes.of(t.species, t.variant);
    let a = (t.turn as f32) * (6.2831853 / 256.0);
    let (c, s) = (cos(a), sin(a));
    let size = t.height * 0.01;
    let foot = Vec3::new(t.x * 0.01, t.h * 0.01, t.y * 0.01);
    let place = |p: Vec3| {
        let (x, z) = (p.x * t.spread, p.z * t.spread);
        foot + Vec3::new(x * c + z * s, p.y, z * c - x * s) * size
    };
    b.mat = MAT_PLAIN;
    let bark = &shape.bark[1];
    for k in 0..(bark.len() / 3) {
        let v = &bark[k * 3..k * 3 + 3];
        b.add_tri_pts(place(v[0].pos), place(v[1].pos), place(v[2].pos), toned(t.bark, v[0].color));
    }
    let blades = shape.leaves.len() / 6;
    let n = (((blades.min(GHOST_BLADES)) as f32) * t.thin) as usize;
    if n == 0 {
        return;
    }
    let larger = 1.0 + 0.5 * (((blades as f32) / (n as f32)).sqrt() - 1.0);
    let reach = LEAF_REACH * larger * size;
    for k in 0..(n * 2) {
        let v = &shape.leaves[k * 3..k * 3 + 3];
        let corner = |i: usize| {
            let q = v[i].color;
            let d = |c: u8| (c as f32) / 127.5 - 1.0;
            let (x, z) = (d(q[0]), d(q[2]));
            place(v[i].pos) + Vec3::new(x * c + z * s, d(q[1]), z * c - x * s) * reach
        };
        let (p, q, r) = (corner(0), corner(1), corner(2));
        let col = t.leaf.scaled((v[0].color[3] as f32) / 200.0);
        b.add_tri_pts(p, q, r, col);
        b.add_tri_pts(p, r, q, col); // see-through things are drawn from the front only, and a blade has two
    }
}

// The bark's colour by a corner's factor (200 is 1), channel by channel: a pine's trunk is grey below and orange above.
fn toned(c: Color, by: [u8; 4]) -> Color {
    let t = |a: u8, b: u8| ((a as u32) * (b as u32) / 200).min(255) as u8;
    Color::rgb(t(c.r, by[0]), t(c.g, by[1]), t(c.b, by[2]))
}
