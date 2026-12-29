// stairlooks - how the stairs of the open houses look (docs/design/stairs.md): a finish for each kind of building, and four for homes. The shapes, and
// what stops a walker, are stairs.rs's: every step, banister and guard rail here is drawn from the same numbers.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3};
use worldgen::civic::{flats, BARN, FIRE, FREIGHTER, HARBOUR_OFFICE, LIGHTHOUSE, LODGE, POLICE, POWER, SCHOOL, TRANSMITTER, WAREHOUSE};
use worldgen::hash::hash2;
use worldgen::outposts::WATCH;

use crate::civic::SERVICE;
use crate::flats::STAIRWELL;
use crate::gfx::Pal;
use crate::roompaint;
use crate::housewalk::{DoorStep, HouseWalk, PLATFORM, SLAB, TREAD_RUN};
use crate::shapes::{quad_pts, tri_pts};
use crate::sites::CONTROL;
use crate::stairs::{Flight, Ramp, POST, RAIL_T, RAIL_UP, TURN_STEPS};
use crate::town::{Frame, HouseSpec};

const DEGREES: f64 = 57.29577951308232;

#[derive(Clone, Copy, PartialEq)]
pub enum Finish {
    Oak,      // oak treads, the rest painted white
    Dark,     // stained dark, with a runner held by brass rods
    Pine,     // pale wood and painted risers
    Modern,   // thick planks on two black beams, and a rail of thin rods
    Concrete, // a stairwell's: worn treads, a painted edge, flat bars
    Steel,    // gratings on channels, tube rails
    Timber,   // planks on heavy strings
    Iron,     // cast, round a post
}

impl Finish {
    // Can one see and walk under it?
    pub fn open(self) -> bool {
        matches!(self, Finish::Modern | Finish::Steel | Finish::Timber | Finish::Iron)
    }
}

pub fn finish(s: &HouseSpec) -> Finish {
    if s.civic == CONTROL || s.civic == TRANSMITTER || s.civic == FREIGHTER {
        Finish::Steel
    } else if s.civic == WATCH || s.civic == LODGE || s.civic == BARN || s.civic == WAREHOUSE {
        Finish::Timber
    } else if s.civic == LIGHTHOUSE {
        Finish::Iron
    } else if s.civic == HARBOUR_OFFICE {
        Finish::Dark
    } else if !worldgen::civic::homes(s.civic) || flats(s.civic) {
        Finish::Concrete
    } else {
        let t = hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 7301);
        if t < 0.32 {
            Finish::Oak
        } else if t < 0.58 {
            Finish::Dark
        } else if t < 0.78 {
            Finish::Pine
        } else {
            Finish::Modern
        }
    }
}

// The colours of a finish.
struct Skin {
    kind: Finish,
    tread: Color,
    riser: Color,
    string: Color, // the boards or channels along its sides
    panel: Color,  // what closes it below, or its underside
    bar: Color,    // balusters
    rail: Color,   // handrails and the caps of posts
    edge: Color,   // the front of a step, or a runner
    plastered: bool, // a dark one's panels, not of its wood
}

// Its parts that are painted in some finishes and bare in others.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Riser,
    Panel,
    Frame, // strings, balusters and posts
}

impl Skin {
    // The material of a part of a wooden one: bare wood shows its grain, paint covers it.
    fn coat(&self, part: Part) -> u8 {
        let painted = match self.kind {
            Finish::Oak => true,
            Finish::Pine => part != Part::Frame,
            _ => part == Part::Panel && self.plastered,
        };
        if painted { MAT_PLAIN | MAT_INDOOR } else { MAT_WOOD | MAT_INDOOR }
    }
}

fn skin(pal: &Pal, s: &HouseSpec) -> Skin {
    let kind = finish(s);
    let c = |v: u32| roompaint::aged(pal, v);
    let of = |tread: u32, riser: u32, string: u32, panel: u32, bar: u32, rail: u32, edge: u32| Skin { kind: kind, tread: c(tread), riser: c(riser), string: c(string), panel: c(panel), bar: c(bar), rail: c(rail), edge: c(edge), plastered: false };
    let pick = hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 7302);
    match kind {
        Finish::Oak => {
            let mut k = of(0xa58566, 0xe6e0d2, 0xe6e0d2, 0xdcd6c7, 0xeae5d8, 0x7a5f47, 0xa58566);
            if pal.rich {
                // the paint is that of the frames
                let paint = roompaint::woodwork(pal, s);
                k.riser = paint.scaled(0.92);
                k.string = paint;
                k.panel = paint.scaled(0.96);
                k.bar = paint;
            }
            k
        }
        Finish::Dark => {
            let runner = if pick < 0.35 { 0x9a4540 } else if pick < 0.7 { 0x4f7a67 } else { 0x4d6690 };
            of(0x86694d, 0x755a42, 0x7a5f46, 0x846850, 0x755a42, 0x5f4937, runner)
        }
        Finish::Pine => {
            let paint = if pick < 0.4 { 0x9db1a4 } else if pick < 0.7 { 0xa9b6c4 } else { 0xd9c79b };
            of(0xc99c66, paint, 0xc08f58, paint, 0xcfa673, 0xb07a44, 0xc99c66)
        }
        Finish::Modern => of(0xb39370, 0x2c2e30, 0x2c2e30, 0x2c2e30, 0x2c2e30, 0xa3835f, 0xb39370),
        Finish::Concrete => {
            // the paint of a stairwell: what the edge of its steps and its bars have
            let (paint, edge) = match s.civic {
                POLICE => (0x50687c, 0x46586a),
                SCHOOL => (0x5f8a78, 0x8a4a34),
                FIRE => (0x8c3f35, 0x7c3a30),
                POWER => (0x6b7178, 0xb9973a),
                k if flats(k) => {
                    if pick < 0.5 { (0x4f7a83, 0x8a4a34) } else { (0x5d7d58, 0x7d4636) }
                }
                _ => (0x64706b, 0x5d655f),
            };
            of(0xa9a59b, 0x9a968c, 0xc9c6bb, 0xdedbd0, paint, 0x5b2f20, edge)
        }
        Finish::Steel => match s.civic {
            CONTROL if pal.rich => of(0x5d646a, 0x4c5358, 0x70797f, 0x70797f, 0x77827c, 0xb59540, 0xb59540), // (only what a hand holds is yellow still)
            CONTROL => of(0x5d646a, 0x4c5358, 0x70797f, 0x70797f, 0xd1a42e, 0xd9ad33, 0xd9ad33),
            FREIGHTER => of(0x5a544c, 0x4c4640, 0x86897f, 0x86897f, 0xb9b7a8, 0xb9b7a8, 0x8f8b7c),
            _ => of(0x565c58, 0x464b48, 0x4f6a5b, 0x4f6a5b, 0x4f6a5b, 0x3f574a, 0xb9973a),
        },
        Finish::Timber => {
            if s.civic == LODGE {
                of(0x94785a, 0x775f47, 0x6d5640, 0x6d5640, 0x806750, 0x5e4a38, 0x94785a)
            } else {
                of(0x9c8361, 0x7f6a4d, 0x7c6547, 0x7c6547, 0x8d7553, 0x6b573d, 0x9c8361)
            }
        }
        Finish::Iron => of(0x474d4c, 0x3a403f, 0x3f5650, 0x3f5650, 0x3f5650, 0x6e4c2b, 0x5a6462),
    }
}

