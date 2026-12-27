// skilift - the cable car over the ski lodge, dead for years (docs/design/mountains.md): two stations, open sheds one walks through, towers of
// steel between them, and two tracks. On one a cabin still hangs where it stopped. The other has parted: its ends hang from two towers and
// its cabin lies on the slope below. worldgen's skilift.rs says where everything stands, the same for every chunk and from afar, so that
// what a chunk draws and what stands there from a distance (worldvk's landmarks.rs) are one shape.
//
// Everything is drawn by the chunk its middle is in, and stops walkers, shots and aircraft in every chunk near it.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::basins::land;
use worldgen::hash::{mix, Seed};
use worldgen::skilift::{Skilift, Stand, CABIN, HANG, STATION, TRACK};

use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_STAND};
use crate::outposts::Piece;
use crate::shapes::{disc, link, pt, quad_pts};
use crate::town::Frame;

const STEEL: u32 = 0x6f7a72;
const RUST: u32 = 0x7d4a30;
const ROPE_GREY: u32 = 0x35342f;
const CREAM: u32 = 0xd8cfae;
const RED: u32 = 0xa8402f;
const EAVES: f64 = 262.0; // a station's roof above its floor
const FOOT: f64 = 58.0; // half a tower's block of concrete
const NEAR: f64 = 700.0; // how far from its middle a chunk keeps what stands there

// Where things go: the lift, the chunk's corner, and what it collects.
struct Site<'a> {
    l: &'a Skilift,
    seed: &'a Seed,
    ox: f64,
    oy: f64,
    far: bool, // seen from beyond the chunks: without what is thinner than half a pixel there
}

// A cabin as it hangs or lies: its middle, and the directions along the line, across it and up.
struct Body {
    at: Vec3,
    along: Vec3,
    side: Vec3,
    up: Vec3,
}

impl Body {
    fn p(&self, a: f64, s: f64, h: f64) -> Vec3 {
        self.at + (self.along * (a as f32) + self.side * (s as f32) + self.up * (h as f32)) * 0.01
    }

    fn brick(&self, b: &mut Batch, a0: f64, a1: f64, s0: f64, s1: f64, h0: f64, h1: f64, c: Color) {
        let mid = self.p((a0 + a1) * 0.5, (s0 + s1) * 0.5, (h0 + h1) * 0.5);
        let q = [self.p(a0, s0, h0), self.p(a1, s0, h0), self.p(a1, s1, h0), self.p(a0, s1, h0), self.p(a0, s0, h1), self.p(a1, s0, h1), self.p(a1, s1, h1), self.p(a0, s1, h1)];
        quad_pts(b, q[4], q[5], q[6], q[7], mid, c);
        quad_pts(b, q[0], q[1], q[2], q[3], mid, c);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, q[i], q[j], q[j + 4], q[i + 4], mid, c);
        }
    }

    // A cabin from its floor (h = 0) up: panels below, posts and a roof, the panes long gone but one, and the door on one side open.
    fn cabin(&self, b: &mut Batch, pal: &Pal) {
        let (l, w, h) = CABIN;
        let (red, cream, dark) = (pal.hex(RED), pal.hex(CREAM), pal.hex(0x2b2a27));
        b.mat = MAT_ENAMEL;
        self.brick(b, -l, l, -w, w, -4.0, 0.0, dark);
        for s in [-1.0, 1.0] {
            let (s0, s1) = if s < 0.0 { (-w, -w + 3.0) } else { (w - 3.0, w) };
            if s < 0.0 {
                self.brick(b, -l, l, s0, s1, 0.0, 34.0, red);
            } else {
                // (the doorway)
                self.brick(b, -l, -18.0, s0, s1, 0.0, 34.0, red);
                self.brick(b, 18.0, l, s0, s1, 0.0, 34.0, red);
                self.brick(b, 20.0, 56.0, s1, s1 + 2.5, 0.0, 74.0, cream);
            }
            self.brick(b, -l, l, s0, s1, 74.0, h, cream);
            let (a0, a1) = if s < 0.0 { (-l, -l + 3.0) } else { (l - 3.0, l) };
            self.brick(b, a0, a1, -w, w, 0.0, 34.0, red);
            self.brick(b, a0, a1, -w, w, 74.0, h, cream);
        }
        for a in [-l, -25.0, 21.0, l - 4.0] {
            for s in [-w, w - 4.0] {
                self.brick(b, a, a + 4.0, s, s + 4.0, 34.0, 74.0, cream);
            }
        }
        self.brick(b, -l - 3.0, l + 3.0, -w - 3.0, w + 3.0, h, h + 5.0, pal.hex(RUST));
        // benches
        b.mat = MAT_WOOD;
        for a in [-l + 4.0, l - 18.0] {
            self.brick(b, a, a + 14.0, -w + 4.0, w - 4.0, 12.0, 15.0, pal.hex(0x6b4f35));
        }
        b.mat = MAT_PLAIN;
    }
}

