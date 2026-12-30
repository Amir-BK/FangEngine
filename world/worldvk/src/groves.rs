// groves - the branching trees of the richer look on the GPU (docs/design/forest.md). The shapes (worldlib's eztree.rs) are uploaded once.
// Every frame the trees the chunks list (worldlib's grove.rs) are sorted into lists that share a shape and about a level of detail, one
// draw each: how many of its blades a tree keeps falls with the square of its distance, and the shader fades the surplus out, so that nothing
// pops. The shadow maps have lists of their own, with only as many blades as their texels can show.
//
// The two wide shadow maps cover hundreds of metres and thousands of trees, and little of that changes from one frame to the next: their
// lists are made anew every REUSE frames (and when the chunk under the camera changes, which moves the origin) and drawn again in between.
//
// Through a scope a distance counts only as much as it looks (trees.rs, `sight`), and all the trees of the picture are put aside first: then it is known
// how finely they can be drawn for SCOPE_TRIANGLES (`affordable`). That goes by what is in view alone, not by the time a frame takes.
//
// The felled trees (worldlib's logs.rs) are drawn here too, with the same shapes turned about their foot (timberdraw.rs): into every list of
// every frame, as they move, and none of them is kept with the wide shadow maps' lists.
//
// With FANG_VK_TIMING=1 it prints every 200 frames
// what the lists cost and hold.

use fang::math::{cos, sin, Vec3};
use fangvk::gpu::{Gpu, GroveDraw, MeshId};
use fangvk::mesh::{corners_once, GroveInstance, Vertex};
use worldlib::eztree::{self, TreeMesh, Vert, BARKS, LEAF_REACH, SPECIES, VARIANTS};
use worldlib::farforest::TILE_GU;
use worldlib::game::Game;
use worldlib::grove::GroveTree;

use crate::offline;
use crate::timberdraw::{Shown, Timber};
use crate::trees::{sight, Edge, TreeField};

const SHAPES: usize = SPECIES * VARIANTS;
const STEPS: usize = 9; // lists by the share of the blades kept: more than 1/2, more than 1/4 ...
const PARTS: usize = STEPS + BARKS + 1; // of a shape: its lists of leaves, those of its bark, and one of the leaflets
const LEAFLETS: usize = STEPS + BARKS;
// The parts in the order in which they are drawn, the nearest trees' first, so that near leaves and trunks hide what is behind them before that is shaded.
const TURN: [usize; PARTS] = [LEAFLETS, STEPS, 0, 1, STEPS + 1, 2, 3, 4, 5, STEPS + 2, 6, 7, 8];
const LISTS: usize = SHAPES * PARTS;
const MAPS: usize = 4;
const LASTING: usize = 2; // shadow maps from this one on keep their lists for REUSE frames
const REUSE: u64 = 4;
const CAST_TILES: i32 = 6; // the widest map's corner is no farther than so many tiles (330 units to a side)
const DRIFT: f32 = 4.0; // units the map may move meanwhile: so much farther out are trees taken in
const ROOM: usize = 200000; // records of a frame
// All of a tree's blades are drawn up to this many of its heights from the eye.
const FULL: f32 = 2.8;
const WHOLE: f32 = 4.0 / 3.0; // the share kept at which no blade is shrinking (grove.vert)
// Near the eye a blade is a spray of leaflets: all of a tree up to so many heights from it, none from so many.
const FINE: f32 = 1.2;
const COARSE: f32 = 1.8;
const SPRAY: usize = 5; // leaflets of a blade
const LEAFLET_WIDE: [f32; SPECIES] = [0.14, 0.44, 0.16, 0.60, 0.72, 0.80, 0.16, 0.80]; // to their length: needles, oak, needles, birch, alder, aspen, needles, hazel
const TALLEST: f32 = 10.2; // no tree is widened to be taller than this (tree_forest.glsl)
const UNDER: [f32; 2] = [50.0, 70.0]; // the undergrowth is whole up to 150 m from the eye and gone at 210 m (renderer units)
const SHRUB: [f32; 2] = [10.0, 22.0]; // up to 30 m from the eye it has the leaves of a plant twice as near, from 66 m on no more than a tree (renderer units)
const UNDER_MOST: f32 = 140.0; // magnified it reaches farther, at most this far: chunks beyond 440 m have none (World::detail)
const FEWEST: f32 = 30.0; // blades of the farthest tree
const BARK_NEAR: f32 = 4.0; // heights from the eye up to which the bark has every twig, and then its larger branches
const BARK_MIDDLE: f32 = 22.0;
const BARK_THIN: f32 = 0.35; // over the last share of the way to a coarser bark the branches that it is without get thinner, down to nothing
// Through a scope the trees are as fine as about so many triangles allow, a wood seen from inside without one; and none has more than so many times
// the leaves that it has when one stands so near that it looks as large.
const SCOPE_TRIANGLES: f32 = 5.0e6;
const FINEST: f32 = 8.0;
const SIZES: usize = 96; // classes of the trees by their size in the picture, four to a doubling
const SIZE_FROM: u32 = 111 << 2; // of a number's bits from the 21st on: 2^-16
const BARK_TRIANGLES: [f32; BARKS] = [3000.0, 550.0, 60.0]; // of the shapes, about
// Of a tree in each shadow map: how many blades, and which bark (BARKS: none).
const MAP_BLADES: [f32; MAPS] = [1600.0, 420.0, 60.0, 24.0];
const MAP_BARK: [usize; MAPS] = [1, 1, 2, BARKS];

// The lists of one wide shadow map, and what they were made for.
struct Kept {
    lists: Vec<List>,
    home: (i64, i64),
    frame: u64, // 0: never made
    defer: bool, // shifted by <= 1 chunk on the previous frame: rebuild on the next
}

