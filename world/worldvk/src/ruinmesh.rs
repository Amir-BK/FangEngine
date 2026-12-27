// worldvk::ruinmesh - what is on the graphics card of the houses that come down (worldlib's ruins.rs; their shapes are worldlib's ruindraw.rs). A house
// is cut to pieces while it cracks, a slice a frame, and on its way down it is drawn anew every frame (what it had within from one mesh). Once it lies it
// is one mesh, its small stuff a second one that is drawn near by, kept while it is within FULL of the camera; out to FAR the heap and the stubs alone,
// coarse. At most one slice is done and one mesh is made a frame; a house razed without warning is cut whole in the frame it gives way. The cracks of a
// house that is about to give way, or has had much of its ground floor's wall broken out, are drawn here too. With no house down, cracking or broken
// into, nothing happens.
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
const CRACKS_FALL: f64 = 0.3; // so long the cracks go down with the walls, until these are apart and in the dust, seconds
const SOUND: f64 = 0.75; // a house with this share of its ground floor's columns whole has no crack,
const BAD: f64 = 0.4; // and with this share every one (where it comes down: survival::collapse)

struct Kept {
    lot: (f64, f64),
    broken: Option<Broken>, // while it falls, and until the mesh is made
    within: Option<MeshId>, // what an open house had within, for the first moments of its fall
    full: Option<MeshId>,
    small: Option<MeshId>,
    far: Option<MeshId>,
}

// A house that cracks, being cut to pieces.
struct Ahead {
    lot: (f64, f64),
    heap: Ruin, // the heap it is to be
    broken: Broken,
    within: Option<MeshId>,
}

// A house that is drawn with cracks.
struct Cracked {
    spec: HouseSpec,
    broken: Vec<Cut>,
    openings: Vec<Cut>,
    how_much: f32,
}

pub struct RuinMeshes {
    kept: Vec<Kept>,
    ahead: Vec<Ahead>,
    groaning: Vec<Cracked>,
    giving: Vec<Cracked>, // those that crack, as they are drawn, for the first moment of their fall
    groan_key: (u64, i32, i32),
    epoch: u32,
    batch: Batch,
    fall: Batch, // what is drawn anew every frame of a fall, kept so that it is not allocated anew
    verts: Vec<Vertex>,
}

