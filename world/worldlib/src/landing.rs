// landing - what stands at the ferry's two landings (worldgen::places::Quay, FERRY and FERRY_ISLE) besides their floors (deck.rs) and the terminals
// (wharf.rs): the lanes for waiting cars, the barriers, ПАРОМ over the road, the board with the times, bollards, lamps and the dolphins beside
// the ramp's end. The two cars still waiting are real ones (parkedcars.rs). The two landings are alike; the wear is the other way round across.
//
// Places are the landing's: a out to sea, o to its left. Kept free: the ramp's right half (o 110 to 250) for a car to the ferry, the middle for
// who walks, and the sea beside her berth (boats.rs).

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::places::{Quay, FERRY_ISLE};

use crate::cyrillic;
use crate::deck::LIFT;
use crate::landmarks::{Patch, FAR_FOOT};
use crate::obstacle::{Obstacle, KIND_POLE, KIND_STAND};
use crate::shapes::{link, prism, pt, quad_pts};
use crate::solids::Here;
use crate::town::{clip_chunk, Frame};

const STEEL: u32 = 0x6f726e;
const RUST: u32 = 0x7d4a30;
const BOARD: u32 = 0x2f4658;
const WHITE: u32 = 0xd6d2c2;
const RED: u32 = 0xa8402f;
const DARK: u32 = 0x2b2a27;
const TIMBER: u32 = 0x5b4836;
const STOP: f64 = 1080.0; // where cars wait for the ramp to come down, along `a`

// Letters of cyrillic.rs: ПАРОМ, РАСПИСАНИЕ; a figure d is 35 + d, the point 45.
const PAROM: [u8; 5] = [18, 3, 19, 17, 15];
const TIMES: [u8; 10] = [19, 3, 20, 18, 11, 20, 3, 16, 11, 8];
const HOURS: [[u8; 5]; 4] = [[35, 42, 45, 35, 35], [36, 35, 45, 38, 35], [36, 39, 45, 35, 35], [36, 43, 45, 38, 35]];

// Steel, the signs' board and their letters; in the richer look tarnished, faded and dull. What is drawn next is weathered then, from
// `foot` up (rooms.glsl, rm_outside).
fn old_iron(y: &mut Yard, foot: f64) -> (Color, Color, Color) {
    let pal = y.p.pal;
    if !pal.rich {
        y.p.b.mat = MAT_ENAMEL;
        return (pal.hex(STEEL), pal.hex(BOARD), pal.hex(WHITE));
    }
    y.p.b.mat = MAT_CONCRETE;
    y.p.b.grain = crate::roompaint::foot_byte(foot);
    (pal.hex(0x8e877a), pal.hex(0x5c7874), pal.hex(0xbab39d))
}

// What the landing is built into: the chunk's part of it, in the landing's frame.
struct Yard<'a, 'b> {
    p: &'a mut Patch<'b>,
    q: &'a Quay,
    fr: Frame, // its f runs out to sea, its a to the left of that: at(o, a, height)
}

impl Yard<'_, '_> {
    fn here(&self, a: f64, o: f64) -> bool {
        let w = self.q.at.at(a, o);
        self.p.holds(w.0, w.1)
    }

    // A box from a0 to a1, o0 to o1 and h0 to h1, if its middle is in the chunk.
    fn cuboid(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, col: Color) {
        if self.here((a0 + a1) * 0.5, (o0 + o1) * 0.5) {
            self.fr.cuboid(self.p.b, o0, o1, a0, a1, h0, h1, col);
        }
    }

    // What stops people, cars and shots there: a box.
    fn solid(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, z0: f64, top: f64) {
        let (a, o) = ((a0 + a1) * 0.5, (o0 + o1) * 0.5);
        if !self.here(a, o) {
            return;
        }
        let w = self.q.at.at(a, o);
        let mut t = Obstacle::new(KIND_STAND);
        t.x = w.0;
        t.y = w.1;
        t.ux = self.q.at.ux;
        t.uy = self.q.at.uy;
        t.hu = (a1 - a0) * 0.5;
        t.hv = (o1 - o0) * 0.5;
        t.z0 = z0;
        t.top = top;
        self.p.obs.push(t);
    }

