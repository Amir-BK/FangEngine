// hearing - the walls round an ear, for whoever works out what they do to a sound (the crate fangecho; worldvk's echoes.rs puts the two together): the
// buildings about as plain boxes in metres, those with open rooms wall by wall with their doorways cut out, and the places where sound gets through
// or round: open doorways, broken walls, stairwells and the corners of buildings. This file knows nothing of sound but what a wall is made of.
//
// Left out: trees (they are too many: sounding::lie has them as a share), and what the player has built of cubes.

use crate::doors::hole;
use crate::housewalk::{footprint_away, to_world, Block, Cut, HouseWalk, WallRun, OUTER_T};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_CAR, KIND_FENCE, KIND_ROCK, KIND_STAND};
use crate::world::World;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stuff {
    Plaster,
    Brick,
    Wood,
    Stone,
    Metal,
    Grass,
    Glass,
    Soft, // furniture: it swallows sound, but nothing goes round it
}

// An upright box, in metres from the ear: its middle, the unit direction of its length, half its length and half its depth, its foot and its top.
#[derive(Clone, Copy)]
pub struct Wall {
    pub x: f32,
    pub y: f32,
    pub ux: f32,
    pub uy: f32,
    pub hu: f32,
    pub hv: f32,
    pub z0: f32,
    pub z1: f32,
    pub stuff: Stuff,
}

pub struct Around {
    pub walls: Vec<Wall>,
    pub openings: Vec<[f32; 3]>, // the nearest first
    pub ground: f32,             // the height of the ground under the ear, from the ear
    pub floor: Stuff,
}

const GU: f64 = 100.0 / 3.0; // game units per metre (flight.rs, a layer above, has it too)
pub const FAR: f64 = 180.0; // metres: walls farther off are not asked for
pub const MOST: usize = 700; // walls, the nearest,
pub const OPENINGS: usize = 40; // and openings
const ROOMS: f64 = 14.0; // metres: a house whose walls are farther off than this is a plain box; the insides of a whole street would leave no room for the walls across it
const LOW: f64 = 1.3; // metres: a fence lower than this does nothing
const CORNER: f64 = 0.5; // metres off a building's corner is where sound goes round it
const SMALL: f64 = 0.25; // metres: a hole narrower than this is none

struct List {
    ear: [f64; 3],
    walls: Vec<(f32, Wall)>, // each with how far off it is
    openings: Vec<(f32, [f32; 3])>,
}

impl List {
    fn at(&self, p: [f64; 3]) -> [f32; 3] {
        [((p[0] - self.ear[0]) / GU) as f32, ((p[1] - self.ear[1]) / GU) as f32, ((p[2] - self.ear[2]) / GU) as f32]
    }

    fn wall(&mut self, x: f64, y: f64, u: (f64, f64), hu: f64, hv: f64, z0: f64, z1: f64, stuff: Stuff) {
        if hu <= 0.0 || hv <= 0.0 || z1 <= z0 {
            return;
        }
        let p = self.at([x, y, 0.0]);
        let (hu, hv) = ((hu / GU) as f32, (hv / GU) as f32);
        // how far the nearest point of its footprint is
        let (ux, uy) = (u.0 as f32, u.1 as f32);
        let a = ((p[0] * ux + p[1] * uy).abs() - hu).max(0.0);
        let b = ((p[1] * ux - p[0] * uy).abs() - hv).max(0.0);
        let far = (a * a + b * b).sqrt();
        if far < FAR as f32 {
            self.walls.push((far, Wall { x: p[0], y: p[1], ux: ux, uy: uy, hu: hu, hv: hv, z0: ((z0 - self.ear[2]) / GU) as f32, z1: ((z1 - self.ear[2]) / GU) as f32, stuff: stuff }));
        }
    }

    // A box of a house, in the house's frame.
    fn block(&mut self, h: &HouseWalk, b: &Block, stuff: Stuff) {
        let (x, y) = to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        // (`a` runs along (-fy, fx): to_local)
        self.wall(x, y, (-h.spec.fy, h.spec.fx), (b.a1 - b.a0) * 0.5, (b.f1 - b.f0) * 0.5, b.z0, b.z1, stuff);
    }