// A tree in the picture through a scope, until it is known how finely it can be drawn: its record without the share of its leaves (form[3]: how thin
// it is), and the share of them that a tree that looks as large has without a scope (more than 1: all, and leaflets).
struct Waiting {
    rec: GroveInstance,
    shape: usize,
    size: f32,
    whole: f32, // as put() has it; less than 0: a felled tree, which is only counted here
}

struct Shape {
    bark: [MeshId; BARKS],
    bark_verts: [u32; BARKS],
    leaves: MeshId,
    blades: u32,
    fine: MeshId,
    roots: (f32, f32), // the lowest and the highest that a blade or one of its leaflets is rooted, in 250ths of the tree's height (grove.vert)
}

// Trees that share a draw, and the largest share of the blades among them.
struct List {
    trees: Vec<GroveInstance>,
    keep: f32,
}

pub struct Groves {
    shapes: Vec<Shape>,
    lists: Vec<List>,
    beyond: Vec<List>, // the trees past the chunks: two for each shape, those with the fewest blades and those with more
    waiting: Vec<Waiting>,
    more: f32, // how many times the leaves of `size` the last picture through a scope had
    kept: Vec<Kept>,
    frame: u64,
    picture: u64, // triangles in the last frame's picture
    timing: bool,
    us: [u64; 2], // of the frames since the last line: all of them, and the worst
    pub drawn: usize, // trees in the last frame's view
    felled: (bool, u64), // whether there was any felled tree in the last frame, and the stamp of them then
    pub wood: Vec<(u8, u8, TreeMesh)>, // each species' and variant's shape without its leaves, for timberdraw.rs, which takes the list
}

pub fn vertices(from: &Vec<Vert>, out: &mut Vec<Vertex>) {
    out.clear();
    for v in from.iter() {
        let mut q = Vertex::new(v.pos, v.normal, fang::color::Color::rgb(v.color[0], v.color[1], v.color[2]));
        q.color[3] = v.color[3];
        q.normal[3] = v.mat as i8;
        out.push(q);
    }
}

fn shape_of(t: &GroveTree) -> usize {
    (t.species as usize) * VARIANTS + (t.variant as usize)
}

// A tree with its foot there, all of it (form[3]: how thin it is).
fn record(t: &GroveTree, foot: Vec3) -> GroveInstance {
    let a = (t.turn as f32) * (6.2831853 / 256.0);
    GroveInstance { foot: [foot.x, foot.y, foot.z, t.height * 0.01], form: [cos(a), sin(a), t.spread, t.thin], leaf: [t.leaf.r, t.leaf.g, t.leaf.b, 255], bark: [t.bark.r, t.bark.g, t.bark.b, 255] }
}

// How far a corner of a blade is from its root (tree heights), and the bytes that say so.
fn corner(v: &Vert) -> Vec3 {
    let d = |c: u8| ((c as f32) / 127.5 - 1.0) * LEAF_REACH;
    Vec3::new(d(v.color[0]), d(v.color[1]), d(v.color[2]))
}

fn reach_byte(v: f32) -> u8 {
    ((v / LEAF_REACH * 0.5 + 0.5) * 255.0 + 0.5).max(0.0).min(255.0) as u8
}

// A pine's blades half as wide: they stand for needles, not for leaves.
fn slimmer(blades: &Vec<Vert>, out: &mut Vec<Vertex>) {
    for k in 0..(blades.len() / 6) {
        let mut tip = Vec3::ZERO;
        for j in 0..6 {
            let c = corner(&blades[k * 6 + j]);
            if c.length_sq() > tip.length_sq() {
                tip = c;
            }
        }
        let along = tip.normalized();
        for j in 0..6 {
            let c = corner(&blades[k * 6 + j]);
            let on = along * c.dot(along);
            let q = on + (c - on) * 0.5;
            let v = &mut out[k * 6 + j];
            v.color[0] = reach_byte(q.x);
            v.color[1] = reach_byte(q.y);
            v.color[2] = reach_byte(q.z);
        }
    }
}

// The blades as sprays: along each one's middle leaflets to the left and the right in turn and one at its tip, `wide` times as wide as long.
fn leaflets(blades: &Vec<Vert>, wide: f32, out: &mut Vec<Vertex>) {
    out.clear();
    for k in 0..(blades.len() / 6) {
        let six = &blades[k * 6..k * 6 + 6];
        // the tip is the corner farthest from the root, the side the one farthest from the line to it
        let mut tip = Vec3::ZERO;
        for v in six.iter() {
            let c = corner(v);
            if c.length_sq() > tip.length_sq() {
                tip = c;
            }
        }
        let along = tip.normalized();
        let mut side = Vec3::ZERO;
        for v in six.iter() {
            let c = corner(v);
            let s = c - along * c.dot(along);
            if s.length_sq() > side.length_sq() {
                side = s;
            }
        }
        side = side.normalized();
        let length = tip.length();
        let n = six[0].normal;
        for j in 0..SPRAY {
            let end = j + 1 == SPRAY;
            let hand = if end { 0.0 } else if j % 2 == 0 { 1.0 } else { -1.0 };
            let t = 0.10 + 0.16 * (j as f32);
            let dir = (along * if end { 1.0 } else { 0.72 } + side * (hand * 0.80) + n * (0.16 * ((k + j) % 3) as f32 - 0.16)).normalized();
            let l = length * (0.52 - 0.03 * (j as f32));
            let across = dir.cross(n).normalized() * (l * wide * 0.5);
            let root = six[0].pos + along * (length * t);
            let mid = dir * (l * 0.42);
            let shade = ((six[0].color[3] as f32) * (0.90 + 0.05 * ((k * 3 + j * 2) % 5) as f32)).min(255.0) as u8;
            for c in [Vec3::ZERO, mid + across, dir * l, Vec3::ZERO, dir * l, mid - across] {
                let mut q = Vertex::new(root, n, fang::color::Color::rgb(reach_byte(c.x), reach_byte(c.y), reach_byte(c.z)));
                q.color[3] = shade;
                q.normal[3] = six[0].mat as i8;
                out.push(q);
            }
        }
    }
}

