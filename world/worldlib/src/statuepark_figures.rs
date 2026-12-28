// statuepark_figures - the figures of the park (statuepark.rs): six pairs of rough concrete beside the long pool, each pair in a pose of its own,
// broken here and there, and in the square's basin a man who grows out of the rock. Forms of our own: nobody's sculpture is copied.

use crate::mats::{MAT_CONCRETE, MAT_ROCK};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::shapes::{boulder, link, Local};
use crate::obstacle::KIND_STAND;
use crate::statuepark::{block, close, face, holds, round_stop, solid, stop, v, BASIN};

const PAIRS_O: f64 = 565.0; // the pairs' row, beside the pool
const PAIRS_A: f64 = 3720.0; // the first of them, and then every so far
const PAIRS_GAP: f64 = 292.0;
const PLINTH: f64 = 40.0;

// The joints of a pose in hundredths of a standing figure's height: (to its left, up, forward). Pelvis, chest, head, left knee and foot,
// right knee and foot, left elbow and hand, right elbow and hand.
const SENTINEL: [[f64; 3]; 11] = [[0.0, 50.0, 0.0], [0.0, 70.0, 1.0], [0.0, 90.0, 2.0], [9.0, 27.0, 1.0], [10.0, 0.0, 0.0], [-9.0, 27.0, 1.0], [-10.0, 0.0, 0.0], [19.0, 57.0, 0.0], [20.0, 42.0, 2.0], [-19.0, 57.0, 5.0], [-14.0, 60.0, 13.0]];
const BEARER: [[f64; 3]; 11] = [[0.0, 49.0, 1.0], [0.0, 68.0, 8.0], [0.0, 87.0, 13.0], [10.0, 29.0, 15.0], [11.0, 0.0, 15.0], [-10.0, 26.0, -7.0], [-11.0, 0.0, -17.0], [19.0, 58.0, 13.0], [5.0, 66.0, 20.0], [-17.0, 84.0, 8.0], [-7.0, 98.0, 13.0]];
const KNEELING: [[f64; 3]; 11] = [[0.0, 30.0, -4.0], [0.0, 50.0, 0.0], [0.0, 69.0, 4.0], [9.0, 30.0, 16.0], [10.0, 0.0, 15.0], [-9.0, 4.0, -1.0], [-9.0, 4.0, -29.0], [17.0, 42.0, 14.0], [9.0, 34.0, 20.0], [-18.0, 37.0, 2.0], [-19.0, 19.0, 7.0]];
const HELPER: [[f64; 3]; 11] = [[0.0, 49.0, 0.0], [0.0, 69.0, 3.0], [-3.0, 88.0, 6.0], [10.0, 27.0, 6.0], [13.0, 0.0, 7.0], [-10.0, 26.0, -4.0], [-13.0, 0.0, -9.0], [20.0, 60.0, 2.0], [23.0, 45.0, 5.0], [-21.0, 66.0, 1.0], [-30.0, 62.0, 4.0]];
const WOUNDED: [[f64; 3]; 11] = [[0.0, 35.0, 0.0], [5.0, 53.0, -1.0], [13.0, 67.0, 3.0], [8.0, 22.0, 15.0], [7.0, 0.0, 6.0], [-10.0, 14.0, 9.0], [-12.0, 3.0, -16.0], [23.0, 63.0, 0.0], [32.0, 60.0, 3.0], [-14.0, 38.0, 4.0], [-15.0, 22.0, 9.0]];
const MOURNER: [[f64; 3]; 11] = [[0.0, 49.0, 0.0], [0.0, 68.0, 3.0], [0.0, 84.0, 10.0], [7.0, 26.0, 2.0], [8.0, 0.0, 1.0], [-7.0, 26.0, 2.0], [-8.0, 0.0, 1.0], [17.0, 55.0, 5.0], [3.0, 61.0, 14.0], [-17.0, 55.0, 5.0], [-3.0, 61.0, 14.0]];
const THROWER: [[f64; 3]; 11] = [[0.0, 48.0, 0.0], [0.0, 68.0, 3.0], [1.0, 87.0, 8.0], [11.0, 30.0, 16.0], [12.0, 0.0, 22.0], [-11.0, 26.0, -8.0], [-13.0, 0.0, -21.0], [19.0, 66.0, 15.0], [13.0, 72.0, 30.0], [-20.0, 82.0, -8.0], [-15.0, 95.0, -17.0]];