// ---------------------------------------------------------------- drawing in a flight's frame

struct Pen<'a> {
    b: &'a mut Batch,
    fr: &'a Frame,
    s: Flight,
}

impl Pen<'_> {
    fn at(&self, u: f64, v: f64, z: f64) -> Vec3 {
        let (a, f) = self.s.place(u, v);
        self.fr.at(a, f, z)
    }

    fn cube(&mut self, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64, col: Color) {
        let k = self.s.block(u0, u1, v0, v1, z0, z1);
        self.fr.cuboid(self.b, k.a0, k.a1, k.f0, k.f1, z0, z1, col);
    }

    // An upright bar: its four sides alone, for there are many.
    fn upright(&mut self, u: f64, v: f64, half: f64, z0: f64, z1: f64, col: Color) {
        self.taper(u, v, half, half, z0, z1, col);
    }

    // One that is `low` to each side at its foot and `high` at its head.
    fn taper(&mut self, u: f64, v: f64, low: f64, high: f64, z0: f64, z1: f64, col: Color) {
        if z1 - z0 < 0.2 {
            return;
        }
        let c = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let inside = self.at(u, v, (z0 + z1) * 0.5);
        for i in 0..4 {
            let (p, q) = (c[i], c[(i + 1) % 4]);
            let (a, d) = (self.at(u + p.0 * low, v + p.1 * low, z0), self.at(u + q.0 * low, v + q.1 * low, z0));
            let (e, g) = (self.at(u + q.0 * high, v + q.1 * high, z1), self.at(u + p.0 * high, v + p.1 * high, z1));
            quad_pts(self.b, a, d, e, g, inside, col);
        }
    }

    fn quad(&mut self, p: [[f64; 3]; 4], inside: [f64; 3], col: Color) {
        let q = [self.at(p[0][0], p[0][1], p[0][2]), self.at(p[1][0], p[1][1], p[1][2]), self.at(p[2][0], p[2][1], p[2][2]), self.at(p[3][0], p[3][1], p[3][2])];
        let i = self.at(inside[0], inside[1], inside[2]);
        quad_pts(self.b, q[0], q[1], q[2], q[3], i, col);
    }

    fn tri(&mut self, p: [[f64; 3]; 3], inside: [f64; 3], col: Color) {
        let q = [self.at(p[0][0], p[0][1], p[0][2]), self.at(p[1][0], p[1][1], p[1][2]), self.at(p[2][0], p[2][1], p[2][2])];
        let i = self.at(inside[0], inside[1], inside[2]);
        tri_pts(self.b, q[0], q[1], q[2], i, col);
    }

    // A sloping board between two points, which are the middle of its top: `half` its width to each side, plumb at its ends.
    fn beam(&mut self, p: [f64; 3], q: [f64; 3], half: f64, thick: f64, col: Color) {
        let (du, dv) = (q[0] - p[0], q[1] - p[1]);
        let len = (du * du + dv * dv).sqrt();
        if len < 0.05 {
            return;
        }
        let (su, sv) = (-dv / len * half, du / len * half);
        let c = |e: [f64; 3], side: f64, down: f64| [e[0] + su * side, e[1] + sv * side, e[2] - down];
        let mid = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5, (p[2] + q[2]) * 0.5 - thick * 0.5];
        self.quad([c(p, -1.0, 0.0), c(q, -1.0, 0.0), c(q, 1.0, 0.0), c(p, 1.0, 0.0)], mid, col);
        self.quad([c(p, -1.0, thick), c(q, -1.0, thick), c(q, 1.0, thick), c(p, 1.0, thick)], mid, col);
        for side in [-1.0, 1.0] {
            self.quad([c(p, side, 0.0), c(q, side, 0.0), c(q, side, thick), c(p, side, thick)], mid, col);
        }
        for e in [p, q] {
            self.quad([c(e, -1.0, 0.0), c(e, 1.0, 0.0), c(e, 1.0, thick), c(e, -1.0, thick)], mid, col);
        }
    }
}

// A straight run of steps, from u0 towards u1 over v0..v1, the first `h` above z.
#[derive(Clone, Copy)]
struct Run {
    u0: f64,
    u1: f64,
    v0: f64,
    v1: f64,
    z: f64,
    h: f64,
    n: usize,
    last: bool, // one more riser at its end, up to a landing or the floor
}

impl Run {
    fn go(&self) -> f64 {
        (self.u1 - self.u0) / (self.n as f64)
    }

    // Where step k begins, and the line through the inner corners of the steps there.
    fn u(&self, k: usize) -> f64 {
        self.u0 + self.go() * (k as f64)
    }

    fn corner(&self, u: f64) -> f64 {
        self.z + self.h * (u - self.u0) / self.go()
    }
}