    fn opening(&mut self, p: [f64; 3]) {
        let at = self.at(p);
        let far = (at[0] * at[0] + at[1] * at[1] + at[2] * at[2]).sqrt();
        self.openings.push((far, at));
    }

    fn way(&mut self, h: &HouseWalk, b: &Block) {
        let (x, y) = to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        self.opening([x, y, (b.z0 + b.z1) * 0.5]);
    }

    // The four places just off the corners of a footprint, as high as the ear, or under the eaves of what is lower.
    fn corners(&mut self, x: f64, y: f64, u: (f64, f64), hu: f64, hv: f64, z0: f64, z1: f64) {
        let z = self.ear[2].min(z1 - 0.5 * GU).max(z0 + 0.5 * GU);
        for (s, t) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let a = s * (hu + CORNER * GU);
            let b = t * (hv + CORNER * GU);
            self.opening([x + u.0 * a - u.1 * b, y + u.1 * a + u.0 * b, z]);
        }
    }

    // A wall less its holes: what is left of it, as boxes.
    fn run(&mut self, h: &HouseWalk, w: &WallRun, holes: &Vec<Cut>, stuff: Stuff) {
        let (lo, hi) = if w.along_i { (w.b.a0, w.b.a1) } else { (w.b.f0, w.b.f1) };
        let mut ends = vec![lo, hi];
        for c in holes {
            for e in [c.lo, c.hi] {
                if e > lo && e < hi {
                    ends.push(e);
                }
            }
        }
        ends.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for i in 1..ends.len() {
            let (u0, u1) = (ends[i - 1], ends[i]);
            if u1 - u0 < 0.5 {
                continue;
            }
            let mid = (u0 + u1) * 0.5;
            // what is hollow of this column, from below
            let mut gaps: Vec<(f64, f64)> = holes.iter().filter(|c| c.lo < mid && c.hi > mid).map(|c| (c.z0, c.z1)).collect();
            gaps.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut z = w.b.z0;
            gaps.push((w.b.z1, w.b.z1));
            for g in gaps {
                if g.0 - z > 0.5 {
                    let b = if w.along_i { Block::new(u0, u1, w.b.f0, w.b.f1, z, g.0) } else { Block::new(w.b.a0, w.b.a1, u0, u1, z, g.0) };
                    self.block(h, &b, stuff);
                }
                z = z.max(g.1);
            }
        }
    }

    fn house(&mut self, h: &HouseWalk) {
        for w in &h.walls {
            let thick = if w.along_i { w.b.f1 - w.b.f0 } else { w.b.a1 - w.b.a0 };
            let mut holes: Vec<Cut> = Vec::new();
            for c in h.cuts.iter().chain(h.holes.iter()) {
                let (t0, t1) = if w.along_i { (w.b.f0, w.b.f1) } else { (w.b.a0, w.b.a1) };
                if c.floor == w.floor && c.along_i == w.along_i && c.t1.min(t1) - c.t0.max(t0) > 0.5 {
                    holes.push(*c);
                }
            }
            self.run(h, w, &holes, if h.buried { Stuff::Stone } else if thick > OUTER_T * 0.75 { Stuff::Brick } else { Stuff::Plaster });
        }
        // the holes: a window is glass until it is broken, a doorway open but for its door
        for (n, c) in h.cuts.iter().enumerate() {
            let shut = h.doors.iter().any(|d| d.cut == n && d.hp > 0.0 && !d.open);
            if shut {
                self.block(h, &hole(c), Stuff::Wood);
            } else if !c.door && !h.window_gone(c) {
                self.block(h, &hole(c), Stuff::Glass);
            } else {
                self.way(h, &hole(c));
            }
        }
        for c in &h.holes {
            // (a window that is broken is in both lists)
            if c.hi - c.lo > SMALL * GU && c.z1 - c.z0 > SMALL * GU && !h.cuts.iter().any(|w| !w.door && w.lo == c.lo && w.floor == c.floor && w.along_i == c.along_i && w.t0 == c.t0) {
                self.way(h, &hole(c));
            }
        }
        for b in &h.boards {
            if b.sight {
                self.block(h, &b.b, Stuff::Wood);
            }
        }
        for b in &h.floors {
            self.block(h, b, if h.buried { Stuff::Stone } else { Stuff::Wood });
        }
        for b in h.cover.iter().take(h.lids) {
            self.block(h, b, if h.buried { Stuff::Stone } else { Stuff::Plaster });
        }
        for b in &h.pieces {
            self.block(h, b, Stuff::Soft);
        }
        for f in &h.stairs {
            let z = h.floor_z(f.floor + 1);
            self.way(h, &Block::new(f.b.a0, f.b.a1, f.b.f0, f.b.f1, z - 6.0, z));
        }
        if !h.buried {
            let (x, y) = to_world(&h.spec, (h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
            self.corners(x, y, (-h.spec.fy, h.spec.fx), (h.a1 - h.a0) * 0.5, (h.f1 - h.f0) * 0.5, h.spec.base, h.top());
        }
    }

    fn thing(&mut self, o: &Obstacle) {
        let u = (o.ux, o.uy);
        match o.kind {
            KIND_BOX => {
                self.wall(o.x, o.y, u, o.hu, o.hv, o.z0, o.top + 0.5 * o.rise, Stuff::Brick);
                self.corners(o.x, o.y, u, o.hu, o.hv, o.z0, o.top);
            }
            KIND_FENCE if o.top - o.z0 > LOW * GU => self.wall(o.x, o.y, u, o.hu, o.hv, o.z0, o.top, Stuff::Wood),
            KIND_CAR | KIND_STAND => self.wall(o.x, o.y, u, o.hu, o.hv, o.z0, o.top, Stuff::Metal),
            KIND_ROCK if o.hu > GU && o.top - o.z0 > LOW * GU => self.wall(o.x, o.y, (1.0, 0.0), o.hu * 0.85, o.hu * 0.85, o.z0, o.top, Stuff::Stone),
            _ => {}
        }
    }
}

// What stands round `ear` (game units: x, y, height).
pub fn around(world: &World, ear: [f64; 3]) -> Around {
    let mut l = List { ear: ear, walls: Vec::new(), openings: Vec::new() };
    let c = |v: f64| -> i32 { (v / 1000.0).floor() as i32 };
    let far = FAR * GU;
    for cy in c(ear[1] - far)..c(ear[1] + far) + 1 {
        for cx in c(ear[0] - far)..c(ear[0] + far) + 1 {
            let slot = match world.get(cx, cy) {
                Some(i) => &world.slots[i],
                None => continue,
            };
            for o in &slot.obs {
                // (it is in the list of every chunk it reaches into, or nearly: once is enough)
                if c(o.x) == cx && c(o.y) == cy && (!o.house || !world.opened(o)) {
                    l.thing(o);
                }
            }
            for h in &slot.open {
                if footprint_away(&h.spec, ear[0], ear[1]) < ROOMS * GU {
                    l.house(h);
                } else if !h.buried {
                    let b = Block::new(h.a0, h.a1, h.f0, h.f1, h.spec.base, h.top());
                    l.block(h, &b, Stuff::Brick);
                    let (x, y) = to_world(&h.spec, (h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
                    l.corners(x, y, (-h.spec.fy, h.spec.fx), (h.a1 - h.a0) * 0.5, (h.f1 - h.f0) * 0.5, h.spec.base, h.top());
                }
            }
        }
    }
    l.walls.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    l.walls.truncate(MOST);
    l.openings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    l.openings.truncate(OPENINGS);
    let foot = world.footing(ear[0], ear[1]);
    let road = foot > world.surface(ear[0], ear[1]);
    Around {
        walls: l.walls.iter().map(|w| w.1).collect(),
        openings: l.openings.iter().map(|o| o.1).collect(),
        ground: ((foot.max(world.water(ear[0], ear[1])) - ear[2]) / GU) as f32,
        floor: if road { Stuff::Stone } else { Stuff::Grass },
    }
}
