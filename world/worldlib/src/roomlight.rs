// roomlight - by which windows and doors daylight comes into the rooms of the houses nearest the camera, and how light that leaves each room
// (docs/design/bleak.md). The shader works out from it, for every pixel inside, what comes straight in at the windows of its room; what the
// walls throw back is one number for a room, worked out here: from the windows' share of the room's surface, and from the rooms that one can
// see into. Nothing of it is a rule of the game: only the picture reads it (fangvk's roomlight.glsl, by worldvk's daylight.rs).

use crate::housewalk::{find_plan, footprint_away, Block, Cut, HouseWalk};
use crate::world::World;
use crate::{barn, oldbase, sites};
use worldgen::houseplan::HousePlan;

pub const HOUSES: usize = 2;
pub const RECTS: usize = 128; // of the rooms of both,
pub const LIGHTS: usize = 320; // and their openings
const HEAD: usize = 5; // vectors that say where a house is
pub const VECS: usize = HOUSES * HEAD + RECTS * 2 + LIGHTS * 2; // of the shader's block, four floats each

const SEEN: f64 = 1800.0; // a house farther than this has the plain light of a room (night.glsl),
const FADES: f64 = 500.0; // from so much nearer it goes over to that,
const CHANGES: f64 = 250.0; // and as it becomes the third nearest
const STREET: f64 = 0.30; // of a room's light by day is left for an eye used to the street,
const USED: f64 = 170.0; // so far from the house
const STOREYS: usize = 3; // the eye's and those next to it
const BOUNCE: f64 = 14.0; // more than walls throw back: an eye gets used to a room, a picture does not
const SUN_BOUNCE: f64 = 5.0;
const MOST: f64 = 0.9;
const GLAZED: f64 = 0.55; // of the daylight goes through glass bricks
const ROUNDS: usize = 4; // light goes through so many doors

// One side of an opening: where it is in the house's frame (game units; the height as the world has it), and the room it lights.
#[derive(Clone, Copy)]
struct Opening {
    at: [f64; 3],
    way: u8, // the way its light goes: 0 +f, 1 -f, 2 +a, 3 -a, 4 down, 5 up
    half: f64, // along a wall, or along `a`
    high: f64, // up it, or along `f`
    part: f64, // of it that is open
    room: usize,
    from: usize, // the room behind it, NOWHERE for the open air
    sun: f64,  // how squarely the sun looks in
}

const NOWHERE: usize = usize::MAX;

pub struct RoomLight {
    openings: Vec<Opening>,
    face: Vec<f64>,      // of each room of the storeys: its surface,
    level: Vec<[f64; 2]>, // and the light it throws back, in parts of the sky's and of the sun's
    next: Vec<[f64; 2]>,
    rects: usize,  // taken of the block
    lights: usize,
    pub inside: f64, // how light the room is that the camera is in, as `level` has it; below zero outside
}

impl RoomLight {
    pub fn new() -> RoomLight {
        RoomLight { openings: Vec::new(), face: Vec::new(), level: Vec::new(), next: Vec::new(), rects: 0, lights: 0, inside: -1.0 }
    }

    // Fills `out` (VECS * 4 floats, all zero before) for a camera at `eye` (x, y and height, game units). (ox, oy) is the renderer's
    // origin, `sun` the way to the light that casts the shadows, as the renderer has it (y up, z south).
    pub fn gather(&mut self, world: &World, eye: [f64; 3], ox: f64, oy: f64, sun: [f64; 3], out: &mut [f32]) {
        self.rects = 0;
        self.lights = 0;
        self.inside = -1.0;
        // the nearest, and how far the first of the others is
        let mut near: [(f64, usize, usize); HOUSES + 1] = [(SEEN, NOWHERE, 0); HOUSES + 1];
        for idx in 0..world.open_slots.len() {
            let i = world.open_slots[idx];
            for k in 0..world.slots[i].open.len() {
                let h = &world.slots[i].open[k];
                if (h.cx - eye[0]).abs().max((h.cy - eye[1]).abs()) > SEEN + h.reach || barn::is(h.spec.civic) || h.spec.civic == sites::HANGAR {
                    continue;
                }
                let d = footprint_away(&h.spec, eye[0], eye[1]) + 0.5 * (eye[2] - h.top()).max(0.0);
                let mut at = near.len();
                while at > 0 && d < near[at - 1].0 {
                    at -= 1;
                }
                if at < near.len() {
                    for m in (at + 1..near.len()).rev() {
                        near[m] = near[m - 1];
                    }
                    near[at] = (d, i, k);
                }
            }
        }
        let third = near[HOUSES].0;
        for n in 0..HOUSES {
            let (d, i, k) = near[n];
            if i == NOWHERE {
                break;
            }
            let h = &world.slots[i].open[k];
            let much = ((third - d) / CHANGES).min((SEEN - d) / FADES).min(1.0);
            if let Some(p) = find_plan(&world.plans, &h.spec) {
                let plan = &world.plans[p].plan;
                if much > 0.0 && plan.floors.len() >= h.storeys {
                    let t = (d / USED).max(0.0).min(1.0);
                    let used = 1.0 - (1.0 - STREET) * t * t * (3.0 - 2.0 * t);
                    self.house(h, plan, n, [much, used], eye, ox, oy, sun, out);
                }
            }
        }
    }