fn run(p: &mut Pen, k: &Skin, r: &Run) {
    let dir = if r.u1 > r.u0 { 1.0 } else { -1.0 };
    let (v0, v1) = (r.v0, r.v1);
    let wood = matches!(k.kind, Finish::Oak | Finish::Dark | Finish::Pine);
    let closed = p.s.closed();
    let floor = p.s.b.z0;
    let under = |u: f64| if closed { floor } else { r.corner(u) - 5.0 };
    let vm = (v0 + v1) * 0.5;
    if k.kind == Finish::Concrete || wood {
        let thick = if wood { 1.7 } else { 0.0 };
        for n in 0..r.n + r.last as usize {
            let (a, z) = (r.u(n), r.z + r.h * (n as f64));
            // (the one up to a landing or the floor stands before its edge, not in it, nor in the end of an open door's leaf, 0.15 before it)
            let a = if n == r.n { a - dir * 0.27 } else { a };
            // the riser
            p.b.mat = if wood { k.coat(Part::Riser) } else { MAT_PLASTER | MAT_INDOOR };
            p.quad([[a, v0, z], [a, v1, z], [a, v1, z + r.h - thick], [a, v0, z + r.h - thick]], [a + dir * 5.0, vm, z], k.riser);
            if n == r.n {
                break;
            }
            let (e, top) = (r.u(n + 1), z + r.h);
            if wood {
                // (its ends and its underside are never seen)
                p.b.mat = MAT_WOOD | MAT_INDOOR;
                let nose = a - dir * 1.4;
                p.quad([[nose, v0, top], [e, v0, top], [e, v1, top], [nose, v1, top]], [a, vm, top - 9.0], k.tread);
                p.quad([[nose, v0, top - thick], [nose, v1, top - thick], [nose, v1, top], [nose, v0, top]], [e, vm, top], k.tread);
                if k.kind == Finish::Dark {
                    // the runner, and the rod that holds it
                    let w = (v1 - v0) * 0.2;
                    p.b.mat = MAT_PLAIN | MAT_INDOOR;
                    let (c0, c1, nose, low) = (v0 + w, v1 - w, a - dir * 1.7, top - thick - 0.2);
                    let inside = [a + dir * 4.0, vm, z];
                    p.quad([[nose, c0, top + 0.3], [e, c0, top + 0.3], [e, c1, top + 0.3], [nose, c1, top + 0.3]], inside, k.edge);
                    p.quad([[nose, c0, low], [nose, c1, low], [nose, c1, top + 0.3], [nose, c0, top + 0.3]], inside, k.edge);
                    p.quad([[a - dir * 0.4, c0, z], [a - dir * 0.4, c1, z], [a - dir * 0.4, c1, low], [a - dir * 0.4, c0, low]], inside, k.edge.scaled(0.9));
                    let (r0, r1, front) = (c0 - 1.5, c1 + 1.5, a - dir * 1.0);
                    let brass = Color::rgb(176, 141, 62);
                    p.quad([[front, r0, z + 0.4], [front, r1, z + 0.4], [front, r1, z + 1.1], [front, r0, z + 1.1]], inside, brass);
                    p.quad([[front, r0, z + 1.1], [front, r1, z + 1.1], [a, r1, z + 1.1], [a, r0, z + 1.1]], inside, brass);
                }
            } else {
                p.quad([[a, v0, top], [e, v0, top], [e, v1, top], [a, v1, top]], [a, vm, top - 9.0], k.tread);
                // its painted edge, over the front
                p.b.mat = MAT_PLAIN | MAT_INDOOR;
                p.cube(a - dir * 0.35, a + dir * 2.6, v0 + 0.4, v1 - 0.4, top - 2.2, top + 0.25, k.edge);
            }
            if wood {
                continue; // (its strings cover the ends of the steps)
            }
            p.b.mat = MAT_PLASTER | MAT_INDOOR;
            for (v, out) in [(v0 + 0.3, 1.0), (v1 - 0.3, -1.0)] {
                p.quad([[a, v, under(a)], [e, v, under(e)], [e, v, top], [a, v, top]], [a, v + out * 5.0, top], k.string);
            }
        }
        // the underside is one slope; a closed one has a back
        if !closed {
            let (a, e) = (r.u0, r.u1);
            p.b.mat = MAT_PLASTER | MAT_INDOOR;
            p.quad([[a, v0, under(a)], [e, v0, under(e)], [e, v1, under(e)], [a, v1, under(a)]], [(a + e) * 0.5, vm, under(e) + 90.0], k.panel);
        }
        if !r.last {
            p.b.mat = if wood { MAT_WOOD | MAT_INDOOR } else { MAT_PLASTER | MAT_INDOOR };
            let top = r.z + r.h * (r.n as f64);
            p.quad([[r.u1, v0, under(r.u1)], [r.u1, v1, under(r.u1)], [r.u1, v1, top - thick], [r.u1, v0, top - thick]], [r.u1 - dir * 5.0, vm, top], k.panel);
        }
        return;
    }
    // open ones: steps between or on what carries them
    p.b.mat = if k.kind == Finish::Steel || k.kind == Finish::Iron { MAT_PLAIN | MAT_INDOOR } else { MAT_WOOD | MAT_INDOOR };
    let thick = if k.kind == Finish::Steel { 1.3 } else { 3.0 };
    for n in 0..r.n {
        let (a, e, top) = (r.u(n), r.u(n + 1), r.z + r.h * ((n + 1) as f64));
        // (the last of a straight one ends at the floor's edge)
        let over = if n + 1 == r.n && !r.last { 0.0 } else { 1.0 };
        p.cube(a - dir * 1.2, e + dir * over, v0 + 1.0, v1 - 1.0, top - thick, top, k.tread);
        if k.kind == Finish::Steel {
            // the grating's bars, and the edge one looks for with the foot
            for q in 1..4 {
                let u = a + (e - a) * (q as f64) / 4.0;
                p.cube(u - 0.35, u + 0.35, v0 + 2.0, v1 - 2.0, top, top + 0.2, k.riser);
            }
            p.cube(a - dir * 1.6, a + dir * 0.6, v0 + 1.4, v1 - 1.4, top - 2.0, top + 0.3, k.edge);
        } else if k.kind == Finish::Modern {
            let deep = top - thick - r.corner((a + e) * 0.5) + 1.5;
            p.b.mat = MAT_PLAIN | MAT_INDOOR;
            for t in [0.25, 0.75] {
                let v = v0 + (v1 - v0) * t;
                p.upright((a + e) * 0.5, v, 1.4, top - thick - deep, top - thick, k.string);
            }
            p.b.mat = MAT_WOOD | MAT_INDOOR;
        }
    }
    let line = |u: f64, up: f64| r.corner(u) + up;
    if k.kind == Finish::Modern {
        p.b.mat = MAT_PLAIN | MAT_INDOOR;
        for t in [0.25, 0.75] {
            let v = v0 + (v1 - v0) * t;
            p.beam([r.u0, v, line(r.u0, -1.0)], [r.u1 - dir * 0.5, v, line(r.u1 - dir * 0.5, -1.0)], 1.5, 5.0, k.string);
        }
    } else {
        let (half, up, deep) = if k.kind == Finish::Steel { (0.7, 6.5, 9.5) } else { (1.5, 7.0, 12.5) };
        for v in [v0 + half + 0.2, v1 - half - 0.2] {
            // (its foot stands on the floor, its head ends under the rail of the hole)
            p.beam([r.u0 - dir * 0.6, v, line(r.u0, up - 0.6)], [r.u1, v, line(r.u1, up).min(p.s.b.z1 + 3.0)], half, deep, k.string);
        }
    }
}