    // The frame of a thing that stands at (a, o): its u along `a`, its w along `o`.
    fn stand(&self, a: f64, o: f64, h: f64) -> Here {
        let origin = self.fr.at(o, a, h);
        Here { origin: origin, u: self.fr.at(o, a + 1.0, h) - origin, w: self.fr.at(o + 1.0, a, h) - origin, up: Vec3::new(0.0, 0.01, 0.0) }
    }

    // A round post on its own, from z0 to z1.
    fn post(&mut self, a: f64, o: f64, r: f64, z0: f64, z1: f64, col: Color) {
        if self.here(a, o) {
            let w = self.q.at.at(a, o);
            prism(self.p.b, w.0 - self.p.ox(), w.1 - self.p.oy(), z0, r, z1 - z0, 6, true, col);
            self.p.obs.push(Obstacle::circle(KIND_POLE, w.0, w.1, r, z0, z1));
        }
    }

    // Paint on a floor: a rectangle cut to the chunk, so far over it that the two do not flicker.
    fn paint(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h: f64, col: Color) {
        let (ox, oy) = (self.p.ox(), self.p.oy());
        let q = self.q;
        let at = |a: f64, o: f64| {
            let w = q.at.at(a, o);
            (w.0 - ox, w.1 - oy)
        };
        let poly = clip_chunk(&[at(a0, o0), at(a1, o0), at(a1, o1), at(a0, o1)]);
        for t in 1..poly.len().max(2) - 1 {
            let c = [poly[0], poly[t], poly[t + 1]];
            crate::shapes::tri_pts(self.p.b, pt(c[0].0, h, c[0].1), pt(c[1].0, h, c[1].1), pt(c[2].0, h, c[2].1), pt(c[0].0, h - 500.0, c[0].1), col);
        }
    }

    // Letters on a face that looks along (na, no) of the frame, `high` units tall in the middle of (a, o, h).
    fn words(&mut self, a: f64, o: f64, h: f64, na: f64, no: f64, ids: &[u8], wide: f64, high: f64, col: Color) {
        if !self.here(a, o) {
            return;
        }
        let zero = self.fr.at(0.0, 0.0, 0.0);
        let (fa, fo) = (self.fr.at(0.0, 100.0, 0.0) - zero, self.fr.at(100.0, 0.0, 0.0) - zero);
        let normal = fa * (na as f32) + fo * (no as f32);
        // to the right of who looks at the face
        let right = fa * (no as f32) - fo * (na as f32); // (o is to the right of who looks out to sea: y grows to the south)
        cyrillic::add_text(self.p.b, self.fr.at(o, a, h), right, Vec3::new(0.0, 1.0, 0.0), normal, ids, (wide * 0.01) as f32, (high * 0.01) as f32, (high * 0.0008) as f32, col);
    }
}

// The lanes: white lines and arrows toward the ramp's end, and the line one stops at.
fn lanes(y: &mut Yard, z: f64) {
    let white = y.p.pal.hex(WHITE).scaled(0.85);
    y.p.b.mat = MAT_PLAIN;
    for o in [-190.0f64, -42.0, 110.0, 250.0] {
        let mut a: f64 = -660.0;
        while a < 1050.0 {
            // worn away here and there
            if !(o == -42.0 && a > 100.0 && a < 420.0) {
                // (the two in the middle end at the line one stops at)
                let to = if o.abs() < 180.0 { (a + 130.0).min(STOP) } else { a + 130.0 };
                y.paint(a, to, o - 3.0, o + 3.0, z + 0.7, white);
            }
            a += 165.0;
        }
    }
    y.paint(STOP, STOP + 16.0, -186.0, 246.0, z + 0.7, y.p.pal.hex(0xc7a640));
    for (a, o) in [(520.0, 180.0), (760.0, -116.0)] {
        y.paint(a, a + 90.0, o - 7.0, o + 7.0, z + 0.7, white);
        y.paint(a + 90.0, a + 108.0, o - 24.0, o + 24.0, z + 0.7, white);
        y.paint(a + 108.0, a + 124.0, o - 12.0, o + 12.0, z + 0.7, white);
    }
}

