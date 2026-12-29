// port - what stands at the port (worldgen::places::Quay, PORT) besides its floors (deck.rs) and its houses (wharf.rs): the harbour street, the
// lamps along it, the quay's edge and what lies about. The crane is port_crane.rs's, the containers, crates and boats port_cargo.rs's.
//
// The harbour was left in one night: a load still hangs, a lift truck stands where its driver stepped down, suitcases wait by the pier.
// Everything here is in the port's own frame: `a` out to sea, `o` to the left of that (places::Spot).

use fang::batch::{GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_ASPHALT, MAT_CONCRETE, MAT_PAINT, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::places::{Quay, Spot};

use crate::deck::LIFT;
use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::shapes::pt;
use crate::solids::Here;
use crate::town::{clip_chunk, road_poly, Frame};

const STREET: f64 = 130.0; // half the harbour street
const PAVED: f64 = 5.6; // the street's lift over the yard: not in one plane with the road that comes in (town.rs, 5)
const APRON: f64 = 3.0;

// The port as its makers draw on it: the chunk's share, and the frame. In `fr` a house's "across" is `o` and its "forward" is `a`.
pub(crate) struct Kit<'a, 'b> {
    pub p: &'a mut Patch<'b>,
    pub at: Spot,
    pub(crate) fr: Frame,
}

impl Kit<'_, '_> {
    // The level of the yard, and of the floors of the quay before it.
    pub fn ground(&self, a: f64) -> f64 {
        if a > -700.0 {
            self.at.z + LIFT
        } else {
            self.at.z
        }
    }

    // Does this chunk have the thing whose middle is at (a, o)?
    pub fn has(&self, a: f64, o: f64) -> bool {
        let (x, y) = self.at.at(a, o);
        self.p.holds(x, y)
    }

    // A box of the frame, heights in the world's.
    pub fn cuboid(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, col: Color) {
        self.fr.cuboid(self.p.b, o0, o1, a0, a1, h0, h1, col);
    }

    // The same, if the chunk has its middle.
    pub fn thing(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, col: Color) {
        if self.has((a0 + a1) * 0.5, (o0 + o1) * 0.5) {
            self.cuboid(a0, a1, o0, o1, h0, h1, col);
        }
    }

    pub fn v(&self, a: f64, o: f64, h: f64) -> Vec3 {
        self.fr.at(o, a, h)
    }

    // The frame of a thing of oldport.rs or oldyard.rs that stands at (a, o), its u along `a` and its w along `o`.
    pub fn here(&self, a: f64, o: f64, h: f64) -> Here {
        let origin = self.v(a, o, h);
        Here { origin: origin, u: self.v(a + 1.0, o, h) - origin, w: self.v(a, o + 1.0, h) - origin, up: Vec3::new(0.0, 0.01, 0.0) }
    }

    pub fn mat(&mut self, m: u8) {
        self.p.b.mat = m;
        self.p.b.grain = GRAIN_NONE;
    }

    // In the richer look `rich`, weathered from a foot at height `foot` (rooms.glsl, rm_outside); else `plain`.
    pub fn worn(&mut self, plain: u8, rich: u8, foot: f64) {
        self.mat(plain);
        if self.p.pal.rich {
            self.p.b.mat = rich;
            self.p.b.grain = crate::roompaint::foot_byte(foot);
        }
    }

    // A colour of the plain look, and what has become of it in the richer one.
    pub fn hue(&self, plain: u32, rich: u32) -> Color {
        self.p.pal.hex(if self.p.pal.rich { rich } else { plain })
    }

    // What stops people and cars there, from h0 to h1. `over`: only overhead, one goes under it.
    pub fn block(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, over: bool) {
        if !self.has((a0 + a1) * 0.5, (o0 + o1) * 0.5) {
            return;
        }
        let mut s = Obstacle::new(KIND_STAND);
        let (x, y) = self.at.at((a0 + a1) * 0.5, (o0 + o1) * 0.5);
        s.x = x;
        s.y = y;
        s.ux = self.at.ux;
        s.uy = self.at.uy;
        s.hu = (a1 - a0) * 0.5;
        s.hv = (o1 - o0) * 0.5;
        s.z0 = h0;
        s.top = h1;
        s.rooftop = over;
        self.p.obs.push(s);
    }

    // A box that is drawn and stops.
    pub fn solid(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, col: Color) {
        self.thing(a0, a1, o0, o1, h0, h1, col);
        self.block(a0, a1, o0, o1, h0, h1, false);
    }

    // A round bar from one point of the frame to another, (a, o, h), r thick at its ends.
    pub fn bar(&mut self, p: [f64; 3], q: [f64; 3], r: f64, col: Color) {
        let (u, w) = (self.v(p[0], p[1], p[2]), self.v(q[0], q[1], q[2]));
        crate::shapes::link(self.p.b, u, w, r as f32, r as f32, col);
    }

    // Letters on an upright face that looks along (fa, fo), their middle at (a, o, h).
    pub fn text(&mut self, a: f64, o: f64, h: f64, fa: f64, fo: f64, ids: &[u8], high: f64, col: Color) {
        let n = Vec3::new((self.at.ux * fa - self.at.uy * fo) as f32, 0.0, (self.at.uy * fa + self.at.ux * fo) as f32);
        let right = Vec3::new(n.z, 0.0, -n.x);
        let origin = self.v(a, o, h);
        crate::cyrillic::add_text(self.p.b, origin, right, Vec3::new(0.0, 1.0, 0.0), n, ids, 1000.0, high as f32 * 0.01, high as f32 * 0.0007, col);
    }

    // A flat patch of the yard's paving, cut to the chunk; `lift` above the ground.
    pub fn paving(&mut self, a0: f64, a1: f64, o0: f64, o1: f64, lift: f64, col: Color) {
        let (ox, oy) = (self.p.ox(), self.p.oy());
        let at = self.at;
        let c = |a: f64, o: f64| {
            let p = at.at(a, o);
            (p.0 - ox, p.1 - oy)
        };
        let poly = [c(a0, o0), c(a1, o0), c(a1, o1), c(a0, o1)];
        match self.p.hn {
            Some(hn) => road_poly(self.p.b, hn, self.p.lifts, &poly, lift, col, true),
            None => {
                let q = clip_chunk(&poly);
                let h = at.z + lift;
                for t in 1..q.len().max(2) - 1 {
                    let (u, v, w) = (q[0], q[t], q[t + 1]);
                    crate::shapes::tri_pts(self.p.b, pt(u.0, h, u.1), pt(v.0, h, v.1), pt(w.0, h, w.1), pt(u.0, h - 500.0, u.1), col);
                }
            }
        }
    }
}

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 5000.0) {
        return;
    }
    let (ox, oy) = (p.ox(), p.oy());
    let fr = Frame { x: q.at.x - ox, y: q.at.y - oy, fx: q.at.ux, fy: q.at.uy };
    let mut k = Kit { p: p, at: q.at, fr: fr };
    street(&mut k);
    edges(&mut k);
    crate::port_crane::add(&mut k);
    crate::port_cargo::add(&mut k);
    if !k.p.far {
        lamps(&mut k);
        left(&mut k);
    }
    k.mat(MAT_PLAIN);
}