// ---------------------------------------------------------------- rails

// The bars of a rail from (u0, v0) to (u1, v1), whose feet are at `low` and heads at `high` above the slope z0..z1. `skirt`: down to this height instead.
fn bars(p: &mut Pen, k: &Skin, from: [f64; 3], to: [f64; 3], skirt: Option<f64>, top: f64) {
    let len = ((to[0] - from[0]) * (to[0] - from[0]) + (to[1] - from[1]) * (to[1] - from[1])).sqrt();
    if len < 5.0 {
        return;
    }
    let (gap, low) = match k.kind {
        Finish::Oak | Finish::Dark | Finish::Pine => (7.5, 4.0),
        Finish::Modern => (6.5, -2.0),
        Finish::Concrete => (8.0, 0.0),
        Finish::Steel => (26.0, 2.0),
        Finish::Timber => (24.0, 2.0),
        Finish::Iron => (9.0, 0.0),
    };
    let gap = if skirt.is_some() && gap > 12.0 { 8.0 } else { gap };
    let n = ((len / gap).round() as usize).max(1);
    let at = |t: f64, up: f64| [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t, from[2] + (to[2] - from[2]) * t + up];
    p.b.mat = if matches!(k.kind, Finish::Modern | Finish::Concrete | Finish::Steel | Finish::Iron) { MAT_PLAIN | MAT_INDOOR } else { MAT_WOOD | MAT_INDOOR };
    if matches!(k.kind, Finish::Oak | Finish::Pine) {
        p.b.mat = k.coat(Part::Frame);
    }
    for i in 0..n {
        let c = at((i as f64 + 0.5) / (n as f64), 0.0);
        let z0 = match skirt {
            Some(z) => z,
            None => c[2] + low,
        };
        let z1 = c[2] + RAIL_UP - 2.0;
        match k.kind {
            Finish::Oak | Finish::Dark => {
                // turned: thick at both ends, with a waist
                let waist = z0 + (z1 - z0).max(1.0) * 0.36;
                p.taper(c[0], c[1], 1.1, 0.42, z0, waist, k.bar);
                p.taper(c[0], c[1], 0.42, 0.95, waist, z1, k.bar);
            }
            Finish::Pine => p.upright(c[0], c[1], 0.8, z0, z1, k.bar),
            Finish::Modern => p.upright(c[0], c[1], 0.35, z0, z1, k.bar),
            Finish::Concrete => p.upright(c[0], c[1], 0.45, z0, z1, k.bar),
            Finish::Steel => p.upright(c[0], c[1], 0.75, z0, z1, k.bar),
            Finish::Timber => p.upright(c[0], c[1], 1.3, z0, z1, k.bar),
            Finish::Iron => p.upright(c[0], c[1], 0.5, z0, z1, k.bar),
        }
    }
    // and what runs along them
    let (a, b) = (at(0.0, 0.0), at(1.0, 0.0));
    let up = |e: [f64; 3], z: f64| [e[0], e[1], (e[2] + z).min(top)];
    match k.kind {
        Finish::Steel => {
            for z in [RAIL_UP, RAIL_UP * 0.55] {
                p.beam(up(a, z), up(b, z), 0.9, 1.8, k.rail);
            }
        }
        Finish::Timber => {
            p.beam(up(a, RAIL_UP), up(b, RAIL_UP), 1.9, 3.0, k.rail);
            p.beam(up(a, RAIL_UP * 0.55), up(b, RAIL_UP * 0.55), 0.8, 4.0, k.rail);
        }
        Finish::Concrete => {
            p.beam(up(a, 3.0), up(b, 3.0), 0.6, 1.0, k.bar);
            p.beam(up(a, RAIL_UP - 2.0), up(b, RAIL_UP - 2.0), 0.7, 0.8, k.bar);
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.beam(up(a, RAIL_UP), up(b, RAIL_UP), 1.4, 2.0, k.rail);
        }
        Finish::Modern => {
            p.beam(up(a, 0.0), up(b, 0.0), 0.5, 1.6, k.bar);
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.beam(up(a, RAIL_UP), up(b, RAIL_UP), 1.3, 2.4, k.rail);
        }
        Finish::Iron => {
            p.beam(up(a, 1.5), up(b, 1.5), 0.6, 1.2, k.bar);
            p.beam(up(a, RAIL_UP), up(b, RAIL_UP), 1.1, 1.8, k.rail);
        }
        _ => {
            // a moulded handrail: broad on top, a fillet under it
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.beam(up(a, RAIL_UP), up(b, RAIL_UP), 1.6, 1.7, k.rail);
            p.beam(up(a, RAIL_UP - 1.7), up(b, RAIL_UP - 1.7), 0.9, 1.1, k.rail);
        }
    }
}

// The post at the end of a rail.
fn newel(p: &mut Pen, k: &Skin, u: f64, v: f64, z0: f64, z1: f64) {
    match k.kind {
        Finish::Oak | Finish::Dark | Finish::Pine => {
            let body = if k.kind == Finish::Oak { k.string } else { k.bar };
            p.b.mat = k.coat(Part::Frame);
            p.cube(u - 2.2, u + 2.2, v - 2.2, v + 2.2, z0, z1, body);
            p.cube(u - 2.6, u + 2.6, v - 2.6, v + 2.6, z0, z0 + 6.0, body);
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.cube(u - 2.9, u + 2.9, v - 2.9, v + 2.9, z1, z1 + 1.4, k.rail);
            // (1.8 from the post's middle an open door's leaf may stand)
            p.cube(u - 1.65, u + 1.65, v - 1.65, v + 1.65, z1 + 1.4, z1 + 3.8, k.rail);
        }
        Finish::Timber => {
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.cube(u - 2.4, u + 2.4, v - 2.4, v + 2.4, z0, z1 + 1.0, k.string);
        }
        Finish::Modern | Finish::Concrete => {
            p.b.mat = MAT_PLAIN | MAT_INDOOR;
            p.cube(u - 0.9, u + 0.9, v - 0.9, v + 0.9, z0, z1 - 1.0, k.bar);
        }
        Finish::Steel | Finish::Iron => {
            p.b.mat = MAT_PLAIN | MAT_INDOOR;
            p.cube(u - 1.0, u + 1.0, v - 1.0, v + 1.0, z0, z1 - 1.0, k.bar);
        }
    }
}