// What a figure holds or wears, and what it has lost.
const NONE: u8 = 0;
const RIFLE: u8 = 1; // grounded beside it
const FLAG: u8 = 2;
const COAT: u8 = 3; // a long one, to the ground
const HEADLESS: u8 = 4;
const ARMLESS: u8 = 5; // the left forearm is gone

struct Man {
    a: f64,
    o: f64,
    z: f64,
    fwd: (f64, f64), // where it looks, in the frame
    high: f64,
}

impl Man {
    fn frame(&self, j: [f64; 3]) -> [f64; 3] {
        let k = self.high / 100.0;
        [self.a + (self.fwd.0 * j[2] - self.fwd.1 * j[0]) * k, self.o + (self.fwd.1 * j[2] + self.fwd.0 * j[0]) * k, self.z + j[1] * k]
    }

    fn at(&self, p: &Patch, park: &Park, j: [f64; 3]) -> Vec3 {
        let q = self.frame(j);
        v(p, park, q[0], q[1], q[2])
    }

    // A tapered limb; radii in hundredths of the height too.
    fn limb(&self, p: &mut Patch, park: &Park, from: [f64; 3], to: [f64; 3], r: f64, tip: f64, col: Color) {
        let k = self.high / 100.0;
        let (u, w) = (self.at(p, park, from), self.at(p, park, to));
        link(p.b, u, w, (r * k) as f32, (tip * k) as f32, col);
    }

    fn lump(&self, p: &mut Patch, park: &Park, j: [f64; 3], deep: f64, tall: f64, wide: f64, col: Color) {
        let k = self.high / 100.0;
        let (ux, uy) = (park.at.ux, park.at.uy);
        let (dx, dy) = ((ux * self.fwd.0 - uy * self.fwd.1) as f32, (uy * self.fwd.0 + ux * self.fwd.1) as f32);
        let frame = Local { origin: self.at(p, park, j), front: Vec3::new(dx, 0.0, dy), side: Vec3::new(-dy, 0.0, dx), up: Vec3::new(0.0, 1.0, 0.0) };
        let mid = frame.origin;
        frame.oval(p.b, mid, (deep * k) as f32, (tall * k) as f32, (wide * k) as f32, col);
    }
}

fn mid(u: [f64; 3], w: [f64; 3], t: f64) -> [f64; 3] {
    [u[0] + (w[0] - u[0]) * t, u[1] + (w[1] - u[1]) * t, u[2] + (w[2] - u[2]) * t]
}

