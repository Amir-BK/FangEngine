// tower - the radio tower on its hill (worldgen::places::Tower, docs/design/landmarks.md): the lattice after Shukhov, its lamp, the hut and
// the feeder in the middle of its foot, and what stands in the yard. The hall beside it is a lot (wharf.rs, TRANSMITTER).
// Places are the yard's: a to the gate, o to its left, h over its level ground.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CONCRETE, MAT_WOOD};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, TWO_PI};
use worldgen::places::{Spot, Tower, HALL, TOWER_FOOT, TOWER_TOP};

use crate::cyrillic;
use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_STAND};
use crate::shapes::{link, quad_pts, tri_pts};
use crate::town::Frame;

// The lamp. It may never go faster than this: flashing harms some people (docs/design/survival.md, the siren).
pub const LAMP_PERIOD: f64 = 5.0; // lit for two seconds, dark for three
pub const LAMP_EDGE: f64 = 0.5; // and going up and down over this
const LAMP_DUSK: f64 = 18.75; // hours
const LAMP_DAWN: f64 = 6.25;
pub const LAMP_UP: f64 = TOWER_TOP + 23.0; // the lamp's height over the yard

// How bright the lamp is, 0 to 1, at an hour of the day and a second of the game's clock. `full`: the tower is at full power, and it stays lit.
pub fn lamp(hour: f64, t: f64, full: bool) -> f32 {
    if hour >= LAMP_DAWN && hour < LAMP_DUSK {
        return 0.0;
    }
    if full {
        return 1.0;
    }
    let p = t - (t / LAMP_PERIOD).floor() * LAMP_PERIOD;
    let up = p / LAMP_EDGE;
    let down = (2.0 + LAMP_EDGE - p) / LAMP_EDGE;
    up.min(down).max(0.0).min(1.0) as f32
}

// The lattice: the rings' heights and radii, each section's members each way, how many steps of the ring a member turns on its way up, and
// their thickness. Six sections, narrowing and shortening.
const SECTIONS: usize = 6;
const Z: [f64; 7] = [40.0, 1060.0, 1990.0, 2830.0, 3580.0, 4240.0, 4800.0];
const R: [f64; 7] = [TOWER_FOOT, 450.0, 335.0, 242.0, 170.0, 115.0, 72.0];
const N: [usize; 6] = [12, 12, 12, 10, 10, 8];
const TURN: [usize; 6] = [3, 3, 3, 2, 2, 2];
const THICK: [f32; 7] = [20.0, 18.0, 16.0, 14.0, 12.5, 11.0, 10.0];
const RED: u32 = 0x92402f;
const PALE: u32 = 0xb7b3a6; // white once
const RUSTED: u32 = 0x6e4330;
const BLOCK: u32 = 0x9d998e;
const PANEL: u32 = 0xa7a398;
const IRON: u32 = 0x4b4d48;
const OLIVE: u32 = 0x56603f;

// The yard's fence.
const FENCE: [f64; 4] = [-760.0, 1610.0, -760.0, 860.0]; // a0, a1, o0, o1
const GATE: f64 = 150.0; // half the opening

// The hut in the middle of the foot, where the feeder ends: half its length and width, its wall and its height.
const HUT: [f64; 4] = [66.0, 56.0, 8.0, 104.0];
const DOOR: [f64; 2] = [30.0, 84.0]; // half the doorway and its height

// How far from the axis the members of section k pass, at a share t of its height.
fn waist(k: usize, t: f64) -> f64 {
    let turn = (TURN[k] as f32) * (TWO_PI / (N[k] as f32));
    let (a, b) = ((1.0 - t) * R[k], t * R[k + 1]);
    (a * a + b * b + 2.0 * a * b * (cos(turn) as f64)).max(0.0).sqrt()
}

// Point i of n round a circle of radius 1.
fn round(i: usize, n: usize) -> (f64, f64) {
    let a = (i as f32) * (TWO_PI / (n as f32));
    (cos(a) as f64, sin(a) as f64)
}

struct Yard<'a, 'b> {
    p: &'a mut Patch<'b>,
    at: Spot,
    fr: Frame,
}

impl Yard<'_, '_> {
    fn v(&self, a: f64, o: f64, h: f64) -> Vec3 {
        self.fr.at(a, -o, self.at.z + h)
    }

    fn holds(&self, a: f64, o: f64) -> bool {
        let (x, y) = self.at.at(a, o);
        self.p.holds(x, y)
    }

    fn hex(&self, c: u32) -> Color {
        self.p.pal.hex(c)
    }

    fn brick(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, c: u32) {
        let (w, d, h) = (a1 - a0, o1 - o0, h1 - h0);
        let slim = w.min(d).max(w.max(d).min(h)); // the middle one of its three sizes
        if !self.holds((a0 + a1) * 0.5, (o0 + o1) * 0.5) || self.p.far && slim < 10.0 {
            return;
        }
        let col = self.hex(c);
        self.fr.cuboid(self.p.b, a0, a1, -o1, -o0, self.at.z + h0, self.at.z + h1, col);
    }