fn banister(p: &mut Pen, k: &Skin, r: &Ramp) {
    let v = (r.v0 + r.v1) * 0.5;
    let along = r.u1 - r.u0 > r.v1 - r.v0;
    let (from, to) = if along { ([r.u0, v, r.z0], [r.u1, v, r.z1]) } else { ([(r.u0 + r.u1) * 0.5, r.v0, r.z0], [(r.u0 + r.u1) * 0.5, r.v1, r.z1]) };
    let own = if along { p.s.skirt[if r.v0 < 0.0 { 0 } else { 1 }] && (r.v0 < 0.0 || r.v0 >= p.s.wide()) } else { p.s.skirt[2] && r.u0 >= p.s.run() };
    let wood = matches!(k.kind, Finish::Oak | Finish::Dark | Finish::Pine);
    // (wooden ones have a panel there)
    let skirt = if own && !wood { Some(p.s.b.z0) } else { None };
    bars(p, k, from, to, skirt, 1.0e9);
}

// ---------------------------------------------------------------- the flights

// The board along a side of a wooden one: over the ends of the steps, with the balusters on it and a panel below where it is closed. `wall`: a skirting
// on the wall instead.
fn string(p: &mut Pen, k: &Skin, r: &Ramp, v0: f64, wall: bool, panel: bool) {
    let u0 = r.u0.max(0.0);
    let t = |u: f64| r.z0 + (r.z1 - r.z0) * ((u - r.u0) / (r.u1 - r.u0)).max(0.0).min(1.0);
    let end = p.s.run();
    p.b.mat = k.coat(Part::Frame);
    if wall {
        let v = if v0 < 1.0 { 0.5 } else { p.s.wide() - 0.5 };
        p.beam([u0, v, t(u0) + 8.0], [r.u1, v, t(r.u1) + 8.0], 0.4, 14.0, k.string);
        return;
    }
    let v = v0 + RAIL_T * 0.5;
    // up to the ceiling's edge
    let top = p.s.b.z1 + 0.6;
    // (a hair off the hole's edge, where the end of the ceiling is)
    p.beam([u0, v, t(u0) + 4.5], [r.u1, v, (t(r.u1) + 4.5).min(top)], 1.4, 14.0, k.string);
    if !panel {
        return;
    }
    p.b.mat = k.coat(Part::Panel);
    let z0 = p.s.b.z0;
    let steps = 6;
    let face = |p: &mut Pen, v: f64, out: f64, a: f64, e: f64, low: f64, down: f64, col: Color| {
        let (h0, h1) = (t(a) - down, t(e) - down);
        if h1.max(h0) <= low {
            return;
        }
        // (where the slope begins below `low`, from where it comes up through it)
        let a = if h0 < low { a + (e - a) * (low - h0) / (h1 - h0) } else { a };
        p.quad([[a, v, low], [e, v, low], [e, v, h1], [a, v, h0.max(low)]], [(a + e) * 0.5, v - out * 5.0, low], col);
    };
    // both faces of the panel, in fields between rails
    for (at, out) in [(v - 0.9, -1.0), (v + 0.9, 1.0)] {
        for n in 0..steps {
            let (a, e) = (u0 + (end - u0) * (n as f64) / (steps as f64), u0 + (end - u0) * ((n + 1) as f64) / (steps as f64));
            face(p, at, out, a, e, z0, 9.0, k.panel);
            let seen = if v0 < 0.0 { out < 0.0 } else { out > 0.0 };
            if seen && t(a) - 20.0 > z0 + 14.0 {
                face(p, at + out * 0.3, out, a + 3.0, e - 3.0, z0 + 9.0, 15.0, k.panel.scaled(0.93));
            }
        }
    }
    // its foot, and its upright end
    p.b.mat = k.coat(Part::Frame);
    let (a, e) = (u0 + (z0 + 7.0 + 9.5 - t(u0)).max(0.0) / ((t(end) - t(u0)) / (end - u0)), end);
    p.cube(a.min(e - 1.0), e, v - 1.4, v + 1.4, z0, z0 + 6.0, k.string);
    p.cube(e - 2.6, e, v - 1.45, v + 1.45, z0 + 6.0, t(e) - 8.0, k.string);
}

// The foot of one that goes round a corner: steps cut like the slices of a cake, round the post.
fn winders(p: &mut Pen, k: &Skin, h: f64) {
    let (deep, w) = (p.s.turn_deep(), p.s.wide());
    let far = p.s.turn == 1;
    let put = |x: f64, y: f64| (-x, if far { w - y } else { y }); // from the post: x out of the hole, y across
    let hit = |t: f64| {
        let (c, s) = (cos((t / DEGREES) as f32) as f64, sin((t / DEGREES) as f32) as f64);
        let far = if c < 1.0e-4 { w / s } else if s < 1.0e-4 { deep / c } else { (deep / c).min(w / s) };
        (c * far, s * far)
    };
    let corner = (atan2(w as f32, deep as f32) as f64) * DEGREES;
    let z = p.s.b.z0;
    let open = k.kind == Finish::Modern;
    p.b.mat = MAT_WOOD | MAT_INDOOR;
    for n in 0..TURN_STEPS {
        let (t0, t1) = (90.0 * (n as f64) / (TURN_STEPS as f64), 90.0 * ((n + 1) as f64) / (TURN_STEPS as f64));
        let top = z + h * ((n + 1) as f64);
        let mut rim = vec![hit(t0)];
        if corner > t0 + 0.5 && corner < t1 - 0.5 {
            rim.push((deep, w));
        }
        rim.push(hit(t1));
        let (a, b) = (rim[0], rim[rim.len() - 1]);
        let mid = ((a.0 + b.0) * 0.4, (a.1 + b.1) * 0.4);
        let m = put(mid.0, mid.1);
        let inside = [m.0, m.1, top - 20.0];
        let c = put(0.0, 0.0);
        for q in 0..rim.len() - 1 {
            let (e, f) = (put(rim[q].0, rim[q].1), put(rim[q + 1].0, rim[q + 1].1));
            p.tri([[c.0, c.1, top], [e.0, e.1, top], [f.0, f.1, top]], inside, k.tread);
            p.quad([[e.0, e.1, z], [f.0, f.1, z], [f.0, f.1, top - 1.7], [e.0, e.1, top - 1.7]], [m.0, m.1, z], if open { k.tread.scaled(0.8) } else { k.panel });
            p.quad([[e.0, e.1, top - 1.7], [f.0, f.1, top - 1.7], [f.0, f.1, top], [e.0, e.1, top]], [m.0, m.1, z], k.tread);
        }
        let e = put(a.0, a.1);
        p.quad([[c.0, c.1, top - h], [e.0, e.1, top - h], [e.0, e.1, top - 1.7], [c.0, c.1, top - 1.7]], [m.0, m.1, top], if open { k.tread.scaled(0.8) } else { k.riser });
        // the edge of the step stands out a little over its riser
        let (du, dv) = (e.0 - c.0, e.1 - c.1);
        let len = (du * du + dv * dv).sqrt().max(1.0);
        let end = [c.0 + du * (len - 0.3) / len, c.1 + dv * (len - 0.3) / len, top + 0.12];
        p.beam([c.0 + du * 0.06, c.1 + dv * 0.06, top + 0.12], end, 1.1, 1.9, k.tread);
    }
}