// Blades of six corners (two triangles that share the root and the tip) as four vertices and six indices each, in the blades' order: grove.vert counts
// four to a blade, and the first so many blades are still a fair sample of the crown.
fn four_a_blade(six: &Vec<Vertex>) -> (Vec<Vertex>, Vec<u32>) {
    let mut four = Vec::new();
    let mut index = Vec::new();
    for k in 0..(six.len() / 6) {
        let n = four.len() as u32;
        for j in [0usize, 1, 2, 5] {
            four.push(six[k * 6 + j]);
        }
        for j in [0u32, 1, 2, 0, 2, 3] {
            index.push(n + j);
        }
    }
    (four, index)
}

// The share of the trees that stand at a distance (tree_forest.glsl has the same).
fn forest_kept(far: f32) -> f32 {
    let at = [(0.9f32, 1.13f32), (1.3, 0.70), (2.3, 0.50), (3.8, 0.35)];
    let km = far * 0.003;
    let mut k = at[0].1;
    for i in 0..3 {
        let t = ((km - at[i].0) / (at[i + 1].0 - at[i].0)).max(0.0).min(1.0);
        k += (at[i + 1].1 - k) * t;
    }
    k
}

// The bark of a tree `away` of its heights from the eye, and the girth of the branches that the next one is without.
fn bark_at(away: f32) -> (usize, f32) {
    let bark = if away < BARK_NEAR { 0 } else if away < BARK_MIDDLE { 1 } else { 2 };
    let next = if bark == 0 { BARK_NEAR } else { BARK_MIDDLE };
    (bark, if bark < 2 { ((next - away) / (BARK_THIN * next)).max(0.0).min(1.0) } else { 1.0 })
}

// The share of a tree `away` of its heights from the eye that is leaflets.
fn fine_at(away: f32) -> f32 {
    ((COARSE - away) / (COARSE - FINE)).max(0.0).min(1.0)
}

fn step_of(keep: f32) -> usize {
    let mut k = 0;
    let mut top = 0.5f32;
    while k + 1 < STEPS && keep <= top {
        top *= 0.5;
        k += 1;
    }
    k
}

fn empty_lists() -> Vec<List> {
    let mut lists = Vec::new();
    for _k in 0..LISTS {
        lists.push(List { trees: Vec::new(), keep: 0.0 });
    }
    lists
}

impl Groves {
    pub fn new(gpu: &mut Gpu) -> Result<Groves, String> {
        let mut shapes = Vec::new();
        let mut wood = Vec::new();
        let mut verts: Vec<Vertex> = Vec::new();
        for s in 0..SPECIES {
            for v in 0..VARIANTS {
                let t = eztree::tree(s, v);
                let mut shape = Shape { bark: [0 as MeshId; BARKS], bark_verts: [0u32; BARKS], leaves: 0, fine: 0, blades: (t.leaves.len() / 6) as u32, roots: (1000.0, -1000.0) };
                for k in 0..BARKS {
                    vertices(&t.bark[k], &mut verts);
                    let (once, index) = corners_once(&verts);
                    shape.bark[k] = gpu.upload_shape(&once, &index)?;
                    shape.bark_verts[k] = verts.len() as u32;
                }
                vertices(&t.leaves, &mut verts);
                if s == eztree::PINE || s == eztree::SPRUCE || s == eztree::TIMBER {
                    slimmer(&t.leaves, &mut verts);
                }
                let (four, index) = four_a_blade(&verts);
                shape.leaves = gpu.upload_shape(&four, &index)?;
                leaflets(&t.leaves, LEAFLET_WIDE[s], &mut verts);
                for q in t.leaves.iter() {
                    shape.roots = (shape.roots.0.min(q.pos.y * 250.0), shape.roots.1.max(q.pos.y * 250.0));
                }
                for q in verts.iter() {
                    shape.roots = (shape.roots.0.min(q.pos[1] * 250.0), shape.roots.1.max(q.pos[1] * 250.0));
                }
                let (four, index) = four_a_blade(&verts);
                shape.fine = gpu.upload_shape(&four, &index)?;
                shapes.push(shape);
                wood.push((s as u8, v as u8, TreeMesh { bark: t.bark, leaves: Vec::new(), trunk: t.trunk }));
            }
        }
        gpu.grove_reserve(if offline::on() { offline::TREES } else { ROOM })?;
        let mut kept = Vec::new();
        for _m in LASTING..MAPS {
            kept.push(Kept { lists: empty_lists(), home: (0, 0), frame: 0, defer: false });
        }
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let mut beyond = Vec::new();
        for _k in 0..(2 * SHAPES) {
            beyond.push(List { trees: Vec::new(), keep: 0.0 });
        }
        Ok(Groves { beyond: beyond, shapes: shapes, lists: empty_lists(), waiting: Vec::new(), more: 1.0, kept: kept, frame: 0, picture: 0, timing: timing, us: [0, 0], drawn: 0, felled: (false, 0), wood: wood })
    }