fn figure(p: &mut Patch, park: &Park, m: &Man, j: &[[f64; 3]; 11], with: u8) {
    let pal = p.pal;
    let stone = pal.hex(0xbcb6a6);
    let shade = stone; // (the limbs go through each other: two tones would flicker where their faces nearly agree)
    let (hips, chest, head) = (j[0], j[1], j[2]);
    // shots and aircraft end at the body (walkers already at the plinth)
    stop(p, park, KIND_STAND, m.a - 24.0, m.a + 24.0, m.o - 30.0, m.o + 30.0, m.z, m.z + m.high * head[1] / 100.0);
    p.b.mat = MAT_CONCRETE;
    if !p.detail {
        // from afar: legs, a body and a head
        for k in [3usize, 5] {
            m.limb(p, park, j[k + 1], hips, 6.0, 9.0, shade);
        }
        m.limb(p, park, hips, chest, 11.0, 14.0, stone);
        if with != HEADLESS {
            m.limb(p, park, chest, head, 8.0, 6.0, stone);
        }
        return;
    }
    for (side, k) in [(1.0, 3usize), (-1.0, 5)] {
        let (knee, foot) = (j[k], j[k + 1]);
        let hip = [hips[0] + 7.0 * side, hips[1], hips[2]];
        m.limb(p, park, hip, knee, 8.0, 5.8, shade);
        m.limb(p, park, knee, [foot[0], foot[1] + 4.0, foot[2]], 5.6, 4.2, shade);
        m.lump(p, park, [foot[0], foot[1] + 2.5, foot[2] + 3.0], 9.0, 3.6, 5.2, shade);
    }
    m.limb(p, park, hips, mid(hips, chest, 0.55), 10.5, 9.0, stone);
    m.limb(p, park, mid(hips, chest, 0.45), chest, 9.0, 13.0, stone);
    m.lump(p, park, [chest[0], chest[1] + 3.0, chest[2]], 9.0, 8.0, 16.0, stone);
    if with == COAT {
        m.limb(p, park, [hips[0], 1.0, hips[2] - 1.0], mid(hips, chest, 0.3), 19.0, 10.0, stone);
    } else {
        // the skirt of the coat
        m.limb(p, park, [hips[0], hips[1] - 13.0, hips[2]], [hips[0], hips[1] + 6.0, hips[2]], 14.0, 9.5, shade);
    }
    for (side, k) in [(1.0, 7usize), (-1.0, 9)] {
        let shoulder = [chest[0] + 13.5 * side, chest[1] + 5.0, chest[2]];
        m.limb(p, park, shoulder, j[k], 5.8, 4.4, stone);
        if with == ARMLESS && side > 0.0 {
            continue;
        }
        m.limb(p, park, j[k], j[k + 1], 4.4, 3.2, stone);
        m.lump(p, park, j[k + 1], 3.6, 3.6, 3.4, stone);
    }
    if with == HEADLESS {
        m.limb(p, park, chest, mid(chest, head, 0.55), 5.0, 4.6, shade);
    } else {
        m.limb(p, park, mid(chest, head, 0.25), head, 4.2, 4.0, stone);
        m.lump(p, park, head, 7.6, 8.6, 7.0, stone);
        // the helmet, or a shawl over a mourner's head
        m.lump(p, park, [head[0], head[1] + 5.0, head[2] - 0.6], 9.6, 5.4, 9.0, shade);
        m.limb(p, park, [head[0], head[1] + 1.0, head[2] + 7.0], [head[0], head[1] - 4.5, head[2] + 7.6], 1.6, 1.2, shade);
    }
    let dark = pal.hex(0x8d877a);
    if with == RIFLE || with == HEADLESS {
        let hand = j[10];
        m.limb(p, park, [hand[0], 1.0, hand[2] + 1.0], [hand[0], 24.0, hand[2]], 3.0, 2.4, dark);
        m.limb(p, park, [hand[0], 24.0, hand[2]], [hand[0], hand[1] + 26.0, hand[2] - 1.0], 1.8, 1.2, dark);
    } else if with == FLAG {
        let top = [-11.0, 128.0, 9.0];
        m.limb(p, park, [2.0, 40.0, 25.0], top, 1.8, 1.4, dark);
        // the cloth, streaming back in two folds
        let c = [mid([2.0, 40.0, 25.0], top, 0.72), top, [-14.0, 118.0, -22.0], [-6.0, 92.0, -14.0]];
        let d = [c[3], c[2], [-9.0, 104.0, -52.0], [-4.0, 82.0, -40.0]];
        for (quad, col, out) in [(c, stone, 0.0), (d, shade, 2.0)] {
            let q = [m.frame([quad[0][0], quad[0][1], quad[0][2]]), m.frame(quad[1]), m.frame([quad[2][0] - out, quad[2][1], quad[2][2]]), m.frame(quad[3])];
            for s in [-1.0, 1.0] {
                let q = [[q[0][0] + s, q[0][1], q[0][2]], [q[1][0] + s, q[1][1], q[1][2]], [q[2][0] + s, q[2][1], q[2][2]], [q[3][0] + s, q[3][1], q[3][2]]];
                face(p, park, q, [q[0][0] - s * 40.0, q[0][1], q[0][2]], col);
            }
        }
    }
}