    fn house(&mut self, h: &HouseWalk, plan: &HousePlan, n: usize, seen: [f64; 2], eye: [f64; 3], ox: f64, oy: f64, sun: [f64; 3], out: &mut [f32]) {
        let s = &h.spec;
        let run = h.floor_z(1) - h.floor_z(0);
        let here = ((eye[2] - h.floor_z(0)) / run).floor().max(0.0).min((h.storeys - 1) as f64) as usize;
        let low = if h.storeys <= STOREYS { 0 } else { here.max(1).min(h.storeys - 2) - 1 };
        let high = (low + STOREYS).min(h.storeys);
        // the rooms of the storeys, one after the other
        let mut first = [0usize; STOREYS + 1];
        self.face.clear();
        for k in low..high {
            first[k - low] = self.face.len();
            let tall = (oldbase::ceiling(h, k) - h.floor_z(k)) * 0.01;
            for r in 0..plan.floors[k].rooms.len() {
                let mut sum = 0.0;
                for q in 0..plan.floors[k].rooms[r].rects.len() {
                    let b = rect(h, plan, k, plan.floors[k].rooms[r].rects[q]);
                    let (w, d) = ((b.a1 - b.a0) * 0.01, (b.f1 - b.f0) * 0.01);
                    sum += 2.0 * w * d + 2.0 * (w + d) * tall;
                }
                self.face.push(sum.max(1.0));
            }
        }
        for k in high - low..STOREYS + 1 {
            first[k] = self.face.len();
        }
        let rooms = self.face.len();
        self.openings.clear();
        for c in 0..h.cuts.len() {
            let cut = &oldbase::as_seen(h, &h.cuts[c]);
            if cut.floor >= low && cut.floor < high {
                self.opening(h, plan, cut, if cut.door { ajar(h, c) } else { 1.0 }, first[cut.floor - low], sun);
            }
        }
        // glass bricks in a solid wall let in no beam of the sun
        for k in low..high {
            if let Some(list) = oldbase::bricks(h, k) {
                for n in 0..list.len() {
                    self.opening(h, plan, &list[n], GLAZED, first[k - low], [0.0; 3]);
                }
            }
        }
        for c in 0..h.holes.len() {
            if h.holes[c].floor >= low && h.holes[c].floor < high {
                self.opening(h, plan, &h.holes[c], 1.0, first[h.holes[c].floor - low], sun);
            }
        }
        // what goes up and down where the stairs are
        for t in 0..h.stairs.len() {
            let f = &h.stairs[t];
            if f.floor < low || f.floor + 1 >= high {
                continue;
            }
            let (a, d) = ((f.b.a0 + f.b.a1) * 0.5, (f.b.f0 + f.b.f1) * 0.5);
            if let (Some(below), Some(above)) = (room_of(h, plan, f.floor, a, d), room_of(h, plan, f.floor + 1, a, d)) {
                let (below, above) = (first[f.floor - low] + below, first[f.floor + 1 - low] + above);
                let mut o = Opening { at: [a, d, h.floor_z(f.floor + 1)], way: 4, half: (f.b.a1 - f.b.a0) * 0.5, high: (f.b.f1 - f.b.f0) * 0.5, part: 0.8, room: below, from: above, sun: 0.0 };
                self.openings.push(o);
                o.way = 5;
                o.room = above;
                o.from = below;
                self.openings.push(o);
            }
        }
        // what the rooms throw back
        self.level.clear();
        self.next.clear();
        self.level.resize(rooms, [0.0, 0.0]);
        self.next.resize(rooms, [0.0, 0.0]);
        for _ in 0..ROUNDS {
            for r in 0..rooms {
                self.next[r] = [0.0, 0.0];
            }
            for m in 0..self.openings.len() {
                let o = &self.openings[m];
                let part = 4.0e-4 * o.half * o.high * o.part / self.face[o.room];
                let to = &mut self.next[o.room];
                if o.from == NOWHERE {
                    to[0] += BOUNCE * part;
                    to[1] += SUN_BOUNCE * part * o.sun;
                } else {
                    to[0] += BOUNCE * part * self.level[o.from][0];
                    to[1] += BOUNCE * part * self.level[o.from][1];
                }
            }
            for r in 0..rooms {
                self.level[r] = [self.next[r][0].min(MOST), self.next[r][1].min(MOST)];
            }
        }
        // the block: the house,
        let (cx, cy) = (s.lcx - s.fy * h.a0 + s.fx * h.f0 - ox, s.lcy + s.fx * h.a0 + s.fy * h.f0 - oy);
        let over = if high == h.storeys { h.over } else { 0.0 };
        let head = [
            cx * 0.01, h.floor_z(0) * 0.01, cy * 0.01, seen[0],
            -s.fy, s.fx, (h.a1 - h.a0) * 0.01, (h.f1 - h.f0) * 0.01,
            run * 0.01, low as f64, (high - low) as f64, (if high == h.storeys { h.top() } else { h.floor_z(high) } - h.floor_z(0)) * 0.01,
            0.0, 0.0, 0.0, 0.0,
            over * 0.01, seen[1], 0.0, 0.0,
        ];
        let o = n * HEAD * 4;
        for i in 0..head.len() {
            out[o + i] = head[i] as f32;
        }
        // its rooms and their openings
        for k in low..high {
            out[o + 12 + k - low] = self.rects as f32;
            for r in 0..plan.floors[k].rooms.len() {
                let me = first[k - low] + r;
                let from = self.lights;
                for m in 0..self.openings.len() {
                    let q = self.openings[m];
                    if q.room != me || self.lights >= LIGHTS || q.part <= 0.01 {
                        continue;
                    }
                    let (sky, sunny) = if q.from == NOWHERE { (q.part, -1.0 - q.sun) } else { (q.part * self.level[q.from][0], q.part * self.level[q.from][1]) };
                    if q.from != NOWHERE && sky + sunny < 0.004 {
                        continue;
                    }
                    let at = (HOUSES * HEAD + RECTS * 2 + self.lights * 2) * 4;
                    let v = [
                        (q.at[0] - h.a0) * 0.01, (q.at[1] - h.f0) * 0.01, (q.at[2] - h.floor_z(0)) * 0.01, q.way as f64,
                        q.half * 0.01, q.high * 0.01, sky, sunny,
                    ];
                    for i in 0..8 {
                        out[at + i] = v[i] as f32;
                    }
                    self.lights += 1;
                }
                for q in 0..plan.floors[k].rooms[r].rects.len() {
                    if self.rects >= RECTS {
                        break;
                    }
                    let b = rect(h, plan, k, plan.floors[k].rooms[r].rects[q]);
                    let at = (HOUSES * HEAD + self.rects * 2) * 4;
                    let v = [
                        (b.a0 - h.a0) * 0.01, (b.a1 - h.a0) * 0.01, (b.f0 - h.f0) * 0.01, (b.f1 - h.f0) * 0.01,
                        from as f64, (self.lights - from) as f64, self.level[me][0], self.level[me][1],
                    ];
                    for i in 0..8 {
                        out[at + i] = v[i] as f32;
                    }
                    self.rects += 1;
                    let (a, f) = crate::housewalk::to_local(s, eye[0], eye[1]);
                    if n == 0 && k == here && eye[2] < h.top() && b.has(a, f) {
                        self.inside = self.level[me][0] + 3.0 * self.level[me][1];
                    }
                }
            }
        }
        out[o + 12 + high - low] = self.rects as f32;
    }