    // `whole`: 1, or less where it gives way to its stand-in; `twigs`: the girth of the branches that the next bark is without.
    fn put(&mut self, t: &GroveTree, foot: Vec3, keep: f32, bark: usize, twigs: f32, fine: f32, whole: f32) {
        let mut r = record(t, foot);
        r.form[3] *= keep;
        r.bark[3] = (twigs * 255.0) as u8;
        self.sort(r, shape_of(t), bark, fine, whole);
    }

    // Puts a tree into the lists of its shape: its bark, and its leaves by the share it keeps (form[3]; a dead tree has none).
    fn sort(&mut self, mut r: GroveInstance, shape: usize, bark: usize, fine: f32, whole: f32) {
        r.leaf[3] = (whole * 255.0) as u8;
        if bark < BARKS {
            self.lists[shape * PARTS + STEPS + bark].trees.push(r);
        }
        let keep = r.form[3];
        if keep <= 0.0 {
            return;
        }
        if fine > 0.0 {
            r.leaf[3] = (fine * whole * 255.0) as u8;
            self.lists[shape * PARTS + LEAFLETS].trees.push(r);
        }
        if fine < 1.0 {
            r.leaf[3] = ((1.0 - fine) * whole * 255.0) as u8;
            let l = &mut self.lists[shape * PARTS + step_of(keep)];
            l.keep = l.keep.max(keep);
            l.trees.push(r);
        }
    }

    // How many times the leaves that go with their size the waiting trees can have for SCOPE_TRIANGLES: FINEST, or fewer (less than 1 too, and then the
    // bark and the leaflets are those of a smaller tree). It changes evenly with what is in view, so that nothing pops.
    fn affordable(&self) -> f32 {
        let mut trees = [0.0f32; SIZES];
        let mut blades = [0.0f32; SIZES];
        for w in self.waiting.iter() {
            let k = ((w.size.to_bits() >> 21).max(SIZE_FROM) - SIZE_FROM).min(SIZES as u32 - 1) as usize;
            trees[k] += 1.0;
            blades[k] += self.shapes[w.shape].blades as f32 * w.rec.form[3];
        }
        let cost = |more: f32| -> f32 {
            let mut sum = 0.0;
            for k in 0..SIZES {
                if trees[k] > 0.0 {
                    let size = f32::from_bits(((SIZE_FROM + k as u32) << 21) | (1 << 20));
                    let away = FULL / (size * more.min(1.0)).sqrt();
                    let fine = fine_at(away);
                    let leaves = (size * more * blades[k]).max(FEWEST * more.max(1.0) * trees[k]).min(blades[k]);
                    sum += 2.0 * (fine * (SPRAY as f32) * blades[k] + (1.0 - fine) * leaves) + BARK_TRIANGLES[bark_at(away).0] * trees[k];
                }
            }
            sum
        };
        let mut more = FINEST;
        let mut dear = cost(more);
        while dear > SCOPE_TRIANGLES && more > 0.01 {
            let half = cost(0.5 * more);
            if half <= SCOPE_TRIANGLES {
                return 0.5 * more * (1.0 + (SCOPE_TRIANGLES - half) / (dear - half));
            }
            more *= 0.5;
            dear = half;
        }
        more
    }

    // Puts the waiting trees into the lists, as fine as they can be.
    fn sort_waiting(&mut self) {
        let more = self.affordable();
        let mut waiting = std::mem::take(&mut self.waiting);
        for w in waiting.iter() {
            if w.whole < 0.0 {
                continue;
            }
            let away = FULL / (w.size * more.min(1.0)).sqrt();
            let (bark, twigs) = bark_at(away);
            let mut rec = w.rec;
            rec.form[3] *= (w.size * more).max(FEWEST * more.max(1.0) / self.shapes[w.shape].blades as f32).min(WHOLE);
            rec.bark[3] = (twigs * 255.0) as u8;
            self.sort(rec, w.shape, bark, fine_at(away), w.whole);
        }
        waiting.clear();
        self.waiting = waiting;
        self.more = more;
    }

    // As put() does for a tree that stands, for the felled one `s`: the leaves of each run of lengths that are there, and the bark unless it
    // has one of its own.
    fn put_log(&mut self, s: &Shown, keep: f32, bark: usize, twigs: f32, fine: f32) {
        let t = &s.tree;
        let p = &s.pose;
        let shape = (t.species as usize) * VARIANTS + (t.variant as usize);
        let mut r = GroveInstance {
            foot: [p.foot.x, p.foot.y, p.foot.z, -p.height],
            form: [p.form[0], p.form[1], t.spread, p.plain],
            leaf: [p.cut, p.widest, p.ground, 255],
            bark: [t.bark.r, t.bark.g, t.bark.b, (twigs * 255.0) as u8],
        };
        if bark < BARKS && !s.own {
            self.lists[shape * PARTS + STEPS + bark].trees.push(r);
        }
        if t.thin <= 0.0 {
            return;
        }
        let keep = keep * t.thin;
        r.form[3] = keep;
        r.leaf = [t.leaf.r, t.leaf.g, t.leaf.b, 255];
        let roots = self.shapes[shape].roots;
        for run in s.runs.iter() {
            // (a part that has none of the crown: its blades would all be worked through for nothing)
            if (run.1 as f32) <= roots.0 || (run.0 as f32) > roots.1 {
                continue;
            }
            r.bark = [run.0, run.1, p.ground, 0];
            if fine > 0.0 {
                r.leaf[3] = (fine * 255.0) as u8;
                self.lists[shape * PARTS + LEAFLETS].trees.push(r);
            }
            if fine < 1.0 {
                r.leaf[3] = ((1.0 - fine) * 255.0) as u8;
                let l = &mut self.lists[shape * PARTS + step_of(keep)];
                l.keep = l.keep.max(keep);
                l.trees.push(r);
            }
        }
    }