fn landing(p: &mut Pen, k: &Skin, z: f64) {
    let (l, w) = (p.s.run(), p.s.wide());
    let r = l - p.s.lane;
    match k.kind {
        Finish::Concrete => {
            p.b.mat = MAT_PLASTER | MAT_INDOOR;
            p.cube(r, l - 0.1, 0.1, w - 0.1, z - 7.0, z, k.tread);
            p.b.mat = MAT_PLAIN | MAT_INDOOR;
            p.cube(r - 0.35, r + 2.6, 0.4, p.s.lane - 0.4, z - 2.2, z + 0.25, k.edge);
        }
        Finish::Steel | Finish::Iron => {
            p.b.mat = MAT_PLAIN | MAT_INDOOR;
            p.cube(r + 0.1, l - 0.1, 0.1, w - 0.1, z - 1.3, z, k.tread);
            let n = ((l - r) / 6.0) as i32;
            for i in 0..n {
                let u = r + 4.0 + (l - r - 6.0) * (i as f64) / (n as f64);
                p.cube(u - 0.35, u + 0.35, 2.0, w - 2.0, z, z + 0.2, k.riser);
            }
            for u in [r + 0.2, l - 1.8] {
                p.cube(u, u + 1.4, 0.2, w - 0.2, z - 8.0, z - 1.3, k.string);
            }
            for v in [0.2, w * 0.5 - 0.7, w - 1.6] {
                p.cube(r + 1.6, l - 1.8, v, v + 1.4, z - 7.0, z - 1.4, k.string);
            }
        }
        _ => {
            p.b.mat = MAT_WOOD | MAT_INDOOR;
            p.cube(r - 0.8, l - 0.1, 0.1, w - 0.1, z - 3.0, z, k.tread);
            for u in [r + 0.4, l - 4.0] {
                p.cube(u, u + 3.4, 0.2, w - 0.2, z - 11.0, z - 3.0, k.string);
            }
        }
    }
}

// The steps, landing and rails of flight n.
pub(crate) fn draw(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, n: usize) {
    let s = h.stairs[n];
    let mut k = skin(pal, &h.spec);
    if s.hung && k.kind == Finish::Dark {
        // (a dark one over another is plastered below, or it would be a black box in the room)
        k.panel = roompaint::aged(pal, 0xdcd6c7);
        k.plastered = true;
    }
    let mut p = Pen { b: b, fr: fr, s: s };
    flight(&mut p, &k);
    if s.walled {
        let room = if flats(h.spec.civic) { STAIRWELL } else { SERVICE };
        let q = if pal.rich { roompaint::wall(pal, &h.spec, s.floor, 0, room) } else { roompaint::Finish { mat: MAT_PLASTER | MAT_INDOOR, col: k.panel } };
        p.b.mat = q.mat;
        if pal.rich {
            p.b.grain = roompaint::height_byte(s.b.z0);
        }
        below(&mut p, q.col);
        p.b.grain = GRAIN_NONE;
    }
}

// The walls under a walled one, up to its underside: nobody bangs his head on what he cannot get under.
fn below(p: &mut Pen, col: Color) {
    let s = p.s;
    let (l, w, z0, lane) = (s.run(), s.wide(), s.b.z0, s.lane);
    let (r, low, mid) = (l - lane, s.low(), z0 + s.rise() * 0.5);
    let n = (s.count() / 2 - 1) as f64;
    let step = s.rise() / (s.count() as f64);
    // the undersides as run() and landing() draw them
    let first = |u: f64| z0 + step * n * u / r - 5.0;
    let back = |u: f64| mid + step * n * (r - u) / r - 5.0;
    let flat = mid - 7.0;
    let from = 5.0 * r / (step * n); // where the first comes off the floor
    let well = w - 2.0 * lane > 20.0;
    // along the stair at `v`, seen from the side `out`
    let mut along = |v: f64, out: f64, u0: f64, u1: f64, h0: f64, h1: f64| {
        p.quad([[u0, v, z0], [u1, v, z0], [u1, v, h1], [u0, v, h0]], [(u0 + u1) * 0.5, v - out * 5.0, z0], col);
    };
    let to = if well { r } else { low };
    along(lane - 0.3, 1.0, from, to, z0, first(to));
    if s.rails[0] {
        along(0.3, -1.0, from, r, z0, first(r));
        along(0.3, -1.0, r, l, flat, flat);
    }
    if s.rails[1] {
        along(w - 0.3, 1.0, low, r, back(low), back(r));
        along(w - 0.3, 1.0, r, l, flat, flat);
    }
    if well {
        along(w - lane + 0.3, -1.0, low, r, back(low), back(r));
    }
    let mut across = |u: f64, out: f64, v0: f64, v1: f64, h: f64| {
        p.quad([[u, v0, z0], [u, v1, z0], [u, v1, h], [u, v0, h]], [u - out * 5.0, (v0 + v1) * 0.5, z0], col);
    };
    across(low, -1.0, if well { w - lane } else { lane - 0.3 }, w - 0.3, back(low));
    if well {
        across(r + 0.3, -1.0, lane, w - lane, flat);
    }
    if s.rails[2] {
        across(l - 0.3, 1.0, 0.3, w - 0.3, flat);
    }
}

// One that is no house's flight, in the finish of its building (the warehouse's, to its gallery).
pub(crate) fn single(b: &mut Batch, fr: &Frame, spec: &HouseSpec, pal: &Pal, s: Flight) {
    flight(&mut Pen { b: b, fr: fr, s: s }, &skin(pal, spec));
}

