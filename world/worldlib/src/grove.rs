// grove - the branching trees of a chunk (Pal::forest, docs/design/forest.md): which spots hold one, how tall it is, which of eztree.rs's
// shapes it has and what it looks like. A chunk only lists them; the Vulkan example draws the lists. The distant forest (farforest.rs) takes the
// same chance, kind and height from here. Without Pal::forest `chance`, `style` and `air_room` are the plain trees' rules.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::airfield::Airfield;
use worldgen::biome::{DESERT, SWAMP};
use worldgen::hash::{mixed, roll, unit};
use worldgen::noise::vnoise2;
use worldgen::trees::{tree_style, tree_style_of, TreeStyle, AUTUMN, LEAFY, PINE};

use crate::eztree::{self, TreeMesh, LEAF_REACH};
use crate::foliage;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_TRUNK};
use crate::scatter::{tree_chance, AIR_CLEAR};

pub const TALLEST: f64 = 765.0; // game units: the most the record of a stand-in can say (farforest.rs)
pub const DENSEST: f64 = 0.72; // the highest chance there is
const TALLER_WOOD: f64 = 3.0; // than the plain tree of the same spot, in a forest chunk
const TALLER_OPEN: f64 = 2.7;
const GHOST_BLADES: usize = 1200;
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
}

pub struct Grove {
    pub trees: Vec<GroveTree>,
    pub low: f32, // the lowest foot and the highest top, game units
    pub high: f32,
}

impl Grove {
    pub fn empty() -> Grove {
        Grove { trees: Vec::new(), low: 0.0, high: 0.0 }
    }

    pub fn add(&mut self, t: GroveTree) {
        if self.trees.is_empty() {
            self.low = t.h;
            self.high = t.h + t.height;
        }
        self.low = self.low.min(t.h);
        self.high = self.high.max(t.h + t.height);
        self.trees.push(t);
    }
}

// The share of the spots that hold a tree (scatter.rs: tree_chance).
pub fn chance(pal: &Pal, forest: bool, bi: i32) -> f64 {
    if !pal.forest || !forest || bi == DESERT {
        return tree_chance(forest, bi);
    }
    if bi == SWAMP {
        return 0.6;
    }
    DENSEST
}

// How far a tree keeps from an airfield's surfaces.
pub fn air_room(pal: &Pal) -> f64 {
    if pal.forest {
        AIR_ROOM
    } else {
        AIR_CLEAR
    }
}

// The kind and proportions of the tree at a point. Broadleaf trees and pines stand in patches of some hundred metres, mixed where these meet.
pub fn style(pal: &Pal, x: f64, y: f64, height_scale: f64) -> TreeStyle {
    if !pal.forest {
        return tree_style(x, y, height_scale);
    }
    let patch = ((vnoise2(x / 5200.0, y / 5200.0, 91) - 0.5) * 3.2 + 0.55).max(0.10).min(0.92);
    let gold = if vnoise2(x / 3100.0, y / 3100.0, 92) > 0.66 { 0.30 } else { 0.03 };
    let kind = if mixed(x, y, 5) >= patch {
        PINE
    } else if mixed(x, y, 6) < gold {
        AUTUMN
    } else {
        LEAFY
    };
    raised(pal, tree_style_of(x, y, height_scale, kind), x, y, height_scale)
}

// The same tree at its natural height: `ts` as it is without Pal::forest. One in six is young.
pub fn raised(pal: &Pal, ts: TreeStyle, x: f64, y: f64, height_scale: f64) -> TreeStyle {
    if !pal.forest {
        return ts;
    }
    let mut k = if height_scale > 1.0 { TALLER_WOOD } else { TALLER_OPEN };
    if unit(x, y, 7) < 0.167 {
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
        let k = a.headroom(x, y) / t.height;
        if k < 1.0 {
            t.height *= k;
            t.trunk_h *= k;
            t.trunk_r *= k;
            t.canopy_r *= k;
        }
    }
    t
}

pub fn species_of(ts: &TreeStyle, swamp: bool) -> usize {
    if foliage::is_pine(ts, swamp) {
        eztree::PINE
    } else {
        eztree::BROAD
    }
}

// How much wider than its shape a tree is.
pub fn spread_of(ts: &TreeStyle, swamp: bool) -> f64 {
    // canopy_r is 0.26 to 0.36 of the height by the tree's own roll
    let k = ((ts.canopy_r / ts.height - 0.26) * 10.0).max(0.0).min(1.0);
    if species_of(ts, swamp) == eztree::PINE {
        0.86 + 0.34 * k
    } else {
        0.88 + 0.28 * k
    }
}

// The tree with its foot at (lx, ly) in its chunk on ground of height h; (gx, gy) are the numbers its looks are hashed from, `th` its
// height as drawn.
pub fn tree(pal: &Pal, ts: &TreeStyle, swamp: bool, th: f64, lx: f64, ly: f64, h: f64, gx: i32, gy: i32) -> GroveTree {
    let species = species_of(ts, swamp);
    let r = roll(gx, gy, 111);
    let base = if swamp {
        foliage::mixed(pal.cypress[0], pal.cypress[1], r)
    } else if species == eztree::PINE {
        foliage::mixed(pal.canopy[0], pal.canopy[2], 0.25 + 0.55 * r)
    } else if ts.kind == AUTUMN {
        foliage::mixed(pal.autumn[0], pal.autumn[1], r)
    } else {
        foliage::mixed(pal.leaf[0], pal.leaf[1], 0.8 * r)
    };
    let leaf = foliage::hued(base.scaled((0.90 + 0.10 * ts.tint) as f32), gx, gy);
    let wood = if swamp { pal.cypress_trunk } else { foliage::mixed(pal.trunk, Color::rgb(148, 132, 112), 0.62 + 0.33 * roll(gx, gy, 112)) };
    GroveTree {
        x: lx as f32,
        y: ly as f32,
        h: h as f32,
        height: th as f32,
        spread: spread_of(ts, swamp) as f32,
        species: species as u8,
        variant: ((roll(gx, gy, 113) * (eztree::VARIANTS as f64)) as usize).min(eztree::VARIANTS - 1) as u8,
        turn: (roll(gx, gy, 114) * 255.0) as u8,
        leaf: leaf,
        bark: wood,
    }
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
        b.add_tri_pts(place(v[0].pos), place(v[1].pos), place(v[2].pos), t.bark.scaled((v[0].color[0] as f32) / 200.0));
    }
    let blades = shape.leaves.len() / 6;
    let n = blades.min(GHOST_BLADES);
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