    // Draws (or casts) one mesh that a felled tree has for itself, with its record.
    fn own(&mut self, gpu: &mut Gpu, mesh: (MeshId, u32), record: GroveInstance, time: f32, map: Option<usize>) {
        if let Some(first) = gpu.grove_load(&[record]) {
            let d = GroveDraw { shape: mesh.0, verts: mesh.1, blades: 0, first: first, count: 1, time: time };
            match map {
                None => {
                    gpu.grove_draw(&d);
                    self.picture += (d.verts / 3) as u64;
                }
                Some(m) => gpu.grove_cast(&d, m),
            }
        }
    }

    // Through a scope the felled trees wait with the others, but only to be counted: logs() draws them, after sort_waiting.
    fn count_logs(&mut self, gpu: &Gpu, timber: &Timber, eye: Vec3, sight: f32) {
        for s in timber.shown.iter() {
            if s.runs.is_empty() || !gpu.in_view(s.mid, s.reach) {
                continue;
            }
            let near = FULL / ((s.mid - eye).length() * sight / s.pose.height).max(0.01);
            let rec = GroveInstance { foot: [0.0; 4], form: [0.0, 0.0, 0.0, s.tree.thin], leaf: [0; 4], bark: [0; 4] };
            self.waiting.push(Waiting { rec: rec, shape: shape_of(&s.tree), size: near * near, whole: -1.0 });
        }
    }

    // The felled trees, into pass `pass` of the frame (0 the picture, then the shadow maps).
    fn logs(&mut self, gpu: &mut Gpu, timber: &Timber, eye: Vec3, sight: f32, farther: f32, time: f32, pass: usize) {
        self.clear();
        let map = if pass == 0 { None } else { Some(pass - 1) };
        let seen = |gpu: &Gpu, c: Vec3, r: f32| if pass == 0 { gpu.in_view(c, r) } else { gpu.in_shadow_map(pass - 1, c, r) };
        for s in timber.shown.iter() {
            let t = s.tree;
            let height = s.pose.height;
            // the stump stands as the tree did
            if let Some(m) = s.stump {
                if seen(gpu, s.stand.foot, 0.2 * height) {
                    let a = (t.turn as f32) * (6.2831853 / 256.0);
                    let f = s.stand.foot;
                    let record = GroveInstance { foot: [f.x, f.y, f.z, height], form: [cos(a), sin(a), t.spread, 0.0], leaf: [t.leaf.r, t.leaf.g, t.leaf.b, 255], bark: [t.bark.r, t.bark.g, t.bark.b, 255] };
                    self.own(gpu, m, record, time, map);
                }
            }
            if s.runs.is_empty() {
                continue;
            }
            let c = s.mid;
            if !seen(gpu, c, s.reach) {
                continue;
            }
            let blades = self.shapes[(t.species as usize) * VARIANTS + (t.variant as usize)].blades as f32;
            let (keep, bark, twigs, fine) = if pass > 0 {
                ((MAP_BLADES[pass - 1] / blades).min(1.0), MAP_BARK[pass - 1], 1.0, 0.0)
            } else {
                let away = ((c - eye).length() * sight / (height * farther)).max(0.01);
                let near = FULL / away;
                self.drawn += 1;
                // (through a scope as fine as those that stand: sort_waiting)
                let more = if sight < 1.0 { self.more } else { 1.0 };
                let away = if more < 1.0 { away / more.sqrt() } else { away };
                let (bark, twigs) = bark_at(away);
                ((near * near * more).max(FEWEST * more.max(1.0) / blades).min(WHOLE), bark, twigs, fine_at(away))
            };
            self.put_log(s, keep, bark, twigs, fine);
            if let Some(m) = s.bark {
                if bark < BARKS {
                    let p = &s.pose;
                    let record = GroveInstance { foot: [p.foot.x, p.foot.y, p.foot.z, -height], form: [p.form[0], p.form[1], t.spread, p.plain], leaf: [p.cut, p.widest, p.ground, 255], bark: [t.bark.r, t.bark.g, t.bark.b, 255] };
                    self.own(gpu, m, record, time, map);
                }
            }
        }
        self.send(gpu, time, map);
    }

    // Adds the trees beyond the chunks (as gather_beyond has them) to the lists of shadow map `map`, so that they shade each other and the far
    // ground there, and the chunks' edge moves without a trace.
    fn cast_beyond(&mut self, gpu: &Gpu, game: &Game, field: &TreeField, edge: &Edge, eye: Vec3, map: usize, slack: f32) {
        if field.leaf_edge(edge).end <= edge.end {
            return;
        }
        let side = (TILE_GU * 0.01) as f32;
        let at = |e: f32, o: f64| (((e as f64) * 100.0 + o) / TILE_GU).floor() as i32;
        let (tx, ty) = (at(eye.x, game.ox), at(eye.z, game.oy));
        for j in -CAST_TILES..(CAST_TILES + 1) {
            for i in -CAST_TILES..(CAST_TILES + 1) {
                let (wood, corner, low, high) = match field.wood(game, tx + i, ty + j) {
                    Some(w) => w,
                    None => continue,
                };
                let half = (high - low) * 0.5 + 6.0;
                let r = (side * side * 0.5 + half * half).sqrt() + 4.0;
                if !gpu.in_shadow_map(map, Vec3::new(corner.x + side * 0.5, low + half, corner.z + side * 0.5), r + slack) {
                    continue;
                }
                for t in wood.iter() {
                    let foot = Vec3::new(corner.x + t.rec.foot[0], t.rec.foot[1], corner.z + t.rec.foot[2]);
                    let (ax, az) = (foot.x - eye.x, foot.z - eye.z);
                    let come = (((ax * ax + az * az).sqrt() - edge.end + edge.wide) / (0.6 * edge.wide)).min(1.0);
                    let height = t.rec.foot[3];
                    if come <= 0.0 || !gpu.in_shadow_map(map, Vec3::new(foot.x, foot.y + 0.5 * height, foot.z), 0.68 * height + slack) {
                        continue;
                    }
                    let shape = t.shape as usize;
                    let keep = (offline::farther(game).min(3.0) * MAP_BLADES[map] / self.shapes[shape].blades as f32).min(1.0) * t.rec.form[3]; // (a dead tree has no leaves: 0)
                    let mut rec = t.rec;
                    rec.foot = [foot.x, foot.y, foot.z, height];
                    rec.form[3] = keep;
                    rec.leaf[3] = (come * come * (3.0 - 2.0 * come) * 255.0) as u8;
                    if MAP_BARK[map] < BARKS {
                        self.lists[shape * PARTS + STEPS + MAP_BARK[map]].trees.push(rec);
                    }
                    let l = &mut self.lists[shape * PARTS + step_of(keep)];
                    l.keep = l.keep.max(keep);
                    l.trees.push(rec);
                }
            }
        }
    }