impl Site<'_> {
    fn owns(&self, x: f64, y: f64) -> bool {
        x >= self.ox && x < self.ox + 1000.0 && y >= self.oy && y < self.oy + 1000.0
    }

    fn near(&self, x: f64, y: f64) -> bool {
        (x - self.ox - 500.0).abs().max((y - self.oy - 500.0).abs()) < 500.0 + NEAR
    }

    // The direction across the line: the first track's side.
    fn across(&self) -> (f64, f64) {
        (-self.l.uy, self.l.ux)
    }

    fn at(&self, s: &Stand, along: f64, side: f64) -> (f64, f64) {
        let (vx, vy) = self.across();
        (s.x + self.l.ux * along + vx * side, s.y + self.l.uy * along + vy * side)
    }

    fn pt(&self, s: &Stand, along: f64, side: f64, z: f64) -> Vec3 {
        let (x, y) = self.at(s, along, side);
        pt(x - self.ox, z, y - self.oy)
    }

    // The frame of a stand: `a` across the line, `f` up it.
    fn frame(&self, s: &Stand) -> Frame {
        Frame { x: s.x - self.ox, y: s.y - self.oy, fx: self.l.ux, fy: self.l.uy }
    }

    // A box that stops things, `half` along the line and `wide` across it.
    fn solid(&self, obs: &mut Vec<Obstacle>, kind: u8, x: f64, y: f64, half: f64, wide: f64, z0: f64, top: f64, over: bool) {
        if self.far || !self.near(x, y) {
            return;
        }
        let mut o = Obstacle::new(kind);
        o.x = x;
        o.y = y;
        o.ux = self.l.ux;
        o.uy = self.l.uy;
        o.hu = half;
        o.hv = wide;
        o.z0 = z0;
        o.top = top;
        o.rooftop = over;
        obs.push(o);
    }

    // A tower: a block of concrete in the slope, four legs that lean together, braces, and the arm the tracks lie on.
    fn tower(&self, b: &mut Batch, obs: &mut Vec<Obstacle>, pal: &Pal, s: &Stand, n: usize) {
        let head = s.rope - 14.0;
        self.solid(obs, KIND_STAND, s.x, s.y, FOOT, FOOT, s.z - 60.0, s.z + 22.0, false);
        self.solid(obs, KIND_STAND, s.x, s.y, 34.0, 34.0, s.z - 60.0, head, false);
        self.solid(obs, KIND_STAND, s.x, s.y, 14.0, TRACK + 26.0, head - 12.0, s.rope + 12.0, true);
        if !self.owns(s.x, s.y) {
            return;
        }
        let fr = self.frame(s);
        let steel = pal.hex(if n % 2 == 0 { STEEL } else { 0x77796a });
        let rust = pal.hex(RUST);
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, -FOOT, FOOT, -FOOT, FOOT, s.z - 90.0, s.z + 22.0, pal.hex(0x9b978c));
        b.mat = MAT_ENAMEL;
        let corner = |k: usize, t: f64| {
            let r = 44.0 + (13.0 - 44.0) * t;
            let (sa, sf) = ([1.0, 1.0, -1.0, -1.0][k % 4], [1.0, -1.0, -1.0, 1.0][k % 4]);
            fr.at(sa * r, sf * r, s.z + 20.0 + (head - s.z - 20.0) * t)
        };
        for k in 0..4 {
            // rust from the foot up
            link(b, corner(k, 0.0), corner(k, 0.16), 6.5, 6.3, rust);
            link(b, corner(k, 0.16), corner(k, 1.0), 6.3, 5.0, steel);
        }
        let levels = [0.0, 0.22, 0.42, 0.6, 0.76, 0.9, 1.0];
        if !self.far {
            for i in 0..levels.len() - 1 {
                for k in 0..4 {
                    let c = if mix(n as u32 * 64 + i as u32, k as u32) % 3 == 0 { rust } else { steel };
                    link(b, corner(k, levels[i]), corner(k + 1, levels[i + 1]), 2.0, 2.0, c);
                    link(b, corner(k, levels[i + 1]), corner(k + 1, levels[i + 1]), 2.0, 2.0, c);
                }
            }
        }
        // the arm, its two shoes with their wheels, and a ladder's stub of a platform
        fr.cuboid(b, -TRACK - 22.0, TRACK + 22.0, -9.0, 9.0, head - 12.0, head, steel);
        for side in [-TRACK, TRACK] {
            fr.cuboid(b, side - 5.0, side + 5.0, -44.0, 44.0, head, s.rope - 1.0, rust);
        }
        fr.cuboid(b, -26.0, 26.0, -26.0, 26.0, head - 60.0, head - 56.0, rust);
        b.mat = MAT_PLAIN;
    }

    // A station: a floor, two side walls and a roof on them, open to both ends; the wheel the pulling rope went round stands on a pillar in
    // the middle. `out`: 1 at the valley station, whose line leaves up the slope, -1 at the summit's.
    fn station(&self, b: &mut Batch, obs: &mut Vec<Obstacle>, pal: &Pal, s: &Stand, valley: bool) {
        let (l, w) = STATION;
        let roof = s.z + EAVES;
        for side in [-1.0, 1.0] {
            let (x, y) = self.at(s, 0.0, side * (w - 7.0));
            self.solid(obs, KIND_BOX, x, y, l, 7.0, s.z - 60.0, roof, false);
        }
        self.solid(obs, KIND_STAND, s.x, s.y, 20.0, 20.0, s.z - 60.0, roof, false);
        self.solid(obs, KIND_BOX, s.x, s.y, l + 30.0, w + 24.0, roof - 4.0, roof + 44.0, true);
        if !self.owns(s.x, s.y) {
            return;
        }
        let fr = self.frame(s);
        let boards = pal.hex(if valley { 0x776046 } else { 0x68523c });
        let timber = pal.hex(0x4a3524);
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, -w - 10.0, w + 10.0, -l - 20.0, l + 20.0, s.z - 80.0, s.z + 1.5, pal.hex(0x8f8b80));
        fr.cuboid(b, -20.0, 20.0, -20.0, 20.0, s.z, s.rope - 12.0, pal.hex(0x9b978c));
        for side in [-1.0, 1.0] {
            let (a0, a1) = if side < 0.0 { (-w, -w + 14.0) } else { (w - 14.0, w) };
            b.mat = MAT_CONCRETE;
            fr.cuboid(b, a0 - 2.0, a1 + 2.0, -l, l, s.z - 60.0, s.z + 46.0, pal.hex(0x9b978c));
            b.mat = MAT_SIDING;
            fr.cuboid(b, a0, a1, -l, l, s.z + 46.0, roof, boards);
            b.mat = MAT_WOOD;
            // (the posts stand a little out of the walls' ends: in one plane with them the two would flicker)
            for f in [-l - 2.0, l - 12.0] {
                fr.cuboid(b, a0 - 4.0, a1 + 4.0, f, f + 14.0, s.z, roof - 7.0, timber);
            }
        }
        // a low roof of rusty sheet, two slopes with the ridge along the line
        let rust = pal.hex(RUST);
        let mid = fr.at(0.0, 0.0, roof - 60.0);
        for side in [-1.0, 1.0] {
            let (e, f0, f1) = (side * (w + 24.0), -l - 30.0, l + 30.0);
            b.mat = MAT_ENAMEL;
            quad_pts(b, fr.at(0.0, f0, roof + 44.0), fr.at(0.0, f1, roof + 44.0), fr.at(e, f1, roof - 4.0), fr.at(e, f0, roof - 4.0), mid, rust);
            b.mat = MAT_WOOD;
            quad_pts(b, fr.at(0.0, f0, roof + 39.0), fr.at(0.0, f1, roof + 39.0), fr.at(e, f1, roof - 9.0), fr.at(e, f0, roof - 9.0), fr.at(0.0, 0.0, roof + 300.0), timber);
            for f in [f0, f1] {
                quad_pts(b, fr.at(0.0, f, roof + 44.0), fr.at(e, f, roof - 4.0), fr.at(e, f, roof - 9.0), fr.at(0.0, f, roof + 39.0), mid, timber);
            }
            quad_pts(b, fr.at(e, f0, roof - 4.0), fr.at(e, f1, roof - 4.0), fr.at(e, f1, roof - 9.0), fr.at(e, f0, roof - 9.0), mid, timber);
        }
        b.mat = MAT_WOOD;
        for f in [-l + 4.0, -14.0, l - 12.0] {
            fr.cuboid(b, -w + 4.0, w - 4.0, f, f + 8.0, roof - 12.0, roof - 2.0, timber); // (they end inside the walls)
        }
        // the wheel
        b.mat = MAT_ENAMEL;
        let (u, v) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0));
        for (z, down) in [(s.rope - 2.0, false), (s.rope - 12.0, true)] {
            let c = fr.at(0.0, 0.0, z);
            disc(b, c, u, v, fr.at(0.0, 0.0, if down { z + 20.0 } else { z - 20.0 }), (TRACK - 1.0) as f32, pal.hex(0x8a4a2f));
        }
        // the name on the beam of the end one comes from
        let word = [12, 3, 5, 3, 13, 12, 3];
        if valley {
            let back = Frame { x: fr.x, y: fr.y, fx: -fr.fx, fy: -fr.fy };
            b.mat = MAT_WOOD;
            back.cuboid(b, -84.0, 84.0, l + 6.0, l + 10.0, roof - 52.0, roof - 16.0, timber);
            if !self.far {
                b.mat = MAT_PLAIN;
                crate::civic::letters(b, &back, &word, 0.0, l + 10.0, roof - 50.0, 5.4, 1.0, crate::civic::ivory(pal));
            }
        }
        b.mat = MAT_PLAIN;
    }

    // One piece of rope, drawn by the chunk its middle is in.
    fn cord(&self, b: &mut Batch, pal: &Pal, p: (f64, f64, f64), q: (f64, f64, f64)) {
        if self.far || !self.owns((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5) {
            return;
        }
        b.mat = MAT_PLAIN;
        link(b, pt(p.0 - self.ox, p.2, p.1 - self.oy), pt(q.0 - self.ox, q.2, q.1 - self.oy), 2.2, 2.2, pal.hex(ROPE_GREY));
    }

    // A point of track `side` over span k.
    fn over(&self, k: usize, t: f64, side: f64) -> (f64, f64, f64) {
        let (p, q) = (&self.l.stands[k], &self.l.stands[k + 1]);
        let (x, y) = self.at(p, 0.0, side);
        (x + (q.x - p.x) * t, y + (q.y - p.y) * t, self.l.rope(k, t))
    }

    fn tracks(&self, b: &mut Batch, pal: &Pal) {
        let stands = &self.l.stands;
        for k in 0..stands.len() - 1 {
            let (p, q) = (&stands[k], &stands[k + 1]);
            let run = ((q.x - p.x) * (q.x - p.x) + (q.y - p.y) * (q.y - p.y)).sqrt();
            let n = (run / 220.0).ceil() as usize;
            for i in 0..n {
                let (t0, t1) = ((i as f64) / (n as f64), ((i + 1) as f64) / (n as f64));
                self.cord(b, pal, self.over(k, t0, TRACK), self.over(k, t1, TRACK));
                if k != self.l.span {
                    self.cord(b, pal, self.over(k, t0, -TRACK), self.over(k, t1, -TRACK));
                }
            }
            if k == self.l.span {
                self.parted(b, pal, p, 1.0);
                self.parted(b, pal, q, -1.0);
            }
        }
    }

    // An end of the broken track: it drops from the tower's arm and trails over the ground, `way` along the line.
    fn parted(&self, b: &mut Batch, pal: &Pal, s: &Stand, way: f64) {
        let (x, y) = self.at(s, 0.0, -TRACK);
        let mut last = (x, y, s.rope);
        for i in 1..11 {
            let t = (i as f64) * 0.1;
            let bend = if i % 2 == 0 { 14.0 } else { -10.0 } * t * t;
            let (qx, qy) = self.at(s, way * 760.0 * t, -TRACK + bend);
            let ground = land(self.seed, qx, qy) + 3.0;
            let fall = 1.0 - (t / 0.42).min(1.0);
            let next = (qx, qy, ground + (s.rope - ground).max(0.0) * fall * fall * fall);
            self.cord(b, pal, last, next);
            last = next;
        }
    }

    fn cabins(&self, b: &mut Batch, obs: &mut Vec<Obstacle>, pal: &Pal) {
        let (l, w, h) = CABIN;
        let k = self.l.span;
        let along = Vec3::new(self.l.ux as f32, 0.0, self.l.uy as f32);
        let (vx, vy) = self.across();
        let side = Vec3::new(vx as f32, 0.0, vy as f32);
        // the one that hangs
        let (x, y, rope) = self.over(k, HUNG, TRACK);
        let floor = rope - HANG;
        self.solid(obs, KIND_STAND, x, y, l + 3.0, w + 5.0, floor - 4.0, floor + h + 5.0, true);
        if self.owns(x, y) {
            let body = Body { at: pt(x - self.ox, floor, y - self.oy), along: along, side: side, up: Vec3::new(0.0, 1.0, 0.0) };
            body.cabin(b, pal);
            b.mat = MAT_ENAMEL;
            body.brick(b, -4.0, 4.0, -4.0, 4.0, h + 5.0, HANG - 6.0, pal.hex(STEEL));
            body.brick(b, -46.0, 46.0, -5.0, 5.0, HANG - 8.0, HANG + 5.0, pal.hex(RUST));
            b.mat = MAT_PLAIN;
        }
        // the one that fell: on its side against the slope, half sunk
        let (x, y, _) = self.over(k, 1.0 - HUNG, -TRACK);
        let z = land(self.seed, x, y);
        self.solid(obs, KIND_STAND, x, y, l + 6.0, w + 22.0, z - 60.0, z + 66.0, false);
        if self.owns(x, y) {
            let d = 60.0;
            let g = |sx: f64, sy: f64| land(self.seed, x + sx, y + sy);
            let rise = ((g(self.l.ux * d, self.l.uy * d) - g(-self.l.ux * d, -self.l.uy * d)) / (2.0 * d)) as f32;
            let lean = ((g(vx * d, vy * d) - g(-vx * d, -vy * d)) / (2.0 * d)) as f32;
            let up = Vec3::new(0.0, 1.0, 0.0);
            let fore = (along + up * rise).normalized();
            let flat = (side + up * lean).normalized();
            let out = flat.cross(fore).normalized();
            let out = if out.y < 0.0 { out * -1.0 } else { out };
            // rolled over by some fifty degrees
            let (c, s) = (0.64f32, 0.77f32);
            let body = Body { at: pt(x - self.ox, z, y - self.oy) + out * 0.16 - flat * 0.34, along: fore, side: flat * c + out * s, up: out * c - flat * s };
            body.cabin(b, pal);
        }
    }

    fn all(&self, b: &mut Batch, obs: &mut Vec<Obstacle>, pal: &Pal) {
        let last = self.l.stands.len() - 1;
        for k in 0..last + 1 {
            let s = &self.l.stands[k];
            if !self.near(s.x, s.y) {
                continue;
            }
            if k == 0 || k == last {
                self.station(b, obs, pal, s, k == 0);
            } else {
                self.tower(b, obs, pal, s, k);
            }
        }
        self.tracks(b, pal);
        self.cabins(b, obs, pal);
        b.mat = MAT_PLAIN;
    }
}