// The street from where the road ends to the quay, the yard's concrete beside it and the crane's rails in the quay.
fn street(k: &mut Kit) {
    let asphalt = k.p.pal.hex(0x5f5d59);
    let concrete = k.p.pal.hex(0x8f8d86);
    let kerb = k.p.pal.kerb;
    k.mat(MAT_ASPHALT);
    k.paving(-1540.0, -700.0, -STREET, STREET, PAVED, asphalt);
    k.mat(MAT_CONCRETE);
    for side in [-1.0, 1.0] {
        let (o0, o1): (f64, f64) = (side * (STREET + 8.0), side * if side > 0.0 { 320.0 } else { 580.0 });
        k.paving(-1540.0, -704.0, o0.min(o1), o0.max(o1), APRON, concrete);
    }
    k.paving(-726.0, -704.0, -1390.0, -590.0, APRON + 0.8, concrete);
    let detail = k.p.detail;
    if detail {
        // the kerbs, in lengths a chunk can take
        for n in 0..10 {
            let a = -1530.0 + (n as f64) * 80.0;
            for o in [-STREET - 4.0, STREET + 4.0] {
                let z = k.at.z;
                k.thing(a, a + 78.0, o - 4.0, o + 4.0, z, z + 9.0, kerb);
            }
        }
        // the white line, worn to pieces
        let paint = k.p.pal.hex(0xc9c4ae);
        k.mat(MAT_PAINT);
        for n in 0..9 {
            let a = -1500.0 + (n as f64) * 90.0;
            let z = k.at.z + PAVED;
            if n % 4 != 3 {
                k.thing(a, a + 46.0, -3.0, 3.0, z, z + 0.6, paint);
            }
        }
    }
    // the rails the crane runs on, along the quay
    let steel = k.p.pal.hex(0x5a4a40);
    k.mat(MAT_PLAIN);
    if !k.p.far {
        for a in [80.0, 420.0] {
            for n in 0..17 {
                let o = -1700.0 + (n as f64) * 200.0;
                let z = k.at.z + LIFT;
                k.thing(a - 6.0, a + 6.0, o, o + 199.0, z - 1.0, z + 1.4, steel);
            }
        }
    }
}