    // Sends the lists to the GPU, draws them (or, with `map`, casts their shadows into that map).
    fn send(&mut self, gpu: &mut Gpu, time: f32, map: Option<usize>) {
        for n in 0..LISTS {
            let part = TURN[n / SHAPES];
            let k = n % SHAPES * PARTS + part;
            if self.lists[k].trees.is_empty() {
                continue;
            }
            let shape = &self.shapes[k / PARTS];
            if let Some(first) = gpu.grove_load(&self.lists[k].trees) {
                let count = self.lists[k].trees.len() as u32;
                let mut d = GroveDraw { shape: shape.leaves, verts: 0, blades: shape.blades, first: first, count: count, time: time };
                if part < STEPS {
                    d.verts = (((shape.blades as f32) * self.lists[k].keep).ceil() as u32).min(shape.blades) * 6;
                } else if part == LEAFLETS {
                    d.shape = shape.fine;
                    d.blades = shape.blades * (SPRAY as u32);
                    d.verts = d.blades * 6;
                } else {
                    d.shape = shape.bark[part - STEPS];
                    d.blades = 0;
                    d.verts = shape.bark_verts[part - STEPS];
                }
                match map {
                    None => {
                        gpu.grove_draw(&d);
                        self.picture += (d.verts / 3) as u64 * count as u64;
                    }
                    Some(m) => gpu.grove_cast(&d, m),
                }
            }
        }
    }

    fn clear(&mut self) {
        for l in self.lists.iter_mut() {
            l.trees.clear();
            l.keep = 0.0;
        }
    }

    // The trees beyond the chunks (trees.rs keeps them by tile), with the bark and leaves that the chunks' own have where they end at `edge`, up to
    // where the smooth shapes take over: the same tree in the same place, so the edge of the chunks' trees is not seen. The farther, the fewer
    // and the wider they are, as the smooth ones (tree_forest.glsl: `forest_kept` and below it). They go into lists of their own, which send_beyond
    // draws; through a scope (`sight` less than 1) they wait with the chunks' trees.
    fn gather_beyond(&mut self, gpu: &Gpu, game: &Game, field: &TreeField, edge: &Edge, eye: Vec3, sight: f32) {
        let far = field.leaf_edge(edge);
        if far.end <= edge.end {
            return;
        }
        let side = (TILE_GU * 0.01) as f32;
        let at = |e: f32, o: f64| (((e as f64) * 100.0 + o) / TILE_GU).floor() as i32;
        let reach = (far.end / side).ceil() as i32;
        let (tx, ty) = (at(eye.x, game.ox), at(eye.z, game.oy));
        for j in -reach..(reach + 1) {
            for i in -reach..(reach + 1) {
                let (wood, corner, low, high) = match field.wood(game, tx + i, ty + j) {
                    Some(w) => w,
                    None => continue,
                };
                let half = (high - low) * 0.5 + 6.0;
                let r = (side * side * 0.5 + half * half).sqrt() + 4.0;
                if !gpu.in_view(Vec3::new(corner.x + side * 0.5, low + half, corner.z + side * 0.5), r) {
                    continue;
                }
                for t in wood.iter() {
                    let foot = Vec3::new(corner.x + t.rec.foot[0], t.rec.foot[1], corner.z + t.rec.foot[2]);
                    let (ax, az) = (foot.x - eye.x, foot.z - eye.z);
                    let away = (ax * ax + az * az).sqrt();
                    let come = ((away - edge.end + edge.wide) / (0.6 * edge.wide)).min(1.0);
                    let go = (((away - far.end + far.wide) / far.wide - 0.4) / 0.6).max(0.0);
                    if come <= 0.0 || go >= 1.0 {
                        continue;
                    }
                    let kept = forest_kept(away);
                    let stay = ((kept - t.rank) / (0.12 * kept)).min(1.0);
                    if stay <= 0.0 {
                        continue;
                    }
                    let height = t.rec.foot[3];
                    let wider = (1.0 / (kept * 0.94).sqrt()).max(1.0);
                    let tall = (height * wider.sqrt()).min(height.max(TALLEST));
                    let c = Vec3::new(foot.x, foot.y + 0.5 * tall, foot.z);
                    if !gpu.in_view(c, 0.68 * height * wider) {
                        continue;
                    }
                    let shape = t.shape as usize;
                    let blades = self.shapes[shape].blades as f32;
                    let near = offline::farther(game) * FULL * height / ((c - eye).length().max(0.01) * sight);
                    let whole = come * come * (3.0 - 2.0 * come) * (1.0 - go * go * (3.0 - 2.0 * go));
                    let mut rec = t.rec;
                    rec.foot = [foot.x, foot.y, foot.z, tall * stay];
                    rec.form[2] *= height * wider / tall;
                    self.drawn += 1;
                    if sight < 1.0 {
                        self.waiting.push(Waiting { rec: rec, shape: shape, size: near * near, whole: whole });
                        continue;
                    }
                    let keep = (near * near).max(FEWEST / blades).min(WHOLE);
                    rec.form[3] = keep * t.rec.form[3]; // (dried trees have fewer leaves, dead ones none)
                    rec.leaf[3] = (whole * 255.0) as u8;
                    let l = &mut self.beyond[shape * 2 + if keep * blades > 1.2 * FEWEST { 1 } else { 0 }];
                    l.keep = l.keep.max(keep);
                    l.trees.push(rec);
                }
            }
        }
    }

