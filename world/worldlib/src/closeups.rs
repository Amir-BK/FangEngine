// closeups - what is dear in the rooms, near the camera only: the books and goods on the shelves, lamps and television sets (furniture.rs, `dear`).
// A chunk's mesh has their bodies, with rough shapes inside the goods (oldshelves.rs), and is made in one frame: with everything in it the fullest had 227,000
// triangles of rooms and took 25 ms (docs/design/props.md). Here each such piece within REACH gets its goods as a batch of its own, the nearest first
// and a bounded number of triangles a frame. They go over the body, so nothing has to be hidden when they come or go.
//
// The host draws them: it calls `step` once a frame, uploads the batches that are new and draws those it holds about their house's place.

use fang::batch::Batch;
use worldgen::furnish::{Piece, REMOVED};

use crate::furniture::{self, piece_box};
use crate::housewalk::{self, HouseWalk};
use crate::nightlights;
use crate::mats::MAT_INDOOR;
use crate::pieces::piece_key;
use crate::soot;
use crate::town::{self, Frame};
use crate::world::World;

pub const REACH: f64 = 700.0; // game units (21 m): from there on a book is two pixels wide and its title none
const NONE: f64 = 1.0e9;
const KEEP: f64 = 1.15; // one that is there stays so much farther
const UP: f64 = 2.0; // a storey counts for so much more than its height: there is a floor between
pub const MOST: usize = 160; // pieces at once: when it is full, the farthest goes for one that is nearer
const HOLD: f64 = 60.0; // by so much at least, so that two do not take turns
pub const A_FRAME: u32 = 6000; // triangles: no other piece is begun in a frame after so many
pub const MOST_IN_ONE: u32 = 9000; // that the dearest piece has (a shop's shelf)

// The goods of one piece.
pub struct Closeup {
    lot: (u64, u64), // the bits of its house's two numbers
    key: u32,        // piece_key
    piece: Piece,
    made: u32,       // Chunk::made of the chunk they were made for: that one is made anew by whatever changes the house (fire, a hole, a light)
    pub x: f64,      // its house's place, which the batch is about
    pub y: f64,
    pub batch: Batch,        // new: the host takes it
    pub mesh: Option<usize>, // and keeps here what it made of it
    seen: bool,
    away: f64, // from the eye, as `step` counts it
}

pub struct Closeups {
    pub list: Vec<Closeup>,
    pub gone: Vec<usize>, // meshes that are not drawn any more, for the host to let go
    interiors: u32,       // World::interiors_built at the last step
    pub built: u32,       // triangles made by it
    pub lacks: f64,       // how near the nearest piece is that it left without its goods (more than any reach: none)
}

// A piece that is near enough: how far, its slot, its house there, its number.
#[derive(Clone, Copy)]
struct Near {
    away: f64,
    slot: usize,
    house: usize,
    n: usize,
}

fn same(p: &Piece, q: &Piece) -> bool {
    p.kind == q.kind && p.floor == q.floor && p.x == q.x && p.y == q.y && p.base == q.base && p.turn == q.turn && p.house == q.house && p.tint == q.tint && p.hx == q.hx && p.height == q.height
}

// The goods of piece n of a house about its lot's place, in the light and the soot that its chunk gives the body.
fn goods(world: &World, h: &HouseWalk, plan: usize, n: usize) -> Batch {
    let s = &h.spec;
    let slot = &world.plans[plan];
    let p = &slot.pieces[n];
    let mut b = Batch::new();
    furniture::add_goods(&mut b, p, &town::place_of(h, p, s.lcx, s.lcy), &world.pal);
    for m in b.mats.iter_mut() {
        *m |= MAT_INDOOR;
    }
    nightlights::mark_rooms(&mut b, 0, h, &slot.plan, s.lcx, s.lcy);
    soot::add(&mut b, 0, &Frame { x: 0.0, y: 0.0, fx: s.fx, fy: s.fy }, s, &world.doors);
    b
}

impl Closeups {
    pub fn new() -> Closeups {
        Closeups { list: Vec::new(), gone: Vec::new(), interiors: 0, built: 0, lacks: NONE }
    }

    fn drop_one(&mut self, i: usize) {
        if let Some(m) = self.list.swap_remove(i).mesh {
            self.gone.push(m);
        }
    }