// Along the water: bollards, the tyres that fenders were made of, ladders down and the yellow line before the edge.
fn edges(k: &mut Kit) {
    if k.p.far {
        return;
    }
    let iron = k.p.pal.hex(0x34302e);
    let rubber = k.p.pal.hex(0x1f1d1c);
    let z = k.at.z + LIFT;
    let detail = k.p.detail;
    // the quay's face to the sea, and the pier's end and sides
    for n in 0..13 {
        let o = -1750.0 + (n as f64) * 300.0;
        if o > 1400.0 && o < 1850.0 {
            continue; // where the pier goes out
        }
        bollard(k, 862.0, o, iron);
        if detail && n % 2 == 0 {
            tyre(k, 902.0, 908.0, o + 110.0, o + 150.0, z - 24.0, rubber);
        }
    }
    for n in 0..8 {
        let a = 1150.0 + (n as f64) * 320.0;
        bollard(k, a, 1470.0, iron);
        bollard(k, a + 150.0, 1780.0, iron);
        if detail && n % 2 == 1 {
            tyre(k, a, a + 40.0, 1801.0, 1807.0, z - 30.0, rubber);
        }
    }
    for n in 0..9 {
        let a = 200.0 + (n as f64) * 380.0;
        bollard(k, a, -2215.0, iron);
    }
    if detail {
        let yellow = k.p.pal.hex(0xb99b3a);
        k.mat(MAT_PAINT);
        for n in 0..19 {
            let o = -1880.0 + (n as f64) * 200.0;
            k.thing(836.0, 846.0, o, o + 150.0, z, z + 0.6, yellow);
        }
        // ladders down to the water
        k.mat(MAT_PLAIN);
        for o in [-1200.0, 200.0, 1100.0] {
            for side in [-12.0, 12.0] {
                k.thing(901.0, 905.0, o + side - 2.0, o + side + 2.0, z - 90.0, z + 16.0, iron);
            }
            for r in 0..6 {
                let h = z - 76.0 + (r as f64) * 15.0;
                k.thing(901.0, 904.0, o - 12.0, o + 12.0, h, h + 3.0, iron);
            }
        }
    }
}

fn bollard(k: &mut Kit, a: f64, o: f64, col: Color) {
    let z = k.at.z + LIFT;
    k.block(a - 10.0, a + 10.0, o - 10.0, o + 10.0, z, z + 23.0, false);
    if k.p.pal.rich {
        if k.has(a, o) {
            let h = k.here(a, o, z);
            crate::oldport::mooring(k.p.b, k.p.pal, &h, col.mix(Color::rgb(112, 72, 52), 0.25), k.p.detail);
        }
        return;
    }
    k.mat(MAT_PLAIN);
    k.thing(a - 7.0, a + 7.0, o - 7.0, o + 7.0, z, z + 17.0, col);
    k.thing(a - 10.0, a + 10.0, o - 10.0, o + 10.0, z + 17.0, z + 23.0, col);
}

fn tyre(k: &mut Kit, a0: f64, a1: f64, o0: f64, o1: f64, h: f64, col: Color) {
    k.mat(MAT_PLAIN);
    k.thing(a0, a1, o0, o1, h - 12.0, h + 20.0, col);
}