fn flight(p: &mut Pen, k: &Skin) {
    let s = p.s;
    if s.round() {
        round(p, k);
        return;
    }
    let (l, w, z0) = (s.run(), s.wide(), s.b.z0);
    let count = s.count();
    let step = s.rise() / (count as f64);
    let ramps = s.ramps();
    let wood = matches!(k.kind, Finish::Oak | Finish::Dark | Finish::Pine);
    if s.half() {
        let (r, half, mid) = (l - s.lane, count / 2, z0 + s.rise() * 0.5);
        run(p, k, &Run { u0: 0.0, u1: r, v0: 0.0, v1: s.lane, z: z0, h: step, n: half - 1, last: true });
        landing(p, k, mid);
        run(p, k, &Run { u0: r, u1: 0.0, v0: w - s.lane, v1: w, z: mid, h: step, n: half - 1, last: true });
    } else {
        let low = if s.turn > 0 { TURN_STEPS } else { 0 };
        if low > 0 {
            winders(p, k, step);
        }
        run(p, k, &Run { u0: -s.toe, u1: l, v0: 0.0, v1: w, z: z0 + step * (low as f64), h: step, n: count - low, last: false });
        if wood {
            string(p, k, &ramps[0], if s.rails[0] { -RAIL_T } else { 0.0 }, !s.rails[0], s.closed() || s.skirt[0]);
            string(p, k, &ramps[0], w, !s.rails[1], s.closed() || s.skirt[1]);
        }
    }
    let list = s.banisters();
    for q in list.iter() {
        banister(p, k, q);
        // a post at its foot, and at its head unless that is under the ceiling
        let v = (q.v0 + q.v1) * 0.5;
        let own = if q.v0 < 0.0 { s.rails[0] } else { true };
        let (low, high) = if q.z0 <= q.z1 { ((q.u0, q.z0), (q.u1, q.z1)) } else { ((q.u1, q.z1), (q.u0, q.z0)) };
        if own && q.z0 != q.z1 {
            let on = if low.1 < z0 + step { z0 } else { low.1 - step };
            newel(p, k, low.0, v, on, low.1 + RAIL_UP + 3.0);
            if s.half() && (high.1 - s.b.z1).abs() > 40.0 || s.half() && q.v0 >= 0.0 && q.v0 < w {
                newel(p, k, high.0, v, high.1 - step, high.1 + RAIL_UP + 3.0);
            }
        }
    }
    for q in s.crossbars().iter() {
        banister(p, k, q);
    }
    if s.half() {
        // where the inner rails meet at the landing
        let (r, z) = (l - s.lane, z0 + s.rise() * 0.5);
        if w - 2.0 * s.lane < 20.0 {
            p.b.mat = if wood || k.kind == Finish::Concrete || k.kind == Finish::Timber { MAT_WOOD | MAT_INDOOR } else { MAT_PLAIN | MAT_INDOOR };
            p.cube(r - 1.2, r + 1.2, s.lane + 0.2, w - s.lane - 0.2, z + RAIL_UP - 1.9, z + RAIL_UP + 0.1, k.rail);
        }
    }
    // a handrail on the walls of the stairs that are not a home's
    if matches!(k.kind, Finish::Concrete | Finish::Steel | Finish::Timber) {
        for q in ramps.iter() {
            for (e, v) in [(0, 2.8), (1, w - 2.8)] {
                let near = if e == 0 { q.v0 < 1.0 } else { q.v1 > w - 1.0 };
                if s.rails[e] || !near || q.z0 == q.z1 {
                    continue;
                }
                let u0 = q.u0.max(0.0);
                p.b.mat = if k.kind == Finish::Steel { MAT_PLAIN | MAT_INDOOR } else { MAT_WOOD | MAT_INDOOR };
                p.beam([u0, v, q.z0 + 30.0], [q.u1, v, q.z1 + 30.0], 0.9, 1.8, k.rail);
                p.b.mat = MAT_PLAIN | MAT_INDOOR;
                for t in [0.15, 0.5, 0.85] {
                    let (u, z) = (u0 + (q.u1 - u0) * t, q.z0 + (q.z1 - q.z0) * t + 28.0);
                    p.cube(u - 0.5, u + 0.5, if e == 0 { 0.0 } else { v - 0.4 }, if e == 0 { v + 0.4 } else { w }, z - 1.0, z, k.bar);
                }
            }
        }
    }
}