// Empties a batch, keeping its room.
fn clear(b: &mut Batch) {
    b.positions.clear();
    b.indices.clear();
    b.colors.clear();
    b.normals.clear();
    b.mats.clear();
    b.grains.clear();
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

fn release(gpu: &mut Gpu, m: &mut Option<MeshId>) {
    if let Some(m) = m.take() {
        gpu.release_mesh(m);
    }
}

fn let_go(gpu: &mut Gpu, k: &mut Kept) {
    release(gpu, &mut k.within);
    release(gpu, &mut k.full);
    release(gpu, &mut k.small);
    release(gpu, &mut k.far);
    k.broken = None;
}

fn finish(game: &mut Game, n: usize, b: &mut Broken) {
    let r = game.world.ruins.list.remove(n);
    b.finish(&mut game.world, &r);
    game.world.ruins.list.insert(n, r);
}

// One slice of the work on ruin n of the list (which is taken out while the world is asked). True: it is all done.
fn step(game: &mut Game, n: usize, b: &mut Broken) -> bool {
    let r = game.world.ruins.list.remove(n);
    let done = b.step(&mut game.world, &r);
    game.world.ruins.list.insert(n, r);
    done
}

fn far_from(game: &Game, x: f64, y: f64) -> f64 {
    let (dx, dy) = (x - game.cam.x, y - game.cam.y);
    (dx * dx + dy * dy).sqrt()
}

// What was broken out of the walls of a house.
fn broken(game: &Game, s: &HouseSpec) -> Vec<Cut> {
    game.world.doors.holes.iter().filter(|h| h.left <= 0.0 && h.lot_x == s.lcx && h.lot_y == s.lcy).map(|h| h.cut).collect()
}

// The doorways and windows of a house that is open.
fn openings(game: &Game, s: &HouseSpec) -> Vec<Cut> {
    let mut out = Vec::new();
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
        RuinMeshes { kept: Vec::new(), ahead: Vec::new(), groaning: Vec::new(), giving: Vec::new(), groan_key: (0, 0, 0), epoch: 0, batch: Batch::new(), fall: Batch::new(), verts: Vec::new() }
    }

    fn idle(&self, game: &Game) -> bool {
        let w = &game.world;
        !w.ruins.any() && w.ruins.cracks.is_empty() && w.doors.holes.is_empty() && self.kept.is_empty() && self.ahead.is_empty() && self.groaning.is_empty() && self.giving.is_empty()
    }

    // What an open house had within, as a mesh of its own, about the footprint's middle.
    fn within(&mut self, gpu: &mut Gpu, r: &Ruin, b: &Broken) -> Option<MeshId> {
        self.batch = Batch::new();
        b.within_of(r, r.x, r.y, 0.0, &mut self.batch);
        upload(gpu, &self.batch, &mut self.verts)
    }

    // The houses that crack are cut to pieces ahead of their fall. True: a slice was done.
    fn cut_ahead(&mut self, gpu: &mut Gpu, game: &mut Game) -> bool {
        for n in 0..game.world.ruins.cracks.len() {
            let s = game.world.ruins.cracks[n].spec;
            let lot = (s.lcx, s.lcy);
            let (x, y) = house_centre(&s);
            if far_from(game, x, y) >= FAR {
                continue;
            }
            // (more broken out of it since it was begun, or it was opened or closed: from the start again)
            if let Some(i) = self.ahead.iter().position(|a| a.lot == lot) {
                if !self.ahead[i].broken.fits(&game.world, &s) {
                    release(gpu, &mut self.ahead[i].within);
                    self.ahead.remove(i);
                }
            }
            match self.ahead.iter().position(|a| a.lot == lot) {
                None => {
                    if let Some((heap, broken)) = ruindraw::break_ahead(&mut game.world, &s) {
                        self.ahead.push(Ahead { lot: lot, heap: heap, broken: broken, within: None });
                        return true;
                    }
                }
                Some(i) if !self.ahead[i].broken.laid() => {
                    let a = &mut self.ahead[i];
                    a.broken.step(&mut game.world, &a.heap);
                    return true;
                }
                Some(i) if self.ahead[i].within.is_none() => {
                    let mut a = self.ahead.remove(i);
                    a.within = self.within(gpu, &a.heap, &a.broken);
                    let done = a.within.is_some();
                    self.ahead.insert(i, a);
                    if done {
                        return true;
                    }
                }
                Some(_) => {}
            }
        }
        false
    }

    // Between frames, before begin_frame: what is to be made and let go.
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game) {
        if game.world.epoch != self.epoch {
            for k in self.kept.iter_mut() {
                let_go(gpu, k);
            }
            for a in self.ahead.iter_mut() {
                release(gpu, &mut a.within);
            }
            self.kept.clear();
            self.ahead.clear();
            self.groaning.clear();
            self.giving.clear();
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
        let mut sliced = self.cut_ahead(gpu, game);
        let mut i = 0;
        while i < self.ahead.len() {
            let lot = self.ahead[i].lot;
            let world = &game.world;
            let cracks = world.ruins.cracks.iter().any(|c| c.spec.lcx == lot.0 && c.spec.lcy == lot.1);
            if cracks || world.ruins.list.iter().any(|r| r.spec.lcx == lot.0 && r.spec.lcy == lot.1 && !r.lies()) {
                i += 1;
            } else {
                release(gpu, &mut self.ahead[i].within);
                self.ahead.remove(i);
            }
        }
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
                    self.kept.push(Kept { lot: lot, broken: None, within: None, full: None, small: None, far: None });
                    self.kept.len() - 1
                }
            };
            if far > FAR * KEEP {
                let_go(gpu, &mut self.kept[at]);
                continue;
            }
            if age >= ruindraw::INSIDE_SEEN {
                release(gpu, &mut self.kept[at].within);
            }
            if age < collapse::TAKES {
                // on its way down: its pieces are wanted now
                if self.kept[at].broken.as_ref().map_or(true, |b| !b.laid()) {
                    let holes = game.world.ruins.list[n].holes.len();
                    let (mut b, within) = match self.ahead.iter().position(|a| a.lot == lot) {
                        Some(i) if self.ahead[i].broken.holes == holes => {
                            let a = self.ahead.remove(i);
                            (a.broken, a.within)
                        }
                        _ => (self.kept[at].broken.take().unwrap_or_else(|| ruindraw::begin(&game.world.ruins.list[n])), None),
                    };
                    finish(game, n, &mut b);
                    // (cut just now, in one go: what it had within follows in the next frame, so that this one is not longer still)
                    self.kept[at].within = within;
                    self.kept[at].broken = Some(b);
                } else if self.kept[at].within.is_none() && age < ruindraw::INSIDE_SEEN {
                    if let Some(b) = self.kept[at].broken.take() {
                        self.kept[at].within = self.within(gpu, &game.world.ruins.list[n], &b);
                        self.kept[at].broken = Some(b);
                    }
                }
                continue;
            }
            if far < FULL && self.kept[at].full.is_none() {
                // made again from the start when one comes near, a slice a frame
                match self.kept[at].broken.take() {
                    Some(b) if b.laid() => {
                        if made {
                            self.kept[at].broken = Some(b);
                        } else {
                            let r = &game.world.ruins.list[n];
                            self.batch = Batch::new();
                            b.draw(r, r.x, r.y, &mut self.batch);
                            self.kept[at].full = upload(gpu, &self.batch, &mut self.verts);
                            self.batch = Batch::new();
                            b.small(r, r.x, r.y, &mut self.batch);
                            self.kept[at].small = upload(gpu, &self.batch, &mut self.verts);
                            made = true;
                        }
                    }
                    Some(mut b) => {
                        if !sliced {
                            step(game, n, &mut b);
                            sliced = true;
                        }
                        self.kept[at].broken = Some(b);
                    }
                    None => self.kept[at].broken = Some(ruindraw::begin(&game.world.ruins.list[n])),
                }
            } else if self.kept[at].full.is_none() && self.kept[at].far.is_some() {
                // (kept until the coarse one is there to take over)
                self.kept[at].broken = None;
            }
            // coarse: from far off, and near by until the whole one is there
            let whole = self.kept[at].full.is_some() || self.kept[at].broken.as_ref().map_or(false, |b| b.laid());
            if (!whole || far > FULL * KEEP) && self.kept[at].far.is_none() && !made {
                let r = &game.world.ruins.list[n];
                self.batch = Batch::new();
                ruindraw::coarse(r, &game.world.pal, r.x, r.y, &mut self.batch);
                self.kept[at].far = upload(gpu, &self.batch, &mut self.verts);
                made = true;
            }
            if far > FULL * KEEP && self.kept[at].far.is_some() {
                release(gpu, &mut self.kept[at].full);
                release(gpu, &mut self.kept[at].small);
            }
        }
        self.batch = Batch::new();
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
                    self.groaning.push(Cracked { spec: h.spec, broken: broken(game, &h.spec), openings: openings(game, &h.spec), how_much: how_much as f32 });
                }
            }
        }
    }

    // `down`: how far the walls have come down with them.
    fn lines(&mut self, gpu: &mut Gpu, game: &Game, s: &HouseSpec, broken: &Vec<Cut>, openings: &Vec<Cut>, how_much: f32, down: f64) {
        let (x, y) = house_centre(s);
        if !chunk_drawn(game, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) || far_from(game, x, y) > CRACKS_SEEN {
            return;
        }
        self.batch = Batch::new();
        ruindraw::cracks(s, broken, openings, how_much, &mut self.batch);
        let off = Vec3::new(((x - game.ox) * 0.01) as f32, (-down * 0.01) as f32, ((y - game.oy) * 0.01) as f32);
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
            let (out, open) = (broken(game, &c.spec), openings(game, &c.spec));
            self.lines(gpu, game, &c.spec, &out, &open, (1.0 - c.left / collapse::CRACKS).max(0.05).min(1.0) as f32, 0.0);
            self.giving.retain(|g| g.spec.lcx != c.spec.lcx || g.spec.lcy != c.spec.lcy);
            self.giving.push(Cracked { spec: c.spec, broken: out, openings: open, how_much: 1.0 });
        }
        let giving = std::mem::replace(&mut self.giving, Vec::new());
        for g in giving {
            let fallen = game.world.ruins.list.iter().find(|r| r.spec.lcx == g.spec.lcx && r.spec.lcy == g.spec.lcy).map(|r| (r.age, r.sunk(0.0)));
            match fallen {
                Some((age, down)) => {
                    if age < CRACKS_FALL {
                        self.lines(gpu, game, &g.spec, &g.broken, &g.openings, g.how_much, down);
                        self.giving.push(g);
                    }
                }
                None => {
                    if game.world.ruins.cracks.iter().any(|c| c.spec.lcx == g.spec.lcx && c.spec.lcy == g.spec.lcy) {
                        self.giving.push(g);
                    }
                }
            }
        }
        for n in 0..self.groaning.len() {
            let spec = self.groaning[n].spec;
            if game.world.ruins.cracks.iter().any(|c| c.spec.lcx == spec.lcx && c.spec.lcy == spec.lcy) || game.world.ruins.list.iter().any(|r| r.spec.lcx == spec.lcx && r.spec.lcy == spec.lcy) {
                continue;
            }
            let how_much = self.groaning[n].how_much;
            let out = std::mem::replace(&mut self.groaning[n].broken, Vec::new());
            let open = std::mem::replace(&mut self.groaning[n].openings, Vec::new());
            self.lines(gpu, game, &spec, &out, &open, how_much, 0.0);
            self.groaning[n].broken = out;
            self.groaning[n].openings = open;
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
            if let Some(m) = k.within {
                if r.age < ruindraw::INSIDE_SEEN {
                    gpu.draw_mesh(m, off - Vec3::new(0.0, ruindraw::within_down(r) * 0.01, 0.0));
                }
            }
            if let Some(m) = k.full {
                gpu.draw_mesh(m, off);
                if let Some(s) = k.small {
                    if far < SMALL {
                        gpu.draw_mesh(s, off);
                    }
                }
            } else if let Some(b) = k.broken.as_ref().filter(|b| b.laid()) {
                clear(&mut self.fall);
                b.draw(r, game.ox, game.oy, &mut self.fall);
                if r.age > 0.7 * collapse::TAKES && far < SMALL {
                    b.small(r, game.ox, game.oy, &mut self.fall);
                }
                self.verts.clear();
                push_batch(&self.fall, &mut self.verts);
                gpu.draw_dynamic(&self.verts);
            } else if let Some(m) = k.far {
                gpu.draw_mesh(m, off);
            }
        }
        self.batch = Batch::new();
    }
}