// Lamp posts along the street and the quay. None of them lights.
fn lamps(k: &mut Kit) {
    let iron = k.p.pal.hex(0x55595a);
    let glass = k.p.pal.hex(0x9aa3a0);
    let posts: [[f64; 2]; 8] = [[-1400.0, -170.0], [-1400.0, 170.0], [-1020.0, -170.0], [-1020.0, 170.0], [-560.0, -250.0], [-560.0, 300.0], [700.0, -700.0], [700.0, 500.0]];
    for n in 0..8 {
        let (a, o) = (posts[n][0], posts[n][1]);
        let z = k.ground(a);
        let arm: f64 = if o < 0.0 { 34.0 } else { -34.0 };
        k.mat(MAT_PLAIN);
        if k.p.pal.rich && !k.p.far {
            k.block(a - 4.0, a + 4.0, o - 4.0, o + 4.0, z, z + 180.0, false);
            if k.has(a, o) {
                let h = k.here(a, o, z).moved(0.0, 0.0, 0.0, if arm > 0.0 { 1.5707963 } else { -1.5707963 });
                crate::oldyard::lamp(k.p.b, k.p.pal, &h, 180.0, 34.0, false);
            }
            continue;
        }
        k.solid(a - 4.0, a + 4.0, o - 4.0, o + 4.0, z, z + 180.0, iron);
        k.thing(a - 2.5, a + 2.5, o.min(o + arm), o.max(o + arm), z + 176.0, z + 181.0, iron);
        k.thing(a - 7.0, a + 7.0, o + arm - 9.0, o + arm + 9.0, z + 170.0, z + 177.0, glass);
    }
}

// What was dropped by those who left: suitcases where they waited for a boat, a spilled box of fish, a hand cart.
fn left(k: &mut Kit) {
    if !k.p.detail {
        return;
    }
    let z = k.at.z + LIFT;
    let cases: [u32; 4] = [0x7a4a2c, 0x35465a, 0x8b2f2a, 0x5b5a3e];
    k.mat(MAT_PLAIN);
    for n in 0..6 {
        let (a, o) = (810.0 - (n as f64 * 37.0) % 90.0, 1350.0 - (n as f64) * 34.0);
        let col = k.p.pal.hex(cases[n % 4]);
        let high = 14.0 + (n % 3) as f64 * 5.0;
        if k.p.pal.rich {
            if k.has(a, o) {
                let h = k.here(a, o, z).moved(0.0, 0.0, 0.0, 0.25 * ((n * 5 % 7) as f64 - 3.0));
                crate::oldport::suitcase(k.p.b, k.p.pal, &h, 8.0 + (n % 3) as f64, 24.0, high, col.mix(Color::rgb(104, 96, 82), 0.58));
            }
            continue;
        }
        k.thing(a - 6.0, a + 6.0, o - 13.0, o + 13.0, z, z + high, col);
        k.thing(a - 2.0, a + 2.0, o - 5.0, o + 5.0, z + high, z + high + 4.0, col.scaled(0.5));
    }
    // a hand cart, one wheel gone, with its load beside it
    let wood = k.p.pal.hex(0x7b6448);
    let iron = k.p.pal.hex(0x2e2c2b);
    if k.p.pal.rich {
        k.block(-330.0, -270.0, 220.0, 320.0, z + 14.0, z + 30.0, false);
        if k.has(-300.0, 270.0) {
            let h = k.here(-300.0, 262.0, z).moved(0.0, 0.0, 0.0, 1.5707963);
            crate::oldport::hand_cart(k.p.b, k.p.pal, &h);
        }
        for n in 0..9 {
            let f = n as f64;
            let (a, o) = (-240.0 + (f * 53.0) % 80.0, 350.0 + (f * 29.0) % 90.0);
            if k.has(a, o) {
                let h = k.here(a, o, z + 0.3).moved(0.0, 0.0, 0.0, f * 1.9);
                crate::oldport::fish(k.p.b, &h, k.p.pal.hex(0x7c8486));
            }
        }
        return;
    }
    k.mat(MAT_WOOD);
    k.solid(-330.0, -270.0, 220.0, 320.0, z + 14.0, z + 30.0, wood);
    k.thing(-336.0, -328.0, 250.0, 290.0, z, z + 28.0, iron);
    k.thing(-270.0, -215.0, 230.0, 234.0, z + 20.0, z + 24.0, wood);
    k.thing(-270.0, -215.0, 306.0, 310.0, z + 20.0, z + 24.0, wood);
    for n in 0..9 {
        let f = n as f64;
        let (a, o) = (-240.0 + (f * 53.0) % 80.0, 350.0 + (f * 29.0) % 90.0);
        let col = k.p.pal.hex(0x8d9aa0);
        k.mat(MAT_PLAIN);
        k.thing(a, a + 14.0, o, o + 5.0, z, z + 3.0, col);
    }
}