// The six pairs, on their plinths, looking at the pool.
fn pairs(p: &mut Patch, park: &Park) {
    let pal = p.pal;
    let z = park.terraces[1].z;
    let base = pal.hex(0x8e8679);
    let cap = pal.hex(0xa9a193);
    for k in 0..6 {
        let a = PAIRS_A + PAIRS_GAP * (k as f64);
        if !holds(p, park, a, PAIRS_O) {
            continue;
        }
        p.b.mat = MAT_ROCK;
        for s in [-1.0, 1.0] {
            solid(p, park, a + s * 55.0 - 52.0, a + s * 55.0 + 52.0, PAIRS_O - 62.0, PAIRS_O + 62.0, z - 5.0, z + PLINTH - 6.0, base);
            block(p, park, a + s * 55.0 - 54.0, a + s * 55.0 + 54.0, PAIRS_O - 66.0, PAIRS_O + 66.0, z + PLINTH - 6.0, z + PLINTH, cap);
        }
        let man = |along: f64, out: f64, high: f64, turn: f64| {
            let n = (1.0 + turn * turn).sqrt();
            Man { a: a + along, o: PAIRS_O + out, z: z + PLINTH, fwd: (turn / n, -1.0 / n), high: high }
        };
        // the two of each pair: what they do, and how tall
        if k == 0 {
            figure(p, park, &man(-58.0, 0.0, 225.0, 0.25), &BEARER, FLAG);
            figure(p, park, &man(62.0, -10.0, 220.0, -0.2), &KNEELING, RIFLE);
        } else if k == 1 {
            figure(p, park, &man(-42.0, 8.0, 222.0, 0.0), &HELPER, NONE);
            figure(p, park, &man(30.0, -6.0, 222.0, 0.1), &WOUNDED, NONE);
        } else if k == 2 {
            figure(p, park, &man(-55.0, 0.0, 228.0, -0.5), &THROWER, ARMLESS);
            figure(p, park, &man(62.0, 14.0, 210.0, 0.35), &KNEELING, NONE);
            // the forearm that fell lies at its feet
            p.b.mat = MAT_CONCRETE;
            let m = man(-10.0, -34.0, 228.0, 1.6);
            m.limb(p, park, [0.0, 2.0, -6.0], [1.0, 2.0, 9.0], 2.6, 2.0, pal.hex(0xbcb6a6));
        } else if k == 3 {
            figure(p, park, &man(-55.0, 0.0, 232.0, 0.15), &MOURNER, COAT);
            figure(p, park, &man(58.0, 6.0, 238.0, -0.15), &SENTINEL, RIFLE);
        } else if k == 4 {
            figure(p, park, &man(-55.0, -4.0, 236.0, 0.0), &SENTINEL, HEADLESS);
            figure(p, park, &man(52.0, 4.0, 215.0, -0.4), &BEARER, NONE);
            // its head, fallen
            p.b.mat = MAT_CONCRETE;
            let m = man(-70.0, -44.0, 236.0, 0.8);
            m.lump(p, park, [0.0, 5.0, 0.0], 8.6, 7.6, 7.0, pal.hex(0xa19b8c));
        } else {
            figure(p, park, &man(-52.0, -6.0, 214.0, 0.3), &MOURNER, COAT);
            figure(p, park, &man(55.0, 6.0, 230.0, -0.25), &KNEELING, RIFLE);
        }
    }
}