    fn send_beyond(&mut self, gpu: &mut Gpu, time: f32) {
        for k in 0..self.beyond.len() {
            let l = &self.beyond[k];
            if l.trees.is_empty() {
                continue;
            }
            let shape = &self.shapes[k / 2];
            if let Some(first) = gpu.grove_load(&l.trees) {
                let count = l.trees.len() as u32;
                let verts = (((shape.blades as f32) * l.keep).ceil() as u32).min(shape.blades) * 6;
                let mut d = GroveDraw { shape: shape.leaves, verts: verts, blades: shape.blades, first: first, count: count, time: time };
                gpu.grove_draw(&d);
                d.shape = shape.bark[BARKS - 1];
                d.blades = 0;
                d.verts = shape.bark_verts[BARKS - 1];
                gpu.grove_draw(&d);
                self.picture += ((verts + d.verts) / 3) as u64 * count as u64;
            }
        }
    }

    // The trees of the `chunks` (counted from the camera's, near to far: so the trees of a list are about in that order too), up to `edge` if there are
    // stand-ins beyond it.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, chunks: &Vec<(i32, i32)>, edge: Option<Edge>, field: Option<&TreeField>, timber: &Timber) {
        let mut eye = game.cam_pos;
        if let Some(e) = edge {
            eye.z -= e.shift;
        }
        let time = (game.seconds - (game.seconds / 3600.0).floor() * 3600.0) as f32;
        let sight = sight(game);
        let farther = offline::farther(game);
        let casts = farther.min(3.0);
        if !gpu.look_on() {
            return; // a frame that measures distances (FANG_VK_RANGE): nothing here would be drawn, and the lists it kept would be empty
        }
        let start = std::time::Instant::now();
        self.drawn = 0;
        self.picture = 0;
        self.frame += 1;
        for l in self.beyond.iter_mut() {
            l.trees.clear();
            l.keep = 0.0;
        }
        let home = (game.ccx as i64, game.ccy as i64);
        let until = farther * (UNDER[1] / sight).min(UNDER_MOST);
        let seen_under = [UNDER[0] * (until / UNDER[1]), until];
        // a tree has been felled, or what is felled has changed: the lists that are kept still have it standing
        let logs = &game.world.logs;
        if (logs.any() || self.felled.0) && logs.stamp != self.felled.1 {
            for k in self.kept.iter_mut() {
                k.frame = 0;
            }
        }
        self.felled = (logs.any(), logs.stamp);
        // a chunk lists a tree that has just been felled until it is made again: its chunk, and where it stood in that
        let mut gone: Vec<(i32, i32, f32, f32)> = Vec::new();
        for l in logs.list.iter() {
            let (cx, cy) = ((l.x / 1000.0).floor() as i32, (l.y / 1000.0).floor() as i32);
            let (x, y) = ((l.x - (cx as f64) * 1000.0) as f32, (l.y - (cy as f64) * 1000.0) as f32);
            if let Some(i) = game.world.get(cx, cy) {
                if game.world.slots[i].grove.trees.iter().any(|t| (t.x - x).abs() < 0.5 && (t.y - y).abs() < 0.5) {
                    gone.push((cx, cy, x, y));
                }
            }
        }
        for pass in 0..(MAPS + 1) {
            let magnified = pass == 0 && sight < 1.0;
            if !timber.shown.is_empty() && !magnified {
                self.logs(gpu, timber, eye, sight, farther, time, pass);
            }
            let map = if pass == 0 { None } else { Some(pass - 1) };
            let lasting = pass > LASTING;
            let mut slack = 0.0f32;
            if lasting {
                let m = pass - 1 - LASTING;
                std::mem::swap(&mut self.lists, &mut self.kept[m].lists);
                let k = &mut self.kept[m];
                let same_home = k.home == home;
                let near_step = (home.0 - k.home.0).abs() <= 1 && (home.1 - k.home.1).abs() <= 1;
                // the maps take turns
                if k.frame != 0 && same_home && !k.defer && (self.frame + 2 * m as u64) % REUSE != 0 && !offline::on() {
                    self.send(gpu, time, map);
                    std::mem::swap(&mut self.lists, &mut self.kept[m].lists);
                    continue;
                }
                // on a single-chunk step, rebuild cascade 2 now and defer cascade 3 by one frame (within DRIFT slack)
                if m == 1 && k.frame != 0 && !same_home && !k.defer && near_step {
                    let sx = ((k.home.0 - home.0) as f32) * 10.0;
                    let sz = ((k.home.1 - home.1) as f32) * 10.0;
                    for l in self.lists.iter_mut() {
                        for t in l.trees.iter_mut() {
                            t.foot[0] += sx;
                            t.foot[2] += sz;
                        }
                    }
                    k.home = home;
                    k.defer = true;
                    self.send(gpu, time, map);
                    std::mem::swap(&mut self.lists, &mut self.kept[m].lists);
                    continue;
                }
                k.home = home;
                k.frame = self.frame;
                k.defer = false;
                slack = DRIFT;
            }
            self.clear();
            let thick = if pass == 0 { seen_under } else { [UNDER[0] * farther, UNDER[1] * farther] };
            let near = (thick[1] * 0.1).ceil() as i32 + 1;
            for &(dx, dy) in chunks.iter() {
                let i = match game.world.get(game.ccx + dx, game.ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let wood = &game.world.slots[i].grove;
                let low = if dx.abs() <= near && dy.abs() <= near && pass < 3 { wood.under.len() } else { 0 };
                if wood.trees.is_empty() && low == 0 {
                    continue;
                }
                let half = (wood.high - wood.low) * 0.005;
                let mid = Vec3::new((dx * 10) as f32 + 5.0, wood.low * 0.01 + half, (dy * 10) as f32 + 5.0);
                let far = (9.8f32 * 9.8 + half * half).sqrt(); // the chunk's corner and a crown's reach beyond it
                let seen = if pass == 0 { gpu.in_view(mid, far) } else { gpu.in_shadow_map(pass - 1, mid, far + slack) };
                if !seen {
                    continue;
                }
                for n in 0..(wood.trees.len() + low) {
                    let under = n >= wood.trees.len();
                    let t = if under { wood.under[n - wood.trees.len()] } else { wood.trees[n] };
                    if !under && gone.iter().any(|g| g.0 == game.ccx + dx && g.1 == game.ccy + dy && (t.x - g.2).abs() < 0.5 && (t.y - g.3).abs() < 0.5) {
                        continue;
                    }
                    let foot = Vec3::new((dx * 10) as f32 + t.x * 0.01, t.h * 0.01, (dy * 10) as f32 + t.y * 0.01);
                    let height = t.height * 0.01;
                    let c = Vec3::new(foot.x, foot.y + 0.5 * height, foot.z);
                    // the stand-in has nearly grown before the crown begins to go (tree_forest.glsl)
                    let mut whole = 1.0f32;
                    if under {
                        let (ax, az) = (foot.x - eye.x, foot.z - eye.z);
                        let t = ((ax * ax + az * az).sqrt() - thick[0]) / (thick[1] - thick[0]);
                        if t >= 1.0 {
                            continue;
                        }
                        let t = t.max(0.0);
                        whole = 1.0 - t * t * (3.0 - 2.0 * t);
                    } else if let Some(e) = edge {
                        let (ax, az) = (foot.x - eye.x, foot.z - eye.z);
                        let t = (((ax * ax + az * az).sqrt() - e.end + e.wide) / e.wide - 0.4) / 0.6;
                        if t >= 1.0 {
                            continue;
                        }
                        let t = t.max(0.0);
                        whole = 1.0 - t * t * (3.0 - 2.0 * t);
                    }
                    let blades = self.shapes[shape_of(&t)].blades as f32;
                    if pass > 0 {
                        if gpu.in_shadow_map(pass - 1, c, 0.68 * height + slack) {
                            self.put(&t, foot, (casts * MAP_BLADES[pass - 1] / blades).min(1.0), MAP_BARK[pass - 1], 1.0, 0.0, whole);
                        }
                        continue;
                    }
                    if !gpu.in_view(c, 0.68 * height) {
                        continue;
                    }
                    let mut away = ((c - eye).length() / height).max(0.01) * sight / farther;
                    if under {
                        // (a shrub is as many of its heights away as a tree across the road, and one still looks at it)
                        let t = (((c - eye).length() - SHRUB[0]) / (SHRUB[1] - SHRUB[0])).max(0.0).min(1.0);
                        away *= 0.45 + 0.55 * t;
                    }
                    let near = FULL / away;
                    self.drawn += 1;
                    if sight < 1.0 {
                        self.waiting.push(Waiting { rec: record(&t, foot), shape: shape_of(&t), size: near * near, whole: whole });
                        continue;
                    }
                    let keep = (near * near).max(FEWEST / blades).min(WHOLE);
                    let (bark, twigs) = bark_at(away);
                    self.put(&t, foot, keep, bark, twigs, fine_at(away), whole);
                }
            }
            if lasting {
                if let (Some(e), Some(f)) = (edge.as_ref(), field) {
                    self.cast_beyond(gpu, game, f, e, eye, pass - 1, slack);
                }
            }
            if pass == 0 {
                if let (Some(e), Some(f)) = (edge.as_ref(), field) {
                    self.gather_beyond(gpu, game, f, e, eye, sight);
                }
                if magnified {
                    self.count_logs(gpu, timber, eye, sight);
                    self.sort_waiting();
                }
            }
            self.send(gpu, time, map);
            if pass == 0 {
                self.send_beyond(gpu, time);
            }
            if magnified && !timber.shown.is_empty() {
                self.logs(gpu, timber, eye, sight, farther, time, pass);
            }
            if lasting {
                std::mem::swap(&mut self.lists, &mut self.kept[pass - 1 - LASTING].lists);
            }
        }
        if self.timing {
            let us = start.elapsed().as_micros() as u64;
            self.us = [self.us[0] + us, self.us[1].max(us)];
            if self.frame % 200 == 0 {
                eprintln!("worldvk: groves: {} us a frame (the worst {}), {} trees in view, {} records, {} thousand triangles in the picture{}", self.us[0] / 200, self.us[1], self.drawn, gpu.grove_used(), self.picture / 1000, if sight < 1.0 { format!(", {:.2} times the leaves", self.more) } else { String::new() });
                self.us = [0, 0];
            }
        }
    }
}