// The barriers at the head of the ramp: one arm up, the other broken off and lying.
fn barriers(y: &mut Yard, z: f64, mirrored: bool) {
    let (steel, red, white) = (y.p.pal.hex(STEEL), y.p.pal.hex(RED), y.p.pal.hex(WHITE));
    let a = -640.0;
    for side in [-1.0, 1.0] {
        let o: f64 = side * 244.0;
        y.p.b.mat = MAT_ENAMEL;
        y.cuboid(a - 10.0, a + 10.0, o - 9.0, o + 9.0, z, z + 42.0, steel);
        y.solid(a - 10.0, a + 10.0, o - 9.0, o + 9.0, z - 5.0, z + 42.0);
        // (the hanging stump stays within the post's box and a little inside it)
        let up = (side > 0.0) != mirrored;
        for k in 0..6 {
            let col = if k % 2 == 0 { red } else { white };
            let t = k as f64;
            if up {
                if y.here(a, o) {
                    let (p0, p1) = (y.fr.at(o - side * 4.0 * t, a, z + 42.0 + 21.0 * t), y.fr.at(o - side * 4.0 * (t + 1.0), a, z + 63.0 + 21.0 * t));
                    link(y.p.b, p0, p1, 0.055, 0.055, col);
                }
            } else if k < 2 {
                // the stump hangs down the post's inner face, out of a car's way
                if !y.p.far {
                    y.cuboid(a - 3.0, a + 3.0, o - side * 15.0, o - side * 9.0, z + 42.0 - 18.0 * (t + 1.0), z + 42.0 - 18.0 * t, col);
                }
            } else if k > 2 && !y.p.far {
                // what broke off: flat on the floor, thin enough to walk over
                let s = o - side * 22.0 * t;
                y.cuboid(a + 30.0 + 6.0 * t, a + 36.0 + 6.0 * t, s - 11.0, s + 11.0, z + 0.8, z + 5.0, col);
            }
        }
    }
}

// ПАРОМ over the road: two steel posts and a board across, its letters to who comes and to who goes.
fn gantry(y: &mut Yard, z: f64) {
    let (steel, board, white) = old_iron(y, z - 60.0);
    let a = -780.0;
    for o in [-290.0, 290.0] {
        y.post(a, o, 10.0, z - 5.0, z + 230.0, steel);
        y.cuboid(a - 16.0, a + 16.0, o - 16.0, o + 16.0, z - 5.0, z + 8.0, steel);
    }
    // (in pieces: each is drawn by the chunk its middle is in)
    for k in 0..6 {
        let o = -290.0 + 580.0 * (k as f64) / 6.0;
        y.cuboid(a - 5.0, a + 5.0, o, o + 580.0 / 6.0, z + 220.0, z + 230.0, steel);
    }
    y.cuboid(a - 5.0, a + 5.0, -130.0, 130.0, z + 172.0, z + 220.0, board);
    y.words(a - 6.0, 0.0, z + 197.0, -1.0, 0.0, &PAROM, 210.0, 34.0, white);
    y.words(a + 6.0, 0.0, z + 197.0, 1.0, 0.0, &PAROM, 210.0, 34.0, white);
    y.p.b.grain = GRAIN_NONE;
}

// The board with the times, beside the road: nobody has sailed by them for years.
fn timetable(y: &mut Yard, z: f64) {
    let (steel, board, white) = old_iron(y, z - 60.0);
    let (a, o) = (-880.0, -360.0);
    for s in [-60.0, 60.0] {
        y.cuboid(a + s - 5.0, a + s + 5.0, o - 5.0, o + 5.0, z - 4.0, z + 30.0, steel);
    }
    y.cuboid(a - 74.0, a + 74.0, o - 5.0, o + 5.0, z + 30.0, z + 134.0, board);
    y.solid(a - 74.0, a + 74.0, o - 5.0, o + 5.0, z - 4.0, z + 134.0);
    y.p.b.grain = GRAIN_NONE;
    if !y.p.detail {
        return;
    }
    let face = o + 5.8;
    y.words(a, face, z + 119.0, 0.0, 1.0, &TIMES, 134.0, 15.0, y.p.pal.hex(0xe0c060));
    for (k, row) in HOURS.iter().enumerate() {
        let h = z + 96.0 - 18.0 * (k as f64);
        y.words(a - 36.0, face, h, 0.0, 1.0, row, 56.0, 12.0, white);
        y.words(a + 36.0, face, h - 1.0, 0.0, 1.0, row, 56.0, 12.0, white.scaled(0.7));
    }
}