// A round one: steps like slices round a post, a rail along their ends, and the floor above it over its foot and at its head.
fn round(p: &mut Pen, k: &Skin) {
    let s = p.s;
    let (cu, cv, big) = s.hub();
    let (z0, z1) = (s.b.z0, s.b.z1);
    let n = s.count();
    let h = s.rise() / (n as f64);
    let on = |t: f64, r: f64| {
        let q = (t / DEGREES) as f32;
        (cu - r * (cos(q) as f64), cv - r * (sin(q) as f64))
    };
    p.b.mat = MAT_PLAIN | MAT_INDOOR;
    // the post
    for i in 0..10 {
        let (a, b) = (on(36.0 * (i as f64), POST), on(36.0 * ((i + 1) as f64), POST));
        p.quad([[a.0, a.1, z0], [b.0, b.1, z0], [b.0, b.1, z1], [a.0, a.1, z1]], [cu, cv, z0], k.string);
    }
    let r = big - 0.6;
    for i in 0..n {
        let (t0, t1) = s.round_step(i);
        let top = z0 + h * ((i + 1) as f64);
        let (a, b, c, d) = (on(t0 - 2.5, POST), on(t0 - 2.5, r), on(t1, r), on(t1, POST));
        let m = on((t0 + t1) * 0.5, r * 0.6);
        let ring = [a, b, c, d];
        let lay = |z: f64| [[a.0, a.1, z], [b.0, b.1, z], [c.0, c.1, z], [d.0, d.1, z]];
        p.quad(lay(top), [m.0, m.1, top - 9.0], k.tread);
        p.quad(lay(top - 1.6), [m.0, m.1, top + 9.0], k.riser);
        for q in 0..4 {
            let (e, f) = (ring[q], ring[(q + 1) % 4]);
            p.quad([[e.0, e.1, top - 1.6], [f.0, f.1, top - 1.6], [f.0, f.1, top], [e.0, e.1, top]], [m.0, m.1, top - 0.8], if q == 0 { k.edge } else { k.tread });
        }
        // a bracket below it, deep at the post
        let (e, f) = (on(t0 + 2.0, POST), on(t0 + 2.0, r - 3.0));
        for side in [-4.0, 4.0] {
            let q = on(t0 + 2.0 + side, r * 0.5);
            p.tri([[e.0, e.1, top - 1.6], [f.0, f.1, top - 1.6], [e.0, e.1, top - 9.0]], [q.0, q.1, top], k.string);
        }
        // the rail: two bars a step
        for t in [0.2, 0.7] {
            let c = on(t0 + (t1 - t0) * t, r - 0.8);
            p.upright(c.0, c.1, 0.5, top - 3.5, s.round_height(t0 + (t1 - t0) * t) + RAIL_UP - 1.0, k.bar);
        }
        let (a, b) = (on(t0, r - 0.8), on(t1, r - 0.8));
        p.beam([a.0, a.1, s.round_height(t0) + RAIL_UP], [b.0, b.1, s.round_height(t1) + RAIL_UP], 1.1, 1.8, k.rail);
        p.beam([a.0, a.1, s.round_height(t0) - 1.0], [b.0, b.1, s.round_height(t1) - 1.0], 0.5, 4.5, k.string);
    }
    // the floor over its foot, and that at its head
    let mid = |z: f64| [cu * 0.5, cv, z];
    let w = s.wide();
    let mut parts: Vec<[(f64, f64); 3]> = vec![[(0.0, 0.0), (cu, 0.0), (cu, cv)], [(0.0, 0.0), (cu, cv), (0.0, cv)]];
    let arc = |i: usize| on(315.0 - 45.0 * (i as f64) / 4.0, big);
    parts.push([(cu, cv), (0.0, cv), arc(0)]);
    parts.push([(0.0, cv), (0.0, w), arc(0)]);
    for i in 0..4 {
        parts.push([(0.0, w), arc(i), arc(i + 1)]);
    }
    for q in parts.iter() {
        let lay = |z: f64| [[q[0].0, q[0].1, z], [q[1].0, q[1].1, z], [q[2].0, q[2].1, z]];
        p.b.mat = MAT_WOOD | MAT_INDOOR;
        p.tri(lay(z1), mid(z1 - 9.0), Color::rgb(140, 114, 90));
        p.b.mat = MAT_PLASTER | MAT_INDOOR;
        p.tri(lay(z1 - SLAB), mid(z1 + 9.0), Color::rgb(226, 222, 210));
    }
    // its edges
    p.b.mat = MAT_PLAIN | MAT_INDOOR;
    let mut edge = vec![((cu, 0.0), (cu, cv - POST)), (arc(0), on(315.0, POST))];
    for i in 0..4 {
        edge.push((arc(i), arc(i + 1)));
    }
    for (a, b) in edge {
        let c = [cu * 0.4, if a.1 < cv { cv * 0.5 } else { w - 1.0 }, z1];
        p.quad([[a.0, a.1, z1 - SLAB], [b.0, b.1, z1 - SLAB], [b.0, b.1, z1], [a.0, a.1, z1]], c, k.string);
    }
}

// The rail round the hole of a stair, on the storey it comes up to.
pub(crate) fn guard(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, n: usize) {
    let r = h.rails[n];
    let k = skin(pal, &h.spec);
    let q = r.b;
    // a frame of its own: u along it
    let up = if r.along_i { 1 } else { 0 };
    let mut p = Pen { b: b, fr: fr, s: Flight::new(r.floor, q, up, worldgen::houseplan::FORM_STRAIGHT, false) };
    let (l, w) = (p.s.run(), p.s.wide());
    let z = q.z0;
    if matches!(k.kind, Finish::Oak | Finish::Dark | Finish::Pine) {
        p.b.mat = k.coat(Part::Frame);
        p.cube(0.0, l, 0.2, w - 0.2, z, z + 2.6, k.string);
    } else if k.kind == Finish::Steel {
        // a kick plate
        p.b.mat = MAT_PLAIN | MAT_INDOOR;
        p.cube(1.0, l - 1.0, w * 0.5 - 0.3, w * 0.5 + 0.3, z, z + 4.0, k.rail);
    }
    bars(&mut p, &k, [1.5, w * 0.5, z - 1.0], [l - 1.5, w * 0.5, z - 1.0], None, 1.0e9);
    for u in [2.0, l - 2.0] {
        // (let into the floor a little, or its underside would lie in the board's)
        newel(&mut p, &k, u, w * 0.5, z - 0.4, z + RAIL_UP + 1.3);
    }
}

// A step before a door that is drawn by hand: from the wall's side `f0` out to `f1`, a slab that stands out a little over the darker stone below it.
pub(crate) fn doorstep(b: &mut Batch, fr: &Frame, a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, top: f64, col: Color) {
    let way = if f1 > f0 { 1.0 } else { -1.0 };
    let mut slab = |a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, z1: f64, col: Color| fr.cuboid(b, a0, a1, f0.min(f1), f0.max(f1), z0, z1, col);
    slab(a0 + 1.5, a1 - 1.5, f0, f1 - 1.5 * way, z0, top - 3.0, col.scaled(0.8));
    slab(a0, a1, f0, f1, top - 3.0, top, col);
}

// The iron handrails beside the steps at an outer door, where there are more than two of them.
pub(crate) fn outside(b: &mut Batch, fr: &Frame, pal: &Pal, d: &DoorStep, sill: f64) {
    if d.n < 2 {
        return;
    }
    let from = b.mats.len();
    let run = TREAD_RUN * (d.n as f64);
    let up = match d.side {
        0 => 2,
        1 => 0,
        2 => 1,
        _ => 3,
    };
    let c = pal.hex(0x33383a);
    let k = Skin { kind: Finish::Steel, tread: c, riser: c, string: c, panel: c, bar: c, rail: c, edge: c, plastered: false };
    let foot = d.g + (sill - d.g) / (d.n as f64 + 1.0);
    let s = Flight::new(0, d.slab(PLATFORM, PLATFORM + run, 17.0, foot, sill), up, worldgen::houseplan::FORM_STRAIGHT, false);
    let mut p = Pen { b: b, fr: fr, s: s };
    let w = s.wide();
    for v in [2.0, w - 2.0] {
        bars(&mut p, &k, [1.5, v, foot], [run, v, sill], None, 1.0e9);
        // (not as far as the wall, which can be broken out behind it)
        bars(&mut p, &k, [run, v, sill], [run + PLATFORM - 16.0, v, sill], None, 1.0e9);
        newel(&mut p, &k, run + PLATFORM - 16.0, v, sill, sill + RAIL_UP + 1.0);
        newel(&mut p, &k, 1.5, v, foot, foot + RAIL_UP + 1.0);
        newel(&mut p, &k, run, v, sill, sill + RAIL_UP + 1.0);
    }
    // (out of doors)
    for m in b.mats[from..].iter_mut() {
        *m &= !MAT_INDOOR;
    }
}