// The man of the square: the rock of the basin goes up into a chest, shoulders and a head, one arm holds a rifle's barrel, one the rock.
fn rising(p: &mut Patch, park: &Park) {
    let a = BASIN[0];
    if !holds(p, park, a, 0.0) {
        return;
    }
    let pal = p.pal;
    let rock = pal.hex(0x8b8376);
    let z = park.terraces[2].z;
    let (x, y) = park.at.at(a, 0.0);
    let (lx, ly) = (x - p.ox(), y - p.oy());
    p.b.mat = MAT_ROCK;
    boulder(p.b, lx, ly, z + 30.0, 74.0, 78.0, 74.0, 911, rock.scaled(0.86));
    boulder(p.b, lx + 8.0, ly - 6.0, z + 90.0, 56.0, 66.0, 56.0, 415, rock);
    // The sentry rises out of the rock, looking down the steps. Only the
    // upper body shows. The rifle stands in the crook of his right hand.
    let guard = crate::statues::Cast {
        pose: crate::statues::GUARD, origin: v(p,park,a,0.0,z+2.0),
        front: Vec3::new(park.at.ux as f32,0.0,park.at.uy as f32), scale: 0.0168,
        base: pal.hex(0xbeb7a7), shadow: pal.hex(0x595447),
    };
    if p.detail {
        guard.draw(p.b);
    } else {
        // from afar: a body, a neck and a head, and the arms bent as the casting's are (statues.rs)
        let (coat, skin) = (guard.base.mix(guard.shadow, 0.26), guard.base);
        let mut limb = |from: [f32; 3], to: [f32; 3], r: f32, tip: f32, col: Color| {
            link(p.b, guard.at(Vec3::new(from[0], from[1], from[2])), guard.at(Vec3::new(to[0], to[1], to[2])), r, tip, col);
        };
        limb([0.0, 78.0, 0.0], [-1.0, 139.0, -3.0], 27.0, 31.0, coat);
        limb([0.0, 137.0, -2.0], [0.0, 152.0, 4.0], 11.0, 12.0, skin);
        limb([0.0, 149.0, 4.0], [0.0, 171.0, 4.0], 17.0, 14.0, guard.base.mix(guard.shadow, 0.3));
        for (elbow, hand) in [([-40.0, 110.0, 10.0], [-28.0, 119.0, 30.0]), ([36.0, 106.0, 1.0], [31.0, 79.0, 9.0])] {
            let shoulder = [if elbow[0] < 0.0 { -19.0 } else { 18.0 }, 133.0, -4.0];
            limb(shoulder, elbow, 13.0, 10.0, coat);
            limb(elbow, hand, 10.0, 7.0, coat);
        }
    }
    // Sink the stock and the lower edge of the jacket into the broken stone.
    boulder(p.b, lx, ly, z + 127.0, 51.0, 31.0, 49.0, 749, rock);
    let rifle = |h: f32| guard.at(Vec3::new(-27.0,h,34.0+(h-119.0)*0.13));
    let metal = pal.hex(0x756f63);
    link(p.b,rifle(30.0),rifle(92.0),10.0,6.0,metal);
    link(p.b,rifle(90.0),rifle(113.0),7.0,5.0,metal);
    link(p.b,rifle(112.0),rifle(144.0),4.0,3.6,metal);
    link(p.b,rifle(144.0),rifle(174.0),2.8,2.6,metal);
    link(p.b,rifle(168.0),rifle(171.0),4.1,4.1,rock);
    round_stop(p, park, a, 0.0, 84.0, z - 5.0, z + 290.0);
}

pub fn add(p: &mut Patch, park: &Park) {
    if close(p, park, PAIRS_A + PAIRS_GAP * 2.5, PAIRS_O, 900.0) {
        pairs(p, park);
    }
    if close(p, park, BASIN[0], 0.0, 300.0) {
        rising(p, park);
    }
}
