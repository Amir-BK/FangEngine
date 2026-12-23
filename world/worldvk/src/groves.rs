// groves - the branching trees of the richer look on the GPU (docs/design/forest.md). The shapes (worldlib's eztree.rs) are uploaded once.
// Every frame the trees the chunks list (worldlib's grove.rs) are sorted into lists that share a shape and about a level of detail, one
// draw each: how many of its blades a tree keeps falls with the square of its distance, and the shader fades the surplus out, so that nothing
// pops. The shadow maps have lists of their own, with only as many blades as their texels can show.
//
// The two wide shadow maps cover hundreds of metres and thousands of trees, and little of that changes from one frame to the next: their
// lists are made anew every REUSE frames (and when the chunk under the camera changes, which moves the origin) and drawn again in between.
//
// FANG_VK_FOREST_LEAVES=k (default 1) keeps k times as many blades at every distance. With FANG_VK_TIMING=1 it prints every 200 frames
// what the lists cost and hold.

use fang::math::{cos, sin, Vec3};
use fangvk::gpu::{Gpu, GroveDraw, MeshId};
use fangvk::mesh::{GroveInstance, Vertex};
use worldlib::eztree::{self, Vert, BARKS, LEAF_REACH, SPECIES, VARIANTS};
use worldlib::game::Game;
use worldlib::grove::GroveTree;

use crate::trees::Edge;

const SHAPES: usize = SPECIES * VARIANTS;
const STEPS: usize = 9; // lists by the share of the blades kept: more than 1/2, more than 1/4 ...
const PARTS: usize = STEPS + BARKS + 1; // of a shape: its lists of leaves, those of its bark, and one of the leaflets
const LEAFLETS: usize = STEPS + BARKS;
const LISTS: usize = SHAPES * PARTS;
const MAPS: usize = 4;
const LASTING: usize = 2; // shadow maps from this one on keep their lists for REUSE frames
const REUSE: u64 = 4;
const DRIFT: f32 = 4.0; // units the map may move meanwhile: so much farther out are trees taken in
const ROOM: usize = 200000; // records of a frame
// All of a tree's blades are drawn up to this many of its heights from the eye.
const FULL: f32 = 2.8;
const WHOLE: f32 = 4.0 / 3.0; // the share kept at which no blade is shrinking (grove.vert)
// Near the eye a blade is a spray of leaflets: all of a tree up to so many heights from it, none from so many.
const FINE: f32 = 1.2;
const COARSE: f32 = 1.8;
const SPRAY: usize = 5; // leaflets of a blade
const LEAFLET_WIDE: [f32; SPECIES] = [0.14, 0.44, 0.16, 0.60, 0.72, 0.80]; // to their length: needles, oak, needles, birch, alder, aspen
const FEWEST: f32 = 30.0; // blades of the farthest tree
const BARK_NEAR: f32 = 4.0; // heights from the eye up to which the bark has every twig, and then its larger branches
const BARK_MIDDLE: f32 = 22.0;
const BARK_THIN: f32 = 0.35; // over the last share of the way to a coarser bark the branches that it is without get thinner, down to nothing
// Of a tree in each shadow map: how many blades, and which bark (BARKS: none).
const MAP_BLADES: [f32; MAPS] = [1600.0, 420.0, 60.0, 24.0];
const MAP_BARK: [usize; MAPS] = [1, 1, 2, BARKS];

// The lists of one wide shadow map, and what they were made for.
struct Kept {
    lists: Vec<List>,
    home: (i64, i64),
    frame: u64, // 0: never made
}

struct Shape {
    bark: [MeshId; BARKS],
    bark_verts: [u32; BARKS],
    leaves: MeshId,
    blades: u32,
    fine: MeshId,
}

// Trees that share a draw, and the largest share of the blades among them.
struct List {
    trees: Vec<GroveInstance>,
    keep: f32,
}

pub struct Groves {
    shapes: Vec<Shape>,
    lists: Vec<List>,
    leaves: f32,
    kept: Vec<Kept>,
    frame: u64,
    picture: u64, // triangles in the last frame's picture
    timing: bool,
    us: [u64; 2], // of the frames since the last line: all of them, and the worst
    pub drawn: usize, // trees in the last frame's view
}