    // A rod from one point to another: the chunk of its middle has it, and from afar none that is thinner than 10.
    fn rod(&mut self, from: (f64, f64, f64), to: (f64, f64, f64), r0: f32, r1: f32, col: Color) {
        if !self.holds((from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5) || self.p.far && r0 < 5.0 {
            return;
        }
        let (p, q) = (self.v(from.0, from.1, from.2), self.v(to.0, to.1, to.2));
        link(self.p.b, p, q, r0, r1, col);
    }

    // Every chunk that an obstacle reaches into has to have it.
    fn push(&mut self, o: Obstacle) {
        let r = o.reach();
        let (ox, oy) = (self.p.ox(), self.p.oy());
        if o.x + r >= ox && o.x - r <= ox + 1000.0 && o.y + r >= oy && o.y - r <= oy + 1000.0 {
            self.p.obs.push(o);
        }
    }

    // A box that stops people and shots. `over`: it hangs, and who is under it walks on.
    fn solid(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, over: bool) {
        let mut o = Obstacle::new(KIND_STAND);
        let (x, y) = self.at.at((a0 + a1) * 0.5, (o0 + o1) * 0.5);
        o.x = x;
        o.y = y;
        o.ux = self.at.ux;
        o.uy = self.at.uy;
        o.hu = (a1 - a0) * 0.5;
        o.hv = (o1 - o0) * 0.5;
        o.z0 = self.at.z + h0;
        o.top = self.at.z + h1;
        o.rooftop = over;
        self.push(o);
    }

    // A box whose length runs from one point of the plan to another.
    fn wall(&mut self, kind: u8, p: (f64, f64), q: (f64, f64), half: f64, h0: f64, h1: f64, over: bool) {
        let (da, dl) = (q.0 - p.0, q.1 - p.1);
        let len = (da * da + dl * dl).sqrt().max(1.0);
        let (x, y) = self.at.at((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5);
        let mut o = Obstacle::new(kind);
        o.x = x;
        o.y = y;
        o.ux = (self.at.ux * da - self.at.uy * dl) / len;
        o.uy = (self.at.uy * da + self.at.ux * dl) / len;
        o.hu = len * 0.5 + 2.0;
        o.hv = half;
        o.z0 = self.at.z + h0;
        o.top = self.at.z + h1;
        o.rooftop = over;
        self.push(o);
    }

    // A level ring of n straight pieces, its corners turned by `phase` from the plan's.
    fn hoop(&mut self, r: f64, h: f64, n: usize, phase: f32, thick: f32, col: Color) {
        let at = |i: usize| {
            let a = (i as f32) * (TWO_PI / (n as f32)) + phase;
            (r * (cos(a) as f64), r * (sin(a) as f64), h)
        };
        for i in 0..n {
            self.rod(at(i), at(i + 1), thick, thick, col);
        }
    }

    // A cylinder lying on its side, its axis along o (or along a).
    fn drum(&mut self, a: f64, o: f64, h: f64, r: f64, half: f64, along_o: bool, side: u32, end: u32) {
        if !self.holds(a, o) {
            return;
        }
        let (sc, ec) = (self.hex(side), self.hex(end));
        const SIDES: usize = 10;
        for i in 0..SIDES {
            let (c0, s0) = round(i, SIDES);
            let (c1, s1) = round(i + 1, SIDES);
            let mut p = [Vec3::ZERO; 4];
            let corners = [(c0, s0, -1.0), (c1, s1, -1.0), (c1, s1, 1.0), (c0, s0, 1.0)];
            for k in 0..4 {
                let (c, s, e) = corners[k];
                p[k] = if along_o { self.v(a + r * c, o + e * half, h + r * s) } else { self.v(a + e * half, o + r * c, h + r * s) };
            }
            let mid = self.v(a, o, h);
            quad_pts(self.p.b, p[0], p[1], p[2], p[3], mid, sc);
            for (e, x, y) in [(-1.0, p[0], p[1]), (1.0, p[3], p[2])] {
                let c = if along_o { self.v(a, o + e * half, h) } else { self.v(a + e * half, o, h) };
                tri_pts(self.p.b, c, x, y, mid, ec);
            }
        }
    }

    // ------------------------------------------------------------ the lattice

    fn lattice(&mut self) {
        self.p.b.mat = MAT_PLAIN;
        for k in 0..SECTIONS {
            let n = N[k];
            // the bands of aviation paint, the top one red; rust has had some members
            let paint = if k % 2 == 1 { RED } else { PALE };
            for i in 0..n {
                let (c0, s0) = round(i, n);
                let foot = (R[k] * c0, R[k] * s0, Z[k]);
                for way in 0..2 {
                    let j = if way == 0 { i + TURN[k] } else { i + n - TURN[k] };
                    let (c1, s1) = round(j, n);
                    let head = (R[k + 1] * c1, R[k + 1] * s1, Z[k + 1]);
                    let col = if (i * 7 + way * 3 + k * 5) % 11 == 0 { self.hex(RUSTED) } else { self.hex(paint) };
                    self.rod(foot, head, THICK[k], THICK[k + 1], col);
                }
            }
            // the ring on top of the section, and two thin hoops round its waist
            let col = self.hex(if k % 2 == 1 { RUSTED } else { RED });
            self.hoop(R[k + 1], Z[k + 1], n, 0.0, THICK[k + 1] + 3.0, col);
            if self.p.detail {
                let thin = self.hex(paint);
                let turn = (TURN[k] as f32) * (TWO_PI / (n as f32));
                for t in [0.34, 0.68] {
                    // its corners on the members that lean one way
                    let phase = atan2((t * R[k + 1]) as f32 * sin(turn), ((1.0 - t) * R[k]) as f32 + (t * R[k + 1]) as f32 * cos(turn));
                    self.hoop(waist(k, t), Z[k] + (Z[k + 1] - Z[k]) * t, n, phase, 4.0, thin);
                }
            }
        }
        self.feet();
        self.crown();
        self.shell();
    }

    // Concrete blocks under the feet, with their iron shoes.
    fn feet(&mut self) {
        for i in 0..N[0] {
            let (c, s) = round(i, N[0]);
            let (a, o) = (R[0] * c, R[0] * s);
            self.p.b.mat = MAT_CONCRETE;
            self.brick(a - 46.0, a + 46.0, o - 46.0, o + 46.0, -12.0, 24.0, BLOCK);
            self.brick(a - 34.0, a + 34.0, o - 34.0, o + 34.0, 24.0, 38.0, BLOCK);
            self.p.b.mat = MAT_PLAIN;
            self.brick(a - 24.0, a + 24.0, o - 24.0, o + 24.0, 38.0, 46.0, IRON);
            self.solid(a - 46.0, a + 46.0, o - 46.0, o + 46.0, -12.0, 46.0, false);
        }
    }

    // The platform with its rail, the mast and the lamp's glass.
    fn crown(&mut self) {
        let top = Z[SECTIONS];
        const N_DECK: usize = 12;
        const DECK: f64 = 112.0;
        if self.holds(0.0, 0.0) {
            let (deck, under) = (self.hex(0x5a554c), self.hex(0x3c3a35));
            let mid = self.v(0.0, 0.0, top + 14.0);
            let (low, high) = (self.v(0.0, 0.0, top + 10.0), self.v(0.0, 0.0, top + 18.0));
            for i in 0..N_DECK {
                let (c0, s0) = round(i, N_DECK);
                let (c1, s1) = round(i + 1, N_DECK);
                let p = [self.v(DECK * c0, DECK * s0, top + 10.0), self.v(DECK * c1, DECK * s1, top + 10.0), self.v(DECK * c1, DECK * s1, top + 18.0), self.v(DECK * c0, DECK * s0, top + 18.0)];
                quad_pts(self.p.b, p[0], p[1], p[2], p[3], mid, deck);
                tri_pts(self.p.b, low, p[0], p[1], mid, under);
                tri_pts(self.p.b, high, p[3], p[2], mid, deck);
            }
        }
        let iron = self.hex(IRON);
        for i in 0..N_DECK {
            let (c, s) = round(i, N_DECK);
            self.rod((106.0 * c, 106.0 * s, top + 18.0), (106.0 * c, 106.0 * s, top + 54.0), 5.0, 5.0, iron);
        }
        self.hoop(106.0, top + 54.0, N_DECK, 0.0, 5.0, iron);
        let red = self.hex(RED);
        self.rod((0.0, 0.0, top + 14.0), (0.0, 0.0, TOWER_TOP), 13.0, 10.0, red); // (from inside the platform: not in one plane with its underside)
        // stays from the rail to the mast, and two whips
        for i in 0..4 {
            let (c, s) = round(i, 4);
            self.rod((106.0 * c, 106.0 * s, top + 54.0), (0.0, 0.0, top + 150.0), 5.0, 5.0, iron);
        }
        if self.p.detail {
            self.rod((70.0, 70.0, top + 18.0), (84.0, 84.0, top + 170.0), 2.0, 1.0, iron);
            self.rod((-70.0, -60.0, top + 18.0), (-80.0, -68.0, top + 130.0), 2.0, 1.0, iron);
        }
        self.brick(-15.0, 15.0, -15.0, 15.0, TOWER_TOP, TOWER_TOP + 10.0, IRON);
        self.brick(-10.0, 10.0, -10.0, 10.0, TOWER_TOP + 10.0, TOWER_TOP + 36.0, 0x5c1a16); // the glass; its light is daylight.rs's
        self.brick(-13.0, 13.0, -13.0, 13.0, TOWER_TOP + 36.0, TOWER_TOP + 42.0, IRON);
    }

    // What an aeroplane cannot fly into. From over a man's head up each section is a ring of thin walls, at the radius its members have there;
    // below, where one walks, each member is followed by itself, so that there is no wall where there is air.
    fn shell(&mut self) {
        const LOW: f64 = 240.0;
        const SIDES: usize = 12;
        for i in 0..N[0] {
            let (c0, s0) = round(i, N[0]);
            for way in 0..2 {
                let j = if way == 0 { i + TURN[0] } else { i + N[0] - TURN[0] };
                let (c1, s1) = round(j, N[0]);
                let at = |h: f64| {
                    let t = (h - Z[0]) / (Z[1] - Z[0]);
                    (R[0] * c0 * (1.0 - t) + R[1] * c1 * t, R[0] * s0 * (1.0 - t) + R[1] * s1 * t)
                };
                let mut h = Z[0];
                for top in [56.0, 90.0, 130.0, 170.0, 205.0, LOW] {
                    self.wall(KIND_STAND, at(h), at(top), THICK[0] as f64, h, top, h >= 56.0);
                    h = top;
                }
            }
        }
        for k in 0..SECTIONS {
            let foot = Z[k].max(LOW);
            let span = Z[k + 1] - Z[k];
            for slice in 0..3 {
                let h0 = foot + (Z[k + 1] - foot) * (slice as f64) / 3.0;
                let h1 = foot + (Z[k + 1] - foot) * ((slice + 1) as f64) / 3.0;
                let (r0, r1) = (waist(k, (h0 - Z[k]) / span), waist(k, (h1 - Z[k]) / span));
                let mid = waist(k, ((h0 + h1) * 0.5 - Z[k]) / span);
                let half = (r0 - mid).abs().max((r1 - mid).abs()) + (THICK[k] as f64);
                for i in 0..SIDES {
                    let (c0, s0) = round(i, SIDES);
                    let (c1, s1) = round(i + 1, SIDES);
                    self.wall(KIND_FENCE, (mid * c0, mid * s0), (mid * c1, mid * s1), half, h0, h1, true);
                }
            }
        }
        // the platform and the mast
        let top = Z[SECTIONS];
        self.wall(KIND_FENCE, (-100.0, 0.0), (100.0, 0.0), 100.0, top, top + 54.0, true);
        self.wall(KIND_FENCE, (-14.0, 0.0), (14.0, 0.0), 14.0, top + 54.0, TOWER_TOP + 42.0, true);
    }

    // ------------------------------------------------------------ the hut and the feeder

    // The tuning hut in the middle of the foot: one walks in by the door towards the gate.
    fn hut(&mut self) {
        let [a, o, t, high] = HUT;
        let [door, lintel] = DOOR;
        let walls = [
            (-a, -a + t, -o, o, 0.0, high, false),
            (-a + t, a, -o, -o + t, 0.0, high, false),
            (-a + t, a, o - t, o, 0.0, high, false),
            (a - t, a, -o + t, -door, 0.0, high, false),
            (a - t, a, door, o - t, 0.0, high, false),
            (a - t, a, -door, door, lintel, high, true),
        ];
        self.p.b.mat = MAT_CONCRETE;
        for (a0, a1, o0, o1, h0, h1, over) in walls {
            self.brick(a0, a1, o0, o1, h0 - 1.0, h1, 0x8f8a7c);
            self.solid(a0, a1, o0, o1, h0, h1, over);
        }
        self.brick(-a + t, a - t, -o + t, o - t, -2.0, 1.5, 0x77736a);
        self.brick(-a - 12.0, a + 12.0, -o - 12.0, o + 12.0, high, high + 9.0, 0x55514a);
        self.solid(-a - 12.0, a + 12.0, -o - 12.0, o + 12.0, high, high + 9.0, true);
        self.p.b.mat = MAT_PLAIN;
        // the door, long off its latch, standing open along the wall
        self.brick(a + 1.0, a + 4.0, door + 2.0, door + 46.0, 2.0, lintel - 2.0, 0x4e5a50);
        self.brick(-a - 8.0, -a + 2.0, -5.0, 5.0, high + 9.0, high + 16.0, IRON); // where the feeder goes in
        // inside: the coil that tuned the mast, on insulators, and a cabinet of switches
        self.solid(-a + t, -a + 40.0, -o + t, o - t, 0.0, 70.0, false);
        if !self.p.detail {
            return;
        }
        let (white, copper) = (self.hex(0xd8d4c6), self.hex(0xa4683a));
        for (u, v) in [(-48.0, -38.0), (-28.0, -38.0), (-48.0, -18.0), (-28.0, -18.0)] {
            self.rod((u, v, 1.5), (u, v, 22.0), 4.0, 3.0, white);
        }
        for k in 0..7 {
            let h = 24.0 + (k as f64) * 6.0;
            for i in 0..8 {
                let (c0, s0) = round(i, 8);
                let (c1, s1) = round(i + 1, 8);
                self.rod((-38.0 + 15.0 * c0, -28.0 + 15.0 * s0, h), (-38.0 + 15.0 * c1, -28.0 + 15.0 * s1, h), 1.6, 1.6, copper);
            }
        }
        self.brick(-a + t + 0.5, -a + 30.0, 8.0, o - t - 0.5, 1.5, 66.0, 0x59655c);
        for k in 0..3 {
            let v = 14.0 + (k as f64) * 12.0;
            self.brick(-a + 30.0, -a + 32.0, v, v + 7.0, 40.0, 52.0, 0x1f211f);
            self.brick(-a + 30.0, -a + 33.0, v + 2.0, v + 5.0, 26.0, 34.0, 0xc9c2a8);
        }
    }

    // The feeder from the hall's side wall to the hut, on low trestles high enough to walk under.
    fn feeder(&mut self) {
        let from = (HALL[0] - HALL[2] * 0.5, HALL[1] - 100.0, 132.0);
        let to = (-HUT[0] - 4.0, 0.0, HUT[3] + 14.0);
        let at = |t: f64| (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        self.p.b.mat = MAT_PLAIN;
        let (iron, wire, white) = (self.hex(IRON), self.hex(0x2d2c29), self.hex(0xd8d4c6));
        let mut last = from;
        for t in [0.18, 0.36, 0.54, 0.72] {
            let (a, o) = at(t);
            for side in [-1.0, 1.0] {
                self.rod((a, o + side * 22.0, -4.0), (a, o + side * 6.0, 104.0), 5.5, 5.0, iron);
                self.solid(a - 6.0, a + 6.0, o + side * 18.0 - 6.0, o + side * 18.0 + 6.0, 0.0, 70.0, false);
            }
            self.rod((a, o - 18.0, 104.0), (a, o + 18.0, 104.0), 5.0, 5.0, iron);
            self.rod((a, o, 104.0), (a, o, 118.0), 5.0, 3.0, white);
            self.rod(last, (a, o, 118.0), 2.5, 2.5, wire);
            last = (a, o, 118.0);
        }
        // over the hut's roof to its far wall
        self.rod(last, (HUT[0] + 16.0, 0.0, HUT[3] + 22.0), 2.5, 2.5, wire);
        self.rod((HUT[0] + 16.0, 0.0, HUT[3] + 22.0), to, 2.5, 2.5, wire);
    }

    // ------------------------------------------------------------ the yard

    // One concrete panel from p to q (along a or along o), with the raised diamonds such fences have.
    fn panel(&mut self, p: (f64, f64), q: (f64, f64)) {
        let along_a = (p.1 - q.1).abs() < 1.0;
        let (a0, a1, o0, o1) = (p.0.min(q.0), p.0.max(q.0), p.1.min(q.1), p.1.max(q.1));
        self.p.b.mat = MAT_CONCRETE;
        let (g0, g1, k0, k1) = if along_a { (a0 + 1.5, a1 - 1.5, o0 - 6.0, o0 + 6.0) } else { (a0 - 6.0, a0 + 6.0, o0 + 1.5, o1 - 1.5) };
        self.brick(g0, g1, k0, k1, -10.0, 78.0, PANEL);
        self.solid(g0, g1, k0, k1, -10.0, 88.0, false);
        self.brick(a0 - 9.0, a0 + 9.0, o0 - 9.0, o0 + 9.0, -10.0, 88.0, 0x8e8a80);
        let (ca, co) = ((a0 + a1) * 0.5, (o0 + o1) * 0.5);
        if !self.p.detail || !self.holds(ca, co) {
            return;
        }
        let col = self.hex(0x96927f);
        let len = if along_a { a1 - a0 } else { o1 - o0 };
        for face in [-6.6, 6.6] {
            for k in [-0.24, 0.24] {
                let shape = [(-34.0, 40.0), (0.0, 16.0), (34.0, 40.0), (0.0, 64.0)];
                let mut pts = [Vec3::ZERO; 4];
                for n in 0..4 {
                    let (u, h) = shape[n];
                    pts[n] = if along_a { self.v(ca + len * k + u, co + face, h) } else { self.v(ca + face, co + len * k + u, h) };
                }
                let inside = if along_a { self.v(ca + len * k, co, 40.0) } else { self.v(ca, co + len * k, 40.0) };
                quad_pts(self.p.b, pts[0], pts[1], pts[2], pts[3], inside, col);
            }
        }
    }

    // A run of panels from p to q, but for those `down`, which lie where they fell, outwards (`out`: -1 or 1 along o).
    fn run(&mut self, p: (f64, f64), q: (f64, f64), down: &[usize], out: f64) {
        let len = (q.0 - p.0).abs() + (q.1 - p.1).abs();
        let n = (len / 200.0).round().max(1.0) as usize;
        let at = |k: usize| (p.0 + (q.0 - p.0) * (k as f64) / (n as f64), p.1 + (q.1 - p.1) * (k as f64) / (n as f64));
        for k in 0..n {
            let (s, e) = (at(k), at(k + 1));
            if down.iter().any(|d| *d == k) {
                // (flat on the ground: one walks over it)
                self.p.b.mat = MAT_CONCRETE;
                let tip = if k % 2 == 0 { 0.0 } else { 14.0 };
                let (u, v) = (s.1 + out * (14.0 + tip), s.1 + out * (98.0 + tip));
                self.brick(s.0 + 8.0, e.0 - 8.0, u.min(v), u.max(v), -6.0, 4.0 + tip * 0.2, PANEL);
                continue;
            }
            self.panel(s, e);
        }
        let last = at(n);
        self.p.b.mat = MAT_CONCRETE;
        self.brick(last.0 - 9.5, last.0 + 9.5, last.1 - 9.5, last.1 + 9.5, -10.0, 89.0, 0x8e8a80);
        self.solid(last.0 - 9.5, last.0 + 9.5, last.1 - 9.5, last.1 + 9.5, -10.0, 89.0, false);
    }

    fn fence(&mut self) {
        let [a0, a1, o0, o1] = FENCE;
        self.run((a0, o0), (a1, o0), &[5, 6], -1.0);
        self.run((a0, o1), (a1, o1), &[], 1.0);
        self.run((a0, o0), (a0, o1), &[], 1.0);
        self.run((a1, o0), (a1, -GATE), &[], 1.0);
        self.run((a1, GATE), (a1, o1), &[], 1.0);
        // the gate: its posts, one leaf swung in, the other gone; and the order to stop
        self.p.b.mat = MAT_PLAIN;
        for side in [-1.0, 1.0] {
            self.brick(a1 - 11.0, a1 + 11.0, side * GATE - 11.0, side * GATE + 11.0, -6.0, 118.0, IRON);
        }
        for h in [14.0, 48.0, 82.0] {
            self.brick(a1 - 140.0, a1 - 12.0, GATE - 4.0, GATE + 2.0, h, h + 10.0, RUSTED);
        }
        for k in 0..6 {
            let a = a1 - 138.0 + (k as f64) * 25.0;
            self.brick(a, a + 10.0, GATE - 5.0, GATE + 1.0, 8.0, 100.0, RUSTED);
        }
        self.solid(a1 - 140.0, a1 - 12.0, GATE - 5.0, GATE + 3.0, 0.0, 100.0, false);
        // the sign on the fence, facing the road
        let (sa, so) = (a1 + 8.0, -GATE - 110.0);
        self.brick(a1 + 6.5, sa, so - 62.0, so + 62.0, 28.0, 74.0, 0xd9d3bd);
        if self.holds(sa, so) && !self.p.far {
            let origin = self.v(sa + 1.0, so, 51.0);
            let right = (self.v(sa, so - 100.0, 51.0) - self.v(sa, so, 51.0)) * 1.0;
            let normal = (self.v(sa + 100.0, so, 51.0) - self.v(sa, so, 51.0)) * 1.0;
            let ink = self.hex(0x8c2a20);
            cyrillic::add_text(self.p.b, origin, right, Vec3::new(0.0, 1.0, 0.0), normal, &[20, 21, 17, 12], 1.0, 0.28, 0.022, ink);
        }
    }

    // The lorry that never left, its nose to the gate.
    fn lorry(&mut self) {
        let (a, o) = (1290.0, -430.0);
        self.p.b.mat = MAT_PLAIN;
        self.brick(a - 130.0, a + 150.0, o - 30.0, o + 30.0, 24.0, 40.0, IRON);
        for u in [-95.0, -38.0, 120.0] {
            for side in [-1.0, 1.0] {
                self.drum(a + u, o + side * 45.0, 24.0, 25.0, 10.0, true, 0x23231f, 0x53564a);
            }
        }
        // the cab and the bonnet, their glass dark
        self.brick(a + 58.0, a + 122.0, o - 52.0, o + 52.0, 40.0, 78.0, OLIVE);
        self.brick(a + 60.0, a + 116.0, o - 50.0, o + 50.0, 78.0, 112.0, OLIVE);
        self.brick(a + 56.0, a + 120.0, o - 53.0, o + 53.0, 112.0, 119.0, 0x49523a);
        self.brick(a + 122.0, a + 172.0, o - 34.0, o + 34.0, 40.0, 76.0, 0x5e5a3c);
        self.brick(a + 172.0, a + 175.0, o - 28.0, o + 28.0, 46.0, 70.0, IRON);
        for side in [-1.0, 1.0] {
            self.brick(a + 100.0, a + 150.0, o + side * 46.0 - 12.0, o + side * 46.0 + 12.0, 50.0, 56.0, OLIVE);
            self.brick(a + 68.0, a + 106.0, o + side * 50.6 - 0.8, o + side * 50.6 + 0.8, 82.0, 106.0, 0x27343a);
        }
        self.brick(a + 116.4, a + 117.6, o - 42.0, o + 42.0, 82.0, 106.0, 0x2c3d44);
        self.brick(a + 172.0, a + 179.0, o - 52.0, o + 52.0, 32.0, 44.0, IRON);
        // the bed, its boards, the bows of the tilt and what is left of the canvas
        self.p.b.mat = MAT_WOOD;
        self.brick(a - 135.0, a + 50.0, o - 54.0, o + 54.0, 40.0, 50.0, 0x6a5a42);
        for side in [-1.0, 1.0] {
            self.brick(a - 135.0, a + 50.0, o + side * 52.0 - 2.5, o + side * 52.0 + 2.5, 50.0, 76.0, OLIVE);
        }
        self.brick(a + 45.0, a + 50.0, o - 49.0, o + 49.0, 50.0, 76.0, OLIVE);
        self.p.b.mat = MAT_PLAIN;
        let iron = self.hex(IRON);
        for k in 0..4 {
            let u = a - 128.0 + (k as f64) * 57.0;
            for side in [-1.0, 1.0] {
                self.rod((u, o + side * 50.0, 76.0), (u, o + side * 42.0, 122.0), 5.0, 5.0, iron);
            }
            self.rod((u, o - 42.0, 122.0), (u, o + 42.0, 122.0), 5.0, 5.0, iron);
        }
        self.brick(a - 14.0, a + 43.0, o - 46.0, o + 46.0, 122.0, 127.0, 0x6d6a4e);
        self.brick(a - 14.0, a + 43.0, o + 47.0, o + 50.0, 80.0, 124.0, 0x66634a);
        self.brick(a - 71.0, a - 14.0, o - 46.0, o + 4.0, 122.0, 126.0, 0x6d6a4e);
        // crates that were to go
        self.p.b.mat = MAT_WOOD;
        self.brick(a - 120.0, a - 70.0, o - 40.0, o + 6.0, 50.0, 86.0, 0x80683f);
        self.brick(a - 60.0, a - 20.0, o - 8.0, o + 38.0, 50.0, 78.0, 0x735d3a);
        self.solid(a - 136.0, a + 50.0, o - 56.0, o + 56.0, 0.0, 86.0, false);
        self.solid(a + 50.0, a + 180.0, o - 56.0, o + 56.0, 0.0, 119.0, false);
    }

    // A point of a dish's own frame (across it, up it, out of its hollow) in the yard's.
    fn aim(a: f64, o: f64, h: f64, turn: f32, x: f64, y: f64, d: f64) -> (f64, f64, f64) {
        let (c, s) = (cos(turn) as f64, sin(turn) as f64);
        let (up, level) = (0.64, 0.77); // it looks 40 degrees up
        (a - s * x - c * up * y + c * level * d, o + c * x - s * up * y + s * level * d, h + level * y + up * d)
    }

    // A dish on the ground: its hollow side and its back, its feed on three struts.
    fn dish(&mut self, a: f64, o: f64, r: f64, turn: f32) {
        let high = r + 26.0;
        self.p.b.mat = MAT_CONCRETE;
        self.brick(a - 34.0, a + 34.0, o - 34.0, o + 34.0, -8.0, 18.0, BLOCK);
        self.p.b.mat = MAT_PLAIN;
        let iron = self.hex(IRON);
        let (c, s) = (cos(turn) as f64, sin(turn) as f64);
        for side in [-1.0, 1.0] {
            let head = Yard::aim(a, o, high, turn, side * r * 0.3, -r * 0.2, -6.0);
            self.rod((a - s * side * 26.0, o + c * side * 26.0, 16.0), head, 7.0, 6.0, iron);
        }
        self.rod((a - c * 30.0, o - s * 30.0, 16.0), Yard::aim(a, o, high, turn, 0.0, -r * 0.4, -5.0), 6.0, 5.0, iron);
        if self.holds(a, o) {
            let (face, back) = (self.hex(0xbdbaae), self.hex(0x827d70));
            const SIDES: usize = 14;
            for i in 0..SIDES {
                let (c0, s0) = round(i, SIDES);
                let (c1, s1) = round(i + 1, SIDES);
                for (q0, q1) in [(0.0, 0.55), (0.55, 1.0)] {
                    // the hollow is seen from ahead, the back from behind: 5 apart
                    for (off, col, from) in [(0.0, face, -r), (-5.0, back, r)] {
                        let corners = [(q0, c0, s0), (q1, c0, s0), (q1, c1, s1), (q0, c1, s1)];
                        let mut p = [Vec3::ZERO; 4];
                        for n in 0..4 {
                            let (q, cn, sn) = corners[n];
                            let w = Yard::aim(a, o, high, turn, r * q * cn, r * q * sn, r * q * q * 0.34 - r * 0.2 + off);
                            p[n] = self.v(w.0, w.1, w.2);
                        }
                        let away = Yard::aim(a, o, high, turn, 0.0, 0.0, from);
                        let inside = self.v(away.0, away.1, away.2);
                        if q0 == 0.0 {
                            tri_pts(self.p.b, p[0], p[1], p[2], inside, col);
                        } else {
                            quad_pts(self.p.b, p[0], p[1], p[2], p[3], inside, col);
                        }
                    }
                }
            }
        }
        let focus = Yard::aim(a, o, high, turn, 0.0, 0.0, r * 0.75);
        for i in 0..3 {
            let (c0, s0) = round(i, 3);
            self.rod(Yard::aim(a, o, high, turn, r * 0.8 * s0, r * 0.8 * c0, r * 0.02), focus, 3.0, 2.0, iron);
        }
        self.rod(focus, Yard::aim(a, o, high, turn, 0.0, 0.0, r * 0.88), 6.0, 5.0, iron);
        self.solid(a - 34.0, a + 34.0, o - 34.0, o + 34.0, -8.0, 64.0, false);
        self.solid(a - r * 0.75, a + r * 0.75, o - r * 0.75, o + r * 0.75, 64.0, high + r * 0.8, true);
    }

    fn things(&mut self) {
        self.lorry();
        self.dish(-500.0, -500.0, 130.0, 0.5);
        self.dish(-150.0, -630.0, 95.0, 1.9);
        // cable drums: two on their rims, one on its side
        self.p.b.mat = MAT_WOOD;
        for (a, o) in [(520.0, -620.0), (640.0, -600.0)] {
            for side in [-1.0, 1.0] {
                self.drum(a, o + side * 30.0, 52.0, 52.0, 6.0, true, 0x6f5a3c, 0x81694a);
            }
            self.drum(a, o, 52.0, 27.0, 24.0, true, 0x2c2b28, 0x2c2b28);
            self.solid(a - 52.0, a + 52.0, o - 37.0, o + 37.0, 0.0, 104.0, false);
        }
        self.brick(548.0, 626.0, -500.0, -422.0, -3.0, 9.0, 0x6f5a3c);
        self.brick(562.0, 612.0, -486.0, -436.0, 9.0, 46.0, 0x2c2b28);
        self.brick(544.0, 630.0, -504.0, -418.0, 46.0, 56.0, 0x81694a);
        self.solid(544.0, 630.0, -504.0, -418.0, 0.0, 56.0, false);
        // the fuel tank for the generator, on two saddles, and its pipe to the hall
        let wall = HALL[0] + HALL[2] * 0.5;
        let a = wall + 72.0;
        self.p.b.mat = MAT_PLAIN;
        self.drum(a, 610.0, 66.0, 42.0, 100.0, true, 0x7a6f52, 0x6b4a33);
        self.drum(a, 610.0, 66.0, 43.0, 8.0, true, 0x6e4330, 0x6e4330);
        self.p.b.mat = MAT_CONCRETE;
        for o in [545.0, 675.0] {
            self.brick(a - 36.0, a + 36.0, o - 9.0, o + 9.0, -6.0, 32.0, BLOCK);
        }
        self.p.b.mat = MAT_PLAIN;
        let iron = self.hex(IRON);
        self.rod((a, 511.0, 40.0), (a, 511.0, 12.0), 5.0, 5.0, iron);
        self.rod((a, 511.0, 12.0), (wall, 511.0, 12.0), 5.0, 5.0, iron);
        self.solid(a - 43.0, a + 43.0, 510.0, 711.0, 0.0, 109.0, false);
        // barrels by the tank, one fallen
        for (u, v) in [(a - 8.0, 760.0), (a - 52.0, 778.0)] {
            self.brick(u - 17.0, u + 17.0, v - 17.0, v + 17.0, -2.0, 46.0, 0x54634f);
            self.brick(u - 18.0, u + 18.0, v - 18.0, v + 18.0, 14.0, 18.0, IRON);
            self.solid(u - 18.0, u + 18.0, v - 18.0, v + 18.0, 0.0, 46.0, false);
        }
        self.drum(a - 120.0, 790.0, 17.0, 17.0, 24.0, false, 0x8a4a2e, 0x6b4a33);
        self.solid(a - 144.0, a - 96.0, 773.0, 807.0, 0.0, 34.0, false);
    }
}

pub fn add(p: &mut Patch, t: &Tower) {
    if !p.near(t.at.x, t.at.y, 1900.0) {
        return;
    }
    let fr = Frame { x: t.at.x - p.ox(), y: t.at.y - p.oy(), fx: t.at.uy, fy: -t.at.ux };
    let mat = p.b.mat;
    let mut y = Yard { p: p, at: t.at, fr: fr };
    y.lattice();
    y.hut();
    y.feeder();
    y.fence();
    y.things();
    y.p.b.mat = mat;
}