    // An opening of storey `cut.floor`, whose rooms begin at `first`; `part` of it is open.
    fn opening(&mut self, h: &HouseWalk, plan: &HousePlan, cut: &Cut, part: f64, first: usize, sun: [f64; 3]) {
        let part = part * (1.0 - covered(h, cut));
        if part <= 0.01 || cut.hi - cut.lo < 1.0 || cut.z1 - cut.z0 < 1.0 {
            return;
        }
        let k = cut.floor;
        let (u, v, z) = ((cut.lo + cut.hi) * 0.5, (cut.t0 + cut.t1) * 0.5, (cut.z0 + cut.z1) * 0.5);
        let at = |v: f64| if cut.along_i { [u, v, z] } else { [v, u, z] };
        // the rooms on its low side (whose light it lets through towards higher v is the other's) and its high one
        let side = |v: f64| {
            let p = at(v);
            if h.inside_footprint(p[0], p[1]) || k + 1 == h.storeys && h.over > 0.0 { room_of(h, plan, k, p[0], p[1]).map(|r| first + r) } else { None }
        };
        let low = if cut.side == 0 || cut.side == 2 { None } else { side(cut.t0 - 5.0) };
        let high = if cut.side == 1 || cut.side == 3 { None } else { side(cut.t1 + 5.0) };
        let (half, tall) = ((cut.hi - cut.lo) * 0.5, (cut.z1 - cut.z0) * 0.5);
        let s = &h.spec;
        // the way out of the house through it, in the world
        let out = if cut.along_i { (s.fx, s.fy) } else { (-s.fy, s.fx) };
        let facing = out.0 * sun[0] + out.1 * sun[2];
        let up = if cut.along_i { 0 } else { 2 };
        if let Some(r) = high {
            // it comes in towards higher v, from the outside or from the room on the low side
            let from = if cut.side >= 0 { NOWHERE } else { low.unwrap_or(NOWHERE) };
            if cut.side >= 0 || low.is_some() {
                self.openings.push(Opening { at: at(if cut.side >= 0 { cut.t0 } else { v }), way: up, half: half, high: tall, part: part, room: r, from: from, sun: (-facing).max(0.0) });
            }
        }
        if let Some(r) = low {
            let from = if cut.side >= 0 { NOWHERE } else { high.unwrap_or(NOWHERE) };
            if cut.side >= 0 || high.is_some() {
                self.openings.push(Opening { at: at(if cut.side >= 0 { cut.t1 } else { v }), way: up + 1, half: half, high: tall, part: part, room: r, from: from, sun: facing.max(0.0) });
            }
        }
    }
}