// Three piles driven together and lashed, standing out of the sea beside the ramp's end.
fn dolphin(y: &mut Yard, a: f64, o: f64, z: f64) {
    if !y.here(a, o) {
        return;
    }
    let (timber, rust) = (y.p.pal.hex(TIMBER), y.p.pal.hex(RUST));
    let low = if y.p.far { FAR_FOOT } else { y.p.ground(y.q.at.at(a, o).0, y.q.at.at(a, o).1) - 12.0 };
    let w = y.q.at.at(a, o);
    let (x, yy) = (w.0 - y.p.ox(), w.1 - y.p.oy());
    y.p.b.mat = MAT_WOOD;
    for (k, (dx, dy)) in [(-13.0, -9.0), (14.0, -7.0), (-1.0, 15.0)].iter().enumerate() {
        let top = z + 36.0 + 8.0 * (k as f64);
        prism(y.p.b, x + dx, yy + dy, low, 12.0, top - low, 6, true, timber.scaled(1.0 - 0.12 * (k as f32)));
    }
    y.p.b.mat = MAT_PLAIN;
    prism(y.p.b, x, yy, z + 12.0, 29.0, 7.0, 8, false, rust);
    y.p.obs.push(Obstacle::circle(KIND_POLE, w.0, w.1, 29.0, low, z + 52.0));
}