    // The pieces near an eye at (x, y) and height z, seen `farther` times as far as by the bare eye. What the bare eye would not reach has goods only where
    // `looked` says that a place (x, y, height) is in the picture: through a scope that is a narrow part of it. `all`: every missing one at once (a picture nobody waits for).
    pub fn step(&mut self, world: &World, x: f64, y: f64, z: f64, farther: f64, looked: &dyn Fn(f64, f64, f64) -> bool, all: bool) {
        self.built = 0;
        self.lacks = NONE;
        let busy = world.interiors_built != self.interiors;
        self.interiors = world.interiors_built;
        for c in self.list.iter_mut() {
            c.seen = false;
        }
        let reach = REACH * farther;
        let mut want: Vec<Near> = Vec::new();
        if world.pal.rich {
            let mut houses: Vec<(usize, usize)> = Vec::new();
            world.open_houses_near(x, y, reach * KEEP, &mut houses);
            for q in houses.iter() {
                self.look_in(world, q.0, q.1, [x, y, z], reach, looked, &mut want);
            }
        }
        let mut i = 0;
        while i < self.list.len() {
            if self.list[i].seen {
                i += 1;
            } else {
                self.drop_one(i);
            }
        }
        want.sort_by(|a, b| a.away.total_cmp(&b.away));
        for w in want.iter() {
            // (a frame that has made a chunk with rooms has done enough)
            if !all && (busy || self.built >= A_FRAME || !self.room_for(w)) {
                self.lacks = w.away;
                break;
            }
            self.make(world, w);
        }
    }

    // Room for one more: when the list is full, that of the farthest, if it is farther than this one.
    fn room_for(&mut self, w: &Near) -> bool {
        if self.list.len() < MOST {
            return true;
        }
        let mut far = 0;
        for i in 1..self.list.len() {
            if self.list[i].away > self.list[far].away {
                far = i;
            }
        }
        if self.list[far].away < w.away + HOLD {
            return false;
        }
        self.drop_one(far);
        true
    }

    // Marks the pieces of one house that stay, and lists those that lack their goods or have those of an earlier chunk.
    fn look_in(&mut self, world: &World, slot: usize, house: usize, eye: [f64; 3], reach: f64, looked: &dyn Fn(f64, f64, f64) -> bool, want: &mut Vec<Near>) {
        let h = &world.slots[slot].open[house];
        let plan = match housewalk::find_plan(&world.plans, &h.spec) {
            Some(p) if world.plans[p].ready() => p,
            _ => return,
        };
        let lot = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
        let pieces = &world.plans[plan].pieces;
        for n in 0..pieces.len() {
            let p = &pieces[n];
            if p.state == REMOVED || !furniture::dear(p.kind, &world.pal) || p.floor >= h.storeys {
                continue;
            }
            let (px, py) = housewalk::to_world(&h.spec, h.a0 + p.x, h.f0 + p.y);
            let low = h.floor_z(0) + piece_box(p, crate::sites::storey(h.spec.civic)).z0;
            let (dx, dy, dz) = (px - eye[0], py - eye[1], (low + p.height * 0.5 - eye[2]) * UP);
            let away = (dx * dx + dy * dy + dz * dz).sqrt();
            if away > reach * KEEP || (away > REACH * KEEP && !looked(px, py, low + p.height * 0.5)) {
                continue;
            }
            let key = piece_key(n, p);
            match self.list.iter().position(|c| c.lot == lot && c.key == key && same(&c.piece, p)) {
                Some(i) => {
                    self.list[i].seen = true;
                    self.list[i].away = away;
                    if self.list[i].made == world.slots[slot].made {
                        continue;
                    }
                }
                None => {
                    if away > reach {
                        continue;
                    }
                }
            }
            want.push(Near { away: away, slot: slot, house: house, n: n });
        }
    }

    fn make(&mut self, world: &World, w: &Near) {
        let h = &world.slots[w.slot].open[w.house];
        let plan = match housewalk::find_plan(&world.plans, &h.spec) {
            Some(p) => p,
            None => return,
        };
        let p = world.plans[plan].pieces[w.n];
        let batch = goods(world, h, plan, w.n);
        self.built += batch.triangle_count() as u32;
        let (lot, key) = ((h.spec.lcx.to_bits(), h.spec.lcy.to_bits()), piece_key(w.n, &p));
        if let Some(i) = self.list.iter().position(|c| c.lot == lot && c.key == key && same(&c.piece, &p)) {
            self.drop_one(i);
        }
        self.list.push(Closeup { lot: lot, key: key, piece: p, made: world.slots[w.slot].made, x: h.spec.lcx, y: h.spec.lcy, batch: batch, mesh: None, seen: true, away: w.away });
    }
}