// A piece of a room in the house's frame, out to the middle of the walls between rooms and to the outer face of the others: so the sides of
// every hole in a wall are in a room too.
fn rect(h: &HouseWalk, plan: &HousePlan, k: usize, x: [f64; 4]) -> Block {
    let (cw, ch) = (plan.cw as f64, plan.ch as f64);
    let (a0, a1, f0, f1) = h.foot(k);
    let a = |i: f64| if i <= 0.01 { a0 } else if i >= cw - 0.01 { a1 } else { h.a0 + (h.a1 - h.a0) * (i + 0.5) / cw };
    let f = |j: f64| if j <= 0.01 { f0 } else if j >= ch - 0.01 { f1 } else { h.f0 + (h.f1 - h.f0) * (j + 0.5) / ch };
    Block::new(a(x[0]), a(x[2]), f(x[1]), f(x[3]), h.floor_z(k), h.ceil_z(k))
}

fn room_of(h: &HouseWalk, plan: &HousePlan, k: usize, a: f64, f: f64) -> Option<usize> {
    let r = plan.floors[k].room_at((a - h.a0) * (plan.cw as f64) / (h.a1 - h.a0), (f - h.f0) * (plan.ch as f64) / (h.f1 - h.f0), plan.cw, plan.ch);
    if r < 0 { None } else { Some(r as usize) }
}

// How much of doorway `c` is open.
fn ajar(h: &HouseWalk, c: usize) -> f64 {
    for n in 0..h.doors.len() {
        let d = &h.doors[n];
        if d.cut == c {
            return if d.hp <= 0.0 { 1.0 } else { d.swing };
        }
    }
    1.0
}

// How much of an opening is nailed up.
fn covered(h: &HouseWalk, cut: &Cut) -> f64 {
    let mut sum = 0.0;
    for n in 0..h.boards.len() {
        let b = &h.boards[n].b;
        let (lo, hi, t0, t1) = if cut.along_i { (b.a0, b.a1, b.f0, b.f1) } else { (b.f0, b.f1, b.a0, b.a1) };
        if h.boards[n].sight && t1 > cut.t0 - 12.0 && t0 < cut.t1 + 12.0 {
            sum += (hi.min(cut.hi) - lo.max(cut.lo)).max(0.0) * (b.z1.min(cut.z1) - b.z0.max(cut.z0)).max(0.0);
        }
    }
    (sum / ((cut.hi - cut.lo) * (cut.z1 - cut.z0)).max(1.0)).min(1.0)
}