fn vertices(from: &Vec<Vert>, out: &mut Vec<Vertex>) {
    out.clear();
    for v in from.iter() {
        let mut q = Vertex::new(v.pos, v.normal, fang::color::Color::rgb(v.color[0], v.color[1], v.color[2]));
        q.color[3] = v.color[3];
        q.normal[3] = v.mat as i8;
        out.push(q);
    }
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
        let mut verts: Vec<Vertex> = Vec::new();
        for s in 0..SPECIES {
            for v in 0..VARIANTS {
                let t = eztree::tree(s, v);
                let mut shape = Shape { bark: [0 as MeshId; BARKS], bark_verts: [0u32; BARKS], leaves: 0, fine: 0, blades: (t.leaves.len() / 6) as u32 };
                for k in 0..BARKS {
                    vertices(&t.bark[k], &mut verts);
                    shape.bark[k] = gpu.upload_mesh(&verts)?;
                    shape.bark_verts[k] = verts.len() as u32;
                }
                vertices(&t.leaves, &mut verts);
                if s == eztree::PINE || s == eztree::SPRUCE {
                    slimmer(&t.leaves, &mut verts);
                }
                shape.leaves = gpu.upload_mesh(&verts)?;
                leaflets(&t.leaves, LEAFLET_WIDE[s], &mut verts);
                shape.fine = gpu.upload_mesh(&verts)?;
                shapes.push(shape);
            }
        }
        gpu.grove_reserve(ROOM)?;
        let mut kept = Vec::new();
        for _m in LASTING..MAPS {
            kept.push(Kept { lists: empty_lists(), home: (0, 0), frame: 0 });
        }
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let mut leaves = 1.0f32;
        if let Ok(v) = std::env::var("FANG_VK_FOREST_LEAVES") {
            if let Ok(k) = v.trim().parse::<f32>() {
                leaves = k.max(0.05).min(20.0);
            }
        }
        Ok(Groves { shapes: shapes, lists: empty_lists(), leaves: leaves, kept: kept, frame: 0, picture: 0, timing: timing, us: [0, 0], drawn: 0 })
    }

    // `whole`: 1, or less where it gives way to its stand-in; `twigs`: the girth of the branches that the next bark is without.
    fn put(&mut self, t: &GroveTree, foot: Vec3, keep: f32, bark: usize, twigs: f32, fine: f32, whole: f32) {
        let a = (t.turn as f32) * (6.2831853 / 256.0);
        let shape = (t.species as usize) * VARIANTS + (t.variant as usize);
        let mut r = GroveInstance {
            foot: [foot.x, foot.y, foot.z, t.height * 0.01],
            form: [cos(a), sin(a), t.spread, keep],
            leaf: [t.leaf.r, t.leaf.g, t.leaf.b, (whole * 255.0) as u8],
            bark: [t.bark.r, t.bark.g, t.bark.b, (twigs * 255.0) as u8],
        };
        if bark < BARKS {
            self.lists[shape * PARTS + STEPS + bark].trees.push(r);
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

    // Sends the lists to the GPU, draws them (or, with `map`, casts their shadows into that map).
    fn send(&mut self, gpu: &mut Gpu, time: f32, map: Option<usize>) {
        for k in 0..LISTS {
            if self.lists[k].trees.is_empty() {
                continue;
            }
            let shape = &self.shapes[k / PARTS];
            let part = k % PARTS;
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

    // The trees of the chunks within `rad` of the camera's, up to `edge` if there are stand-ins beyond it.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, rad: i32, edge: Option<Edge>) {
        let mut eye = game.cam_pos;
        if let Some(e) = edge {
            eye.z -= e.shift;
        }
        let time = (game.seconds - (game.seconds / 3600.0).floor() * 3600.0) as f32;
        if !gpu.look_on() {
            return; // a frame that measures distances (FANG_VK_RANGE): nothing here would be drawn, and the lists it kept would be empty
        }
        let start = std::time::Instant::now();
        self.drawn = 0;
        self.picture = 0;
        self.frame += 1;
        let home = (game.ccx as i64, game.ccy as i64);
        for pass in 0..(MAPS + 1) {
            let map = if pass == 0 { None } else { Some(pass - 1) };
            let lasting = pass > LASTING;
            let mut slack = 0.0f32;
            if lasting {
                let m = pass - 1 - LASTING;
                std::mem::swap(&mut self.lists, &mut self.kept[m].lists);
                let k = &mut self.kept[m];
                // the maps take turns
                if k.frame != 0 && k.home == home && (self.frame + 2 * m as u64) % REUSE != 0 {
                    self.send(gpu, time, map);
                    std::mem::swap(&mut self.lists, &mut self.kept[m].lists);
                    continue;
                }
                k.home = home;
                k.frame = self.frame;
                slack = DRIFT;
            }
            self.clear();
            for dy in -rad..(rad + 1) {
                for dx in -rad..(rad + 1) {
                    let i = match game.world.get(game.ccx + dx, game.ccy + dy) {
                        Some(i) => i,
                        None => continue,
                    };
                    let wood = &game.world.slots[i].grove;
                    if wood.trees.is_empty() {
                        continue;
                    }
                    let half = (wood.high - wood.low) * 0.005;
                    let mid = Vec3::new((dx * 10) as f32 + 5.0, wood.low * 0.01 + half, (dy * 10) as f32 + 5.0);
                    let far = (9.8f32 * 9.8 + half * half).sqrt(); // the chunk's corner and a crown's reach beyond it
                    let seen = if pass == 0 { gpu.in_view(mid, far) } else { gpu.in_shadow_map(pass - 1, mid, far + slack) };
                    if !seen {
                        continue;
                    }
                    for n in 0..wood.trees.len() {
                        let t = wood.trees[n];
                        let foot = Vec3::new((dx * 10) as f32 + t.x * 0.01, t.h * 0.01, (dy * 10) as f32 + t.y * 0.01);
                        let height = t.height * 0.01;
                        let c = Vec3::new(foot.x, foot.y + 0.5 * height, foot.z);
                        // the stand-in has nearly grown before the crown begins to go (tree_forest.glsl)
                        let mut whole = 1.0f32;
                        if let Some(e) = edge {
                            let (ax, az) = (foot.x - eye.x, foot.z - eye.z);
                            let t = (((ax * ax + az * az).sqrt() - e.end + e.wide) / e.wide - 0.4) / 0.6;
                            if t >= 1.0 {
                                continue;
                            }
                            let t = t.max(0.0);
                            whole = 1.0 - t * t * (3.0 - 2.0 * t);
                        }
                        let blades = self.shapes[(t.species as usize) * VARIANTS + (t.variant as usize)].blades as f32;
                        if pass > 0 {
                            if gpu.in_shadow_map(pass - 1, c, 0.68 * height + slack) {
                                self.put(&t, foot, (MAP_BLADES[pass - 1] / blades).min(1.0), MAP_BARK[pass - 1], 1.0, 0.0, whole);
                            }
                            continue;
                        }
                        if !gpu.in_view(c, 0.68 * height) {
                            continue;
                        }
                        let away = ((c - eye).length() / height).max(0.01);
                        let near = FULL / away;
                        let keep = (near * near * self.leaves).max(FEWEST / blades).min(WHOLE);
                        let fine = ((COARSE - away) / (COARSE - FINE)).max(0.0).min(1.0);
                        let bark = if away < BARK_NEAR { 0 } else if away < BARK_MIDDLE { 1 } else { 2 };
                        let next = if bark == 0 { BARK_NEAR } else { BARK_MIDDLE };
                        let twigs = if bark < 2 { ((next - away) / (BARK_THIN * next)).max(0.0).min(1.0) } else { 1.0 };
                        self.put(&t, foot, keep, bark, twigs, fine, whole);
                        self.drawn += 1;
                    }
                }
            }
            self.send(gpu, time, map);
            if lasting {
                std::mem::swap(&mut self.lists, &mut self.kept[pass - 1 - LASTING].lists);
            }
        }
        if self.timing {
            let us = start.elapsed().as_micros() as u64;
            self.us = [self.us[0] + us, self.us[1].max(us)];
            if self.frame % 200 == 0 {
                eprintln!("worldvk: groves: {} us a frame (the worst {}), {} trees in view, {} records, {} thousand triangles in the picture", self.us[0] / 200, self.us[1], self.drawn, gpu.grove_used(), self.picture / 1000);
                self.us = [0, 0];
            }
        }
    }
}