// Where the cabin that hangs is, x and y, and the height of its floor.
pub fn hung(l: &Skilift) -> [f64; 3] {
    let (p, q) = (&l.stands[l.span], &l.stands[l.span + 1]);
    [p.x + (q.x - p.x) * HUNG - l.uy * TRACK, p.y + (q.y - p.y) * HUNG + l.ux * TRACK, l.rope(l.span, HUNG) - HANG]
}

const HUNG: f64 = 0.42; // where on their span the cabins stopped: one on its way up, the other as far from the other end

// The chunks the lift reaches: from chunk (x0, y0) to (x1, y1).
fn chunks(l: &Skilift) -> [i32; 4] {
    let (a, z) = (&l.stands[0], &l.stands[l.stands.len() - 1]);
    let at = |v: f64| (v / 1000.0).floor() as i32;
    [at(a.x.min(z.x) - 1300.0), at(a.y.min(z.y) - 1300.0), at(a.x.max(z.x) + 1300.0), at(a.y.max(z.y) + 1300.0)]
}

// All of it as the chunks would draw it, chunk by chunk, as outposts::pieces does it.
pub fn pieces(seed: &Seed, l: &Skilift, pal: &Pal) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let c = chunks(l);
    for cy in c[1]..c[3] + 1 {
        for cx in c[0]..c[2] + 1 {
            let mut b = Batch::new();
            Site { l: l, seed: seed, ox: (cx as f64) * 1000.0, oy: (cy as f64) * 1000.0, far: true }.all(&mut b, &mut obs, pal);
            if b.positions.len() > 0 {
                out.push(Piece { cx: cx, cy: cy, batch: b });
            }
        }
    }
    out
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, seed: &Seed, l: &Skilift, pal: &Pal, cx: i32, cy: i32) {
    let c = chunks(l);
    if cx < c[0] || cy < c[1] || cx > c[2] || cy > c[3] {
        return;
    }
    let site = Site { l: l, seed: seed, ox: (cx as f64) * 1000.0, oy: (cy as f64) * 1000.0, far: false };
    site.all(b, obs, pal);
    // nothing grows on the stations' floors
    for k in [0, l.stands.len() - 1] {
        let s = &l.stands[k];
        if site.near(s.x, s.y) {
            keep.push([s.x, s.y, l.ux, l.uy, STATION.0 + 20.0, STATION.1 + 10.0]);
        }
    }
}
