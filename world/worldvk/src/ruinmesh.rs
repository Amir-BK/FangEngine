// worldvk::ruinmesh - what is on the graphics card of the houses that come down (worldlib's ruins.rs; their shapes are worldlib's ruindraw.rs). A house
// on its way down is drawn anew every frame. Once it lies it is one mesh, its small stuff a second one that is drawn near by, kept while it is within
// FULL of the camera; out to FAR the heap and the stubs alone, coarse. At most one is made a frame. The cracks of a house that is about to give way, or
// has had much of its ground floor's wall broken out, are drawn here too. With no house down, cracking or broken into, nothing happens.
//
// Exactly one of a house is to be seen. It is drawn from here only when the chunk that drew it has been made without it, or, beyond the chunk view, when
// neither its piece of the distant buildings (housemesh.rs) nor a stand-in not built again (trees.rs) still has it.

use fang::batch::Batch;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use survival::collapse;
use worldlib::game::Game;
use worldlib::housewalk::Cut;
use worldlib::ruindraw::{self, Broken};
use worldlib::ruins::Ruin;
use worldlib::town::{house_centre, HouseSpec};

use crate::housemesh::HouseMeshes;
use crate::trees::{chunk_drawn, TreeField};

const FULL: f64 = 10000.0; // whole out to so far (300 m),
const KEEP: f64 = 1.1; // and let go of so much farther
const FAR: f64 = 30000.0; // the heap and the stubs out to here
const SMALL: f64 = 1333.0; // the small stuff within 40 m
const CRACKS_SEEN: f64 = 6000.0;
const GROANS_SEEN: f64 = 3000.0;
const SOUND: f64 = 0.75; // a house with this share of its ground floor's columns whole has no crack,
const BAD: f64 = 0.4; // and with this share every one (where it comes down: survival::collapse)

struct Kept {
    lot: (f64, f64),
    broken: Option<Broken>, // while it falls, and until the mesh is made
    full: Option<MeshId>,
    small: Option<MeshId>,
    far: Option<MeshId>,
}

// A house that is drawn with cracks.
struct Cracked {
    spec: HouseSpec,
    holes: Vec<Cut>, // where there is no wall
    how_much: f32,
}

pub struct RuinMeshes {
    kept: Vec<Kept>,
    ahead: Vec<((f64, f64), Broken)>, // cut to pieces while the house cracks
    groaning: Vec<Cracked>,
    groan_key: (u64, i32, i32),
    epoch: u32,
    batch: Batch,
    verts: Vec<Vertex>,
}

// A mesh of what is in `batch`, if there is anything.
fn upload(gpu: &mut Gpu, batch: &Batch, verts: &mut Vec<Vertex>) -> Option<MeshId> {
    verts.clear();
    push_batch(batch, verts);
    if verts.is_empty() {
        return None;
    }
    match gpu.upload_mesh(verts) {
        Ok(m) => Some(m),
        Err(e) => crate::fail("cannot upload a heap of rubble", e),
    }
}

fn let_go(gpu: &mut Gpu, k: &mut Kept) {
    for m in [k.full.take(), k.small.take(), k.far.take()] {
        if let Some(m) = m {
            gpu.release_mesh(m);
        }
    }
    k.broken = None;
}

fn far_from(game: &Game, x: f64, y: f64) -> f64 {
    let (dx, dy) = (x - game.cam.x, y - game.cam.y);
    (dx * dx + dy * dy).sqrt()
}

// Where the wall of an open house is not: what was broken out of it, and its doorways and windows.
fn openings(game: &Game, s: &HouseSpec) -> Vec<Cut> {
    let mut out = Vec::new();
    for h in game.world.doors.holes.iter() {
        if h.left <= 0.0 && h.lot_x == s.lcx && h.lot_y == s.lcy {
            out.push(h.cut);
        }
    }
    for c in game.world.slots.iter() {
        if !c.live {
            continue;
        }
        for h in c.open.iter() {
            if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                for cut in h.cuts.iter() {
                    out.push(*cut);
                }
            }
        }
    }
    out
}

// Is what is here all that there is of the house on screen?
fn shows(game: &Game, r: &Ruin, houses: &HouseMeshes, stand: Option<&TreeField>) -> bool {
    let (cx, cy) = r.own;
    if chunk_drawn(game, cx, cy) {
        return r.bare || !game.world.drawn_yet(r.spec.lcx, r.spec.lcy);
    }
    if houses.holds(cx, cy, (r.spec.lcx, r.spec.lcy)) {
        return false;
    }
    !stand.map_or(false, |t| t.still_as_before(cx, cy))
}

impl RuinMeshes {
    pub fn new() -> RuinMeshes {
        RuinMeshes { kept: Vec::new(), ahead: Vec::new(), groaning: Vec::new(), groan_key: (0, 0, 0), epoch: 0, batch: Batch::new(), verts: Vec::new() }
    }