// A lamp that does not light.
fn lamp(y: &mut Yard, a: f64, o: f64, z: f64, toward: f64) {
    if y.p.pal.rich && !y.p.far {
        if y.here(a, o) {
            let w = y.q.at.at(a, o);
            y.p.obs.push(Obstacle::circle(KIND_POLE, w.0, w.1, 5.0, z - 4.0, z + 170.0));
            let h = y.stand(a, o, z).moved(0.0, 0.0, 0.0, 1.5707963 * toward);
            crate::oldyard::lamp(y.p.b, y.p.pal, &h, 170.0, 34.0, false);
        }
        return;
    }
    let dark = y.p.pal.hex(DARK);
    let (steel, _, _) = old_iron(y, z - 60.0);
    y.post(a, o, 5.0, z - 4.0, z + 170.0, steel);
    if !y.p.far {
        y.cuboid(a - 2.0, a + 2.0, o.min(o + toward * 34.0), o.max(o + toward * 34.0), z + 164.0, z + 168.0, steel);
    }
    y.cuboid(a - 8.0, a + 8.0, o + toward * 34.0 - 9.0, o + toward * 34.0 + 9.0, z + 156.0, z + 166.0, dark);
    y.p.b.grain = GRAIN_NONE;
}

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 3000.0) {
        return;
    }
    let (ox, oy) = (p.ox(), p.oy());
    let fr = Frame { x: q.at.x - ox, y: q.at.y - oy, fx: q.at.ux, fy: q.at.uy };
    let mut y = Yard { p: p, q: q, fr: fr };
    let ground = q.at.z;
    let z = q.at.z + LIFT;
    let mirrored = q.kind == FERRY_ISLE;
    if !y.p.far {
        lanes(&mut y, z);
    }
    barriers(&mut y, z, mirrored);
    gantry(&mut y, ground);
    timetable(&mut y, ground);
    for (a, o) in [(1330.0, -310.0), (1100.0, -318.0)] {
        dolphin(&mut y, a, o, z);
    }
    lamp(&mut y, -690.0, 310.0, ground, -1.0);
    lamp(&mut y, -690.0, -310.0, ground, 1.0);
    lamp(&mut y, 300.0, 548.0, z, -1.0);
    lamp(&mut y, 1180.0, 548.0, z, -1.0);
    if y.p.far {
        return;
    }
    // bollards along the ramp, a bench and what was left on it, and old tyres down the walkway's side for the ferry to lie against
    let (dark, rust, wood) = (y.p.pal.hex(DARK), y.p.pal.hex(RUST), y.p.pal.hex(0x8a6f52));
    y.p.b.mat = MAT_CONCRETE;
    for a in [-420.0, -20.0, 380.0, 780.0, 1180.0] {
        for o in [-249.0, 253.0] {
            if y.p.detail && y.p.pal.rich {
                if y.here(a, o) {
                    let w = y.q.at.at(a, o);
                    y.p.obs.push(Obstacle::circle(KIND_POLE, w.0, w.1, 6.0, z, z + 15.0));
                    let h = y.stand(a, o, z);
                    crate::oldport::bollard(y.p.b, y.p.pal, &h, if (a > 0.0) != mirrored { dark } else { rust });
                }
            } else if y.p.detail {
                y.post(a, o, 6.0, z, z + 15.0, if (a > 0.0) != mirrored { dark } else { rust });
            }
        }
    }
    y.p.b.mat = MAT_WOOD;
    for a in [-60.0, 640.0] {
        y.solid(a - 34.0, a + 34.0, 536.0, 554.0, z - 4.0, z + 34.0);
        if y.p.pal.rich {
            if y.here(a, 545.0) {
                let h = y.stand(a, 545.0, z);
                crate::oldyard::bench(y.p.b, y.p.pal, &h, 34.0, if mirrored { 1 } else { 0 }, a as i32);
            }
            continue;
        }
        y.p.b.mat = MAT_WOOD;
        y.cuboid(a - 34.0, a + 34.0, 536.0, 552.0, z + 14.0, z + 18.0, wood);
        y.cuboid(a - 34.0, a + 34.0, 550.0, 554.0, z + 22.0, z + 34.0, wood);
        for s in [-28.0, 28.0] {
            y.cuboid(a + s - 2.0, a + s + 2.0, 537.0, 551.0, z, z + 14.0, dark);
        }
    }
    if !y.p.detail {
        return;
    }
    let suitcase = y.p.pal.hex(if mirrored { 0x4d6046 } else { 0x7a4636 });
    if y.p.pal.rich {
        for (a, o, up, turn, high, light) in [(-8.0, 543.0, 17.6, 1.5, 17.5, 1.0), (683.0, 542.0, 0.0, 0.2, 14.0, 0.8)] {
            if y.here(a, o) {
                let h = y.stand(a, o, z + up).moved(0.0, 0.0, 0.0, turn);
                crate::oldport::suitcase(y.p.b, y.p.pal, &h, 9.0, 24.0, high, suitcase.scaled(light));
            }
        }
    } else {
        y.cuboid(-22.0, 6.0, 538.0, 548.0, z + 18.5, z + 36.0, suitcase);
        y.cuboid(674.0, 692.0, 532.0, 552.0, z, z + 14.0, suitcase.scaled(0.8));
    }
    y.solid(674.0, 692.0, 532.0, 552.0, z - 4.0, z + 14.0);
    y.p.b.mat = MAT_PLAIN;
    for a in [1360.0, 1560.0, 1760.0] {
        tyre(y.p.b, &y.fr, q.at.at(a, 414.0), ox, oy, a, 414.0, z - 14.0, dark);
    }
}

// A tyre hung flat against an edge that faces -o: a ring of eight.
fn tyre(b: &mut Batch, fr: &Frame, w: (f64, f64), ox: f64, oy: f64, a: f64, o: f64, h: f64, col: Color) {
    if !(w.0 >= ox && w.0 < ox + 1000.0 && w.1 >= oy && w.1 < oy + 1000.0) {
        return;
    }
    let ring = |k: usize, r: f64| {
        let t = (k as f32) * 0.7853982;
        fr.at(o, a + r * (fang::math::cos(t) as f64), h + r * (fang::math::sin(t) as f64))
    };
    let behind = fr.at(o + 20.0, a, h);
    for k in 0..8 {
        quad_pts(b, ring(k, 13.0), ring(k + 1, 13.0), ring(k + 1, 6.0), ring(k, 6.0), behind, col);
    }
}