    fn idle(&self, game: &Game) -> bool {
        let w = &game.world;
        !w.ruins.any() && w.ruins.cracks.is_empty() && w.doors.holes.is_empty() && self.kept.is_empty() && self.ahead.is_empty() && self.groaning.is_empty()
    }

    // Between frames, before begin_frame: what is to be made and let go.
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game) {
        if game.world.epoch != self.epoch {
            for k in self.kept.iter_mut() {
                let_go(gpu, k);
            }
            self.kept.clear();
            self.ahead.clear();
            self.groaning.clear();
            self.groan_key = (0, 0, 0);
            self.epoch = game.world.epoch;
        }
        if self.idle(game) {
            return;
        }
        self.groans(game);
        // those that are gone (`undo`)
        let mut i = 0;
        while i < self.kept.len() {
            let lot = self.kept[i].lot;
            if game.world.ruins.list.iter().any(|r| r.spec.lcx == lot.0 && r.spec.lcy == lot.1) {
                i += 1;
            } else {
                let_go(gpu, &mut self.kept[i]);
                self.kept.remove(i);
            }
        }
        // one that cracks is cut to pieces ahead of its fall, a step a frame
        for n in 0..game.world.ruins.cracks.len() {
            let s = game.world.ruins.cracks[n].spec;
            let lot = (s.lcx, s.lcy);
            let (x, y) = house_centre(&s);
            if far_from(game, x, y) >= FULL {
                continue;
            }
            match self.ahead.iter().position(|a| a.0 == lot) {
                None => {
                    if let Some(b) = ruindraw::break_ahead(&mut game.world, &s) {
                        self.ahead.push((lot, b));
                    }
                    break;
                }
                Some(i) if !self.ahead[i].1.laid() => {
                    ruindraw::lay_ahead(&mut game.world, &s, &mut self.ahead[i].1);
                    break;
                }
                Some(_) => {}
            }
        }
        let world = &game.world;
        self.ahead.retain(|a| world.ruins.cracks.iter().any(|c| c.spec.lcx == a.0 .0 && c.spec.lcy == a.0 .1) || world.ruins.list.iter().any(|r| r.spec.lcx == a.0 .0 && r.spec.lcy == a.0 .1 && !r.lies()));
        let mut made = false;
        for n in 0..game.world.ruins.list.len() {
            let (lot, far, age) = {
                let r = &game.world.ruins.list[n];
                ((r.spec.lcx, r.spec.lcy), far_from(game, r.x, r.y), r.age)
            };
            let at = match self.kept.iter().position(|k| k.lot == lot) {
                Some(i) => i,
                None => {
                    if far > FAR {
                        continue;
                    }
                    self.kept.push(Kept { lot: lot, broken: None, full: None, small: None, far: None });
                    self.kept.len() - 1
                }
            };
            if far > FAR * KEEP {
                let_go(gpu, &mut self.kept[at]);
                continue;
            }
            let lies = age >= collapse::TAKES;
            if !lies {
                // on its way down: its pieces are wanted now
                if self.kept[at].broken.is_none() {
                    let ready = match self.ahead.iter().position(|a| a.0 == lot) {
                        Some(i) if self.ahead[i].1.holes == game.world.ruins.list[n].holes.len() => Some(self.ahead.remove(i).1),
                        _ => None,
                    };
                    let b = match ready {
                        Some(mut b) => {
                            if !b.laid() {
                                let r = game.world.ruins.list.remove(n);
                                b.lay_down(&mut game.world, &r);
                                game.world.ruins.list.insert(n, r);
                            }
                            b
                        }
                        None => self.cut(game, n),
                    };
                    self.kept[at].broken = Some(b);
                }
                continue;
            }
            if self.kept[at].full.is_some() && far > FULL * KEEP {
                let k = &mut self.kept[at];
                for m in [k.full.take(), k.small.take()] {
                    if let Some(m) = m {
                        gpu.release_mesh(m);
                    }
                }
            }
            if made {
                continue;
            }
            if far < FULL && self.kept[at].full.is_none() {
                let b = match self.kept[at].broken.take() {
                    Some(b) => b,
                    None => self.cut(game, n),
                };
                let r = &game.world.ruins.list[n];
                self.batch = Batch::new();
                b.draw(r, r.x, r.y, &mut self.batch);
                self.kept[at].full = upload(gpu, &self.batch, &mut self.verts);
                self.batch = Batch::new();
                b.small(r, r.x, r.y, &mut self.batch);
                self.kept[at].small = upload(gpu, &self.batch, &mut self.verts);
                made = true;
            } else if far >= FULL && self.kept[at].full.is_none() && self.kept[at].far.is_none() {
                let r = &game.world.ruins.list[n];
                self.batch = Batch::new();
                ruindraw::coarse(r, &game.world.pal, r.x, r.y, &mut self.batch);
                self.kept[at].far = upload(gpu, &self.batch, &mut self.verts);
                self.kept[at].broken = None;
                made = true;
            }
        }
        self.batch = Batch::new();
    }

    fn cut(&mut self, game: &mut Game, n: usize) -> Broken {
        // (the list is taken out while the world is asked)
        let r = game.world.ruins.list.remove(n);
        let b = ruindraw::break_up(&mut game.world, &r);
        game.world.ruins.list.insert(n, r);
        b
    }

    // The open houses near by that have had much of their walls broken out, looked at again when a hole is made.
    fn groans(&mut self, game: &Game) {
        let mut key = 0u64;
        for h in game.world.doors.holes.iter() {
            if h.left <= 0.0 {
                key = key.wrapping_mul(0x0100_0000_01b3).wrapping_add((h.lot_x.to_bits() ^ h.lot_y.to_bits().rotate_left(17)) | 1);
            }
        }
        let now = (key, game.ccx, game.ccy);
        if now == self.groan_key {
            return;
        }
        self.groan_key = now;
        self.groaning.clear();
        if key == 0 {
            return;
        }
        for c in game.world.slots.iter() {
            if !c.live {
                continue;
            }
            for h in c.open.iter() {
                let (x, y) = house_centre(&h.spec);
                if far_from(game, x, y) > GROANS_SEEN || !game.world.doors.holes.iter().any(|o| o.left <= 0.0 && o.lot_x == h.spec.lcx && o.lot_y == h.spec.lcy) {
                    continue;
                }
                let sides = h.held(&game.world.doors);
                let (mut hold, mut all) = (0.0, 0.0);
                for k in 0..4 {
                    hold += sides[k].0 as f64;
                    all += sides[k].1 as f64;
                }
                if all <= 0.0 {
                    continue;
                }
                let how_much = ((SOUND - hold / all) / (SOUND - BAD)).max(0.0).min(1.0);
                if how_much > 0.0 {
                    self.groaning.push(Cracked { spec: h.spec, holes: openings(game, &h.spec), how_much: how_much as f32 });
                }
            }
        }
    }

    fn lines(&mut self, gpu: &mut Gpu, game: &Game, s: &HouseSpec, holes: &Vec<Cut>, how_much: f32) {
        let (x, y) = house_centre(s);
        if !chunk_drawn(game, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) || far_from(game, x, y) > CRACKS_SEEN {
            return;
        }
        self.batch = Batch::new();
        ruindraw::cracks(s, holes, how_much, &mut self.batch);
        let off = Vec3::new(((x - game.ox) * 0.01) as f32, 0.0, ((y - game.oy) * 0.01) as f32);
        for p in self.batch.positions.iter_mut() {
            *p = *p + off;
        }
        self.verts.clear();
        push_batch(&self.batch, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }

    // In the frame.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, houses: &HouseMeshes, stand: Option<&TreeField>) {
        if self.idle(game) {
            return;
        }
        for n in 0..game.world.ruins.cracks.len() {
            let c = &game.world.ruins.cracks[n];
            let holes = openings(game, &c.spec);
            self.lines(gpu, game, &c.spec, &holes, (1.0 - c.left / collapse::CRACKS).max(0.05).min(1.0) as f32);
        }
        for n in 0..self.groaning.len() {
            let spec = self.groaning[n].spec;
            if game.world.ruins.cracks.iter().any(|c| c.spec.lcx == spec.lcx && c.spec.lcy == spec.lcy) || game.world.ruins.list.iter().any(|r| r.spec.lcx == spec.lcx && r.spec.lcy == spec.lcy) {
                continue;
            }
            let holes = std::mem::replace(&mut self.groaning[n].holes, Vec::new());
            let how_much = self.groaning[n].how_much;
            self.lines(gpu, game, &spec, &holes, how_much);
            self.groaning[n].holes = holes;
        }
        for r in game.world.ruins.list.iter() {
            let k = match self.kept.iter().find(|k| k.lot == (r.spec.lcx, r.spec.lcy)) {
                Some(k) => k,
                None => continue,
            };
            let far = far_from(game, r.x, r.y);
            if far > FAR || !shows(game, r, houses, stand) {
                continue;
            }
            let off = Vec3::new(((r.x - game.ox) * 0.01) as f32, 0.0, ((r.y - game.oy) * 0.01) as f32);
            if let Some(m) = k.full {
                gpu.draw_mesh(m, off);
                if let Some(s) = k.small {
                    if far < SMALL {
                        gpu.draw_mesh(s, off);
                    }
                }
            } else if let Some(b) = &k.broken {
                self.batch = Batch::new();
                b.draw(r, game.ox, game.oy, &mut self.batch);
                if r.age > 0.7 * collapse::TAKES && far < SMALL {
                    b.small(r, game.ox, game.oy, &mut self.batch);
                }
                self.verts.clear();
                push_batch(&self.batch, &mut self.verts);
                gpu.draw_dynamic(&self.verts);
            } else if let Some(m) = k.far {
                gpu.draw_mesh(m, off);
            }
        }
        self.batch = Batch::new();
    }
}
