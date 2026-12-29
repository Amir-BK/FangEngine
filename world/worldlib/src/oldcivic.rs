// oldcivic - the outside of the state's buildings as the richer look draws them (docs/design/bleak.md, "Public buildings"): the police, the school, the
// fire station, the power stations, the laboratory, the prison and the lookout. Rendered boxes on a concrete frame, with one faded colour each, over the
// door, by which one tells them apart from the road. Only the picture: walls, openings, roofs and what stands on them for the rules are civic.rs's.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_PLASTER, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::civic::{FIRE, POLICE, POWER, SCHOOL};
use worldgen::outposts::{LAB, NUCLEAR, PRISON, WATCH};

use crate::civic::{letters, word_of, word_width};
use crate::gfx::Pal;
use crate::roompaint::{self, chance, foot_byte};
use crate::shapes::{disc, link, quad_pts, tri_pts};
use crate::town::{weathered, Frame, HouseSpec};
use crate::walls::{cement, Walls};

const BAY: f64 = 55.0; // half the width of the bay over the door
const CANOPY: [f64; 2] = [95.0, 102.0];

// What is left of a building's own colour.
fn accent(pal: &Pal, civic: u8) -> Color {
    pal.hex(match civic {
        POLICE => 0x5f6d7c,
        SCHOOL => 0x6f8580,
        FIRE => 0x86574a,
        POWER => 0x7f6656,
        NUCLEAR => 0x8a7565,
        LAB => 0x6e7f80,
        _ => 0x77756a,
    })
}

fn iron(pal: &Pal) -> Color {
    pal.hex(0x4e453d)
}

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let was = b.grain;
    b.grain = GRAIN_NONE;
    if s.civic == WATCH {
        lookout(b, fr, pal, s, near);
    } else {
        house(b, fr, pal, s, near);
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
}

// Roof slab, frame, plinth and the bay over the door, then what each kind has.
fn house(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let w = Walls::of(fr, s);
    let (a, f, z, roof) = (s.shift, s.front_b, s.base, s.top());
    let grey = cement(pal);
    let paint = accent(pal, s.civic);
    let tin = roompaint::tin(pal);
    let byte = weathered(pal, s, roof + 20.0);
    // the slab of the roof, felt on it and tin round its edge
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, w.a[0] - 7.0, w.a[1] + 7.0, w.f[0] - 7.0, w.f[1] + 7.0, roof, roof + 6.0, pal.hex(0x68665e));
    b.mat = MAT_PLAIN;
    let edge = Walls { fr: fr, a: [w.a[0] - 7.0, w.a[1] + 7.0], f: [w.f[0] - 7.0, w.f[1] + 7.0] };
    for side in 0..4 {
        let e = if side < 2 { edge.a } else { edge.f };
        edge.rib(b, side, [e[0] - 0.8, e[1] + 0.8], [roof + 2.2, roof + 6.6], 0.8, [false, false, true, false], tin);
    }
    let cell = s.w / 24.0;
    let strip = grey.mix(crate::civic::wall_colour(pal, s), 0.35);
    let industry = s.civic == POWER || s.civic == NUCLEAR || s.civic == LAB || s.civic == PRISON;
    for side in 0..4 {
        let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
        // the plinth in oil paint, which keeps the damp behind it
        b.mat = MAT_CONCRETE;
        b.grain = foot_byte(z - 14.0);
        let dado = paint.mix(pal.hex(0x8b8676), 0.45);
        let parts = if side < 2 { [[lo - 1.6, a - 28.0], [a + 28.0, hi + 1.6]] } else { [[lo - 1.6, (lo + hi) * 0.5], [(lo + hi) * 0.5, hi + 1.6]] };
        for u in parts {
            w.rib(b, side, u, [z + 18.0, z + 38.0], 1.6, [u[0] > lo, u[1] < hi, false, true], dado);
        }
        // the frame: its corners, on the industry's a pier between the windows, a course at the floor and a cornice
        b.grain = byte;
        let head = [z + 38.0, roof - 8.0];
        w.rib(b, side, [lo - 3.0, lo + 13.0], head, 3.0, [false, true, false, false], strip);
        w.rib(b, side, [hi - 13.0, hi + 3.0], head, 3.0, [true, false, false, false], strip);
        if side < 2 && industry {
            for at in [3.075, 5.925] {
                for u in [lo + at * cell, hi - at * cell] {
                    w.rib(b, side, [u - 6.0, u + 6.0], head, 2.4, [true, true, false, false], strip);
                }
            }
        }
        for k in 1..s.storeys {
            let c = s.level(k) + 14.0;
            for u in if side == 0 { [[lo + 13.0, a - BAY], [a + BAY, hi - 13.0]] } else { [[lo + 13.0, (lo + hi) * 0.5], [(lo + hi) * 0.5, hi - 13.0]] } {
                w.rib(b, side, u, [c, c + 9.0], 1.7, [false, false, true, true], strip);
            }
        }
        w.rib(b, side, [lo - 4.0, hi + 4.0], [roof - 8.0, roof - 0.2], 4.0, [false, false, true, false], strip);
        // rain pipes at two corners
        if side < 2 && near {
            b.grain = GRAIN_NONE;
            b.mat = MAT_PLAIN;
            let u = if side == 0 { lo + 5.0 } else { hi - 5.0 };
            let foot = if chance(s, 0, 0.0, 7461 + side as i32) < 0.4 { z + 46.0 } else { z + 9.0 }; // (the end of one has gone)
            w.rib(b, side, [u - 1.8, u + 1.8], [foot, roof - 8.0], 5.6, [true, true, true, false], tin);
        }
    }
    // the bay: a panel of the building's colour in a frame of concrete
    b.mat = MAT_CONCRETE;
    b.grain = GRAIN_NONE;
    let crest = roof + 14.0;
    if s.storeys > 1 {
        fr.cuboid(b, a - BAY, a + BAY, f - 1.0, f + 8.0, z + CANOPY[1], crest, strip);
        b.mat = MAT_PLASTER;
        b.grain = byte;
        w.flat(b, 0, [a - BAY + 6.0, a + BAY - 6.0], [z + 108.0, crest - 5.0], 8.5, paint);
    }
    // the slab over the door, hung from two rods
    b.grain = GRAIN_NONE;
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a - 62.0, a + 62.0, f - 1.0, f + 52.0, z + CANOPY[0], z + CANOPY[1], grey);
    if near {
        b.mat = MAT_PLAIN;
        for u in [-59.5, 59.5] {
            link(b, fr.at(a + u, f + 46.0, z + CANOPY[1] - 1.0), fr.at(a + u, f + 1.0, z + 140.0), 1.1, 1.1, iron(pal));
        }
        name(b, fr, pal, s, paint);
        beside_the_door(b, pal, &w, s);
    }
    if s.civic == FIRE {
        fire(b, fr, pal, s, &w, near);
    } else if s.civic == POWER {
        power(b, fr, pal, s, near);
    } else if s.civic == POLICE || s.civic == LAB {
        mast(b, fr, pal, s);
    } else if s.civic == SCHOOL {
        school(b, fr, pal, s);
    }
    if s.civic == POWER {
        bolt(b, fr, pal, s);
    } else if s.civic == NUCLEAR && near {
        atom(b, fr, pal, s);
    } else if s.civic == POLICE {
        star(b, fr, pal, s);
    }
    if near && (s.civic == POLICE || s.civic == PRISON) {
        bars(b, pal, s, &w);
    }
}

// Its name in letters of sheet iron on a rail over the slab. One or two have come off and left their shape on the board.
fn name(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, paint: Color) {
    let word = word_of(s.civic);
    let step = 3.8;
    let wide = word_width(&word) as f64 * step * 0.5;
    let (a, f, z) = (s.shift, s.front_b + 14.0, s.base + 103.0);
    let board = paint.scaled(0.62);
    b.mat = MAT_ENAMEL;
    fr.cuboid(b, a - wide - 5.0, a + wide + 5.0, f - 1.6, f, z + 1.0, z + 27.0, board);
    b.mat = MAT_PLAIN;
    for u in [-wide, wide] {
        fr.cuboid(b, a + u - 1.0, a + u + 1.0, f - 4.0, f - 1.6, z - 1.5, z + 24.0, iron(pal));
    }
    let off = (chance(s, 0, 0.0, 7463) * word.len() as f64) as usize;
    let mut left = a + wide;
    for j in 0..word.len() {
        let one = [word[j]];
        let half = word_width(&one) as f64 * step * 0.5;
        // (a word of three letters keeps them all)
        let gone = word.len() > 4 && j == off && crate::upkeep::left(pal);
        let col = if gone { board.mix(pal.hex(0x6d4a38), 0.55) } else { pal.hex(0xb7b09b).scaled(0.90 + 0.10 * chance(s, 0, j as f64, 7464) as f32) };
        letters(b, fr, &one, left - half, f, z, step, 1.0, col);
        left -= half * 2.0 + step;
    }
}

// A board with what was last put up and a box for the meters.
fn beside_the_door(b: &mut Batch, pal: &Pal, w: &Walls, s: &HouseSpec) {
    let (a, z) = (s.shift, s.base);
    b.mat = MAT_WOOD;
    w.block(b, 0, [a + 31.0, a + 62.0], [0.0, 1.5], [z + 45.0, z + 67.0], pal.hex(0x685a48));
    b.mat = MAT_PLAIN;
    for n in 0..4 {
        let t = chance(s, 0, n as f64, 7465);
        if t < 0.25 {
            continue;
        }
        let u = a + 33.0 + 7.2 * n as f64;
        let y = z + 47.0 + 4.0 * t;
        w.flat(b, 0, [u, u + 5.8], [y, y + 8.0 + 6.0 * t], 1.8, pal.hex(0xa39c86).scaled(0.82 + 0.18 * t as f32));
    }
    b.mat = MAT_ENAMEL;
    w.block(b, 0, [a - 58.0, a - 40.0], [0.0, 5.0], [z + 48.0, z + 70.0], pal.hex(0x74786c));
    b.mat = MAT_PLAIN;
    w.block(b, 0, [a - 50.0, a - 48.4], [0.0, 1.6], [z + 70.0, z + 94.0], iron(pal));
    w.block(b, 0, [a - 56.0, a - 42.0], [5.0, 5.3], [z + 57.0, z + 57.8], iron(pal));
}

// Bars before the windows of the ground floor.
fn bars(b: &mut Batch, pal: &Pal, s: &HouseSpec, w: &Walls) {
    b.mat = MAT_PLAIN;
    let cell = s.w / 24.0;
    let col = iron(pal);
    for wing in [-1.0, 1.0] {
        for n in -1..2 {
            let u = s.shift + wing * (7.5 + n as f64 * 2.85) * cell;
            let half = 0.98 * cell;
            for j in -3..4 {
                let q = u + j as f64 * half / 3.4;
                w.block(b, 0, [q - 0.6, q + 0.6], [4.4, 5.6], [s.base + 42.0, s.base + 85.0], col);
            }
            for h in [48.0, 78.0] {
                w.block(b, 0, [u - half, u + half], [3.9, 6.1], [s.base + h, s.base + h + 1.6], col);
            }
        }
    }
}

// ---- what each has of its own ---------------------------------------------------------------------------------------------

// The hose tower on its roof and two folding gates.
fn fire(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, w: &Walls, near: bool) {
    let (a, f, z, roof) = (s.shift, s.front_b, s.base, s.top());
    let (x, v) = (a + s.w * 0.31, f - s.d * 0.7);
    let red = accent(pal, FIRE);
    let shaft = pal.hex(0xa69e8a);
    let t = Walls { fr: fr, a: [x - 66.0, x + 66.0], f: [v - 66.0, v + 66.0] };
    b.mat = MAT_PLASTER;
    b.grain = foot_byte(roof - 100.0);
    for side in 0..4 {
        let e = if side < 2 { t.a } else { t.f };
        t.flat(b, side, e, [roof + 3.0, roof + 160.0], 0.0, shaft);
        t.flat(b, side, e, [roof + 160.0, roof + 216.0], 0.0, red);
    }
    b.mat = MAT_CONCRETE;
    for side in 0..4 {
        let e = if side < 2 { t.a } else { t.f };
        t.rib(b, side, [e[0] - 2.0, e[0] + 12.0], [roof + 6.0, roof + 214.0], 2.0, [false, true, false, false], cement(pal));
        t.rib(b, side, [e[1] - 12.0, e[1] + 2.0], [roof + 6.0, roof + 214.0], 2.0, [true, false, false, false], cement(pal));
        // louvres, some slats fallen
        b.mat = MAT_PLAIN;
        let m = (e[0] + e[1]) * 0.5;
        t.flat(b, side, [m - 34.0, m + 34.0], [roof + 168.0, roof + 206.0], 0.6, pal.hex(0x24221f));
        for n in 0..5 {
            if chance(s, 9, n as f64 + 7.0 * side as f64, 7466) > 0.25 {
                let h = roof + 170.0 + 7.4 * n as f64;
                t.rib(b, side, [m - 34.0, m + 34.0], [h, h + 4.6], 2.4, [false, false, true, true], pal.hex(0x6f675a));
            }
        }
        b.mat = MAT_CONCRETE;
    }
    b.grain = GRAIN_NONE;
    fr.cuboid(b, x - 74.0, x + 74.0, v - 74.0, v + 74.0, roof + 216.0, roof + 222.0, cement(pal));
    b.mat = MAT_PLAIN;
    fr.cuboid(b, x - 70.0, x + 70.0, v - 70.0, v + 70.0, roof + 222.0, roof + 230.0, pal.hex(0x5f5d56));
    // the gates: four leaves of boards in frames of iron, a row of small panes in each
    for sg in [-1.0, 1.0] {
        let u = a + sg * s.w * 0.31;
        b.mat = MAT_CONCRETE;
        w.rib(b, 0, [u - 88.0, u + 88.0], [z + 115.0, z + 125.0], 6.5, [true, true, true, true], cement(pal));
        for e in [-1.0, 1.0] {
            w.rib(b, 0, [u + e * 84.5 - 3.5, u + e * 84.5 + 3.5], [z + 2.0, z + 115.0], 6.5, [true, true, false, false], cement(pal));
        }
        for i in 0..4 {
            let q = u - 81.0 + i as f64 * 40.5;
            let tone = 0.86 + 0.2 * chance(s, 0, i as f64 + 5.0 * sg, 7467) as f32;
            b.mat = MAT_WOOD;
            w.rib(b, 0, [q + 0.5, q + 40.0], [z + 4.0, z + 115.0], 4.0, [true, true, false, false], red.mix(pal.hex(0x6e6456), 0.45).scaled(tone));
            b.grain = GRAIN_NONE;
            if !near {
                continue;
            }
            b.mat = MAT_PLAIN;
            for h in [z + 8.0, z + 58.0, z + 92.0] {
                w.rib(b, 0, [q + 2.0, q + 38.5], [h, h + 3.0], 5.0, [false, false, true, true], red.scaled(0.66));
            }
            for m in 0..3 {
                let p = q + 4.0 + 11.4 * m as f64;
                let blind = chance(s, 0, p, 7468);
                b.mat = if blind < 0.3 { MAT_WOOD } else { MAT_ENAMEL };
                w.flat(b, 0, [p, p + 9.8], [z + 64.0, z + 88.0], 4.5, pal.hex(if blind < 0.3 { 0x73664f } else if blind < 0.45 { 0x171614 } else { 0x39423f }));
            }
        }
    }
}

// The chimney of a power station, in hoops of iron, white and red at its top once; and transformers in oil and rust.
fn power(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let roof = s.top();
    let (x, v) = (s.shift + s.w * 0.31, s.front_b - s.d * 0.7);
    let p = |h| fr.at(x, v, roof + h);
    for i in 0..7 {
        let h = i as f64 * 78.0;
        let r = 39.0 - i as f32 * 2.4;
        b.mat = MAT_CONCRETE;
        let col = pal.hex(if i < 4 { 0x7a6a5e } else if i % 2 == 0 { 0x7d5c52 } else { 0x99937f }).scaled(1.0 - 0.05 * (i % 2) as f32);
        link(b, p(h), p(h + 78.0), r, r - 2.4, col);
        b.mat = MAT_PLAIN;
        link(b, p(h + 70.0), p(h + 73.0), r - 1.2, r - 1.2, iron(pal));
    }
    link(b, p(546.0), p(550.0), 24.0, 24.0, pal.hex(0x3a3631));
    let (green, fin) = (pal.hex(0x5f675c), pal.hex(0x6b6a5e));
    for i in 0..3 {
        let q = s.shift - s.w * 0.33 + i as f64 * 92.0;
        let d = s.front_b - s.d * 0.4;
        b.mat = MAT_TILE;
        b.grain = foot_byte(roof);
        fr.cuboid(b, q - 35.0, q + 35.0, d - 47.0, d + 47.0, roof + 5.0, roof + 67.0, green);
        b.grain = GRAIN_NONE;
        b.mat = MAT_PLAIN;
        if near {
            for k in 0..6 {
                let u = q - 30.0 + k as f64 * 11.0;
                fr.cuboid(b, u, u + 4.0, d + 44.0, d + 57.0, roof + 12.0, roof + 58.0, fin);
            }
        }
        b.mat = MAT_ENAMEL;
        for j in 0..3 {
            let u = q - 20.0 + j as f64 * 20.0;
            link(b, fr.at(u, d, roof + 66.0), fr.at(u, d, roof + 98.0), 6.0, 3.0, pal.hex(0x7b6558));
        }
    }
}

fn mast(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let roof = s.top();
    let (x, v) = (s.shift + s.w * 0.31, s.front_b - s.d * 0.7);
    b.mat = MAT_PLAIN;
    let col = pal.hex(0x5d5b55);
    link(b, fr.at(x, v, roof + 6.0), fr.at(x, v, roof + 215.0), 3.4, 1.6, col);
    for i in 0..4 {
        let h = roof + 130.0 + i as f64 * 22.0;
        let lean = if i == 1 { 9.0 } else { 0.0 }; // (one hangs)
        link(b, fr.at(x - 27.0, v, h + lean), fr.at(x + 27.0, v, h - lean), 1.0, 1.0, col);
    }
    for (u, w) in [(-60.0, -30.0), (60.0, -30.0), (0.0, 62.0)] {
        link(b, fr.at(x, v, roof + 128.0), fr.at(x + u, v + w, roof + 6.0), 0.5, 0.5, col);
    }
}

// A place in the plane of the bay's panel: `u` to the left of its middle, `h` over the middle of what is painted on it.
struct Panel<'a> {
    fr: &'a Frame,
    a: f64,
    f: f64,
    z: f64,
}

impl<'a> Panel<'a> {
    fn of(fr: &'a Frame, s: &HouseSpec) -> Panel<'a> {
        Panel { fr: fr, a: s.shift, f: s.front_b + 8.5, z: s.base + 171.0 }
    }

    fn at(&self, u: f64, h: f64, o: f64) -> Vec3 {
        self.fr.at(self.a + u, self.f + o, self.z + h)
    }

    fn tri(&self, b: &mut Batch, p: [(f64, f64); 3], o: f64, col: Color) {
        tri_pts(b, self.at(p[0].0, p[0].1, o), self.at(p[1].0, p[1].1, o), self.at(p[2].0, p[2].1, o), self.at(0.0, 0.0, o - 9.0), col);
    }
}

// A sun of coloured tiles round the clock, which has stopped.
fn school(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let n = Panel::of(fr, s);
    b.mat = MAT_ENAMEL;
    let tiles = [0x9a8458, 0x84594c, 0x8f8c7c];
    for k in 0..16 {
        let t = |d: f32| (k as f32 + d) * 0.3926991;
        let long = if k % 2 == 0 { 37.0 } else { 30.0 };
        let p = |d: f32, r: f64| (cos(t(d)) as f64 * r, sin(t(d)) as f64 * r);
        if chance(s, 0, k as f64, 7469) > 0.12 {
            n.tri(b, [p(0.08, 19.0), p(0.92, 19.0), p(0.5, long)], 0.5, pal.hex(tiles[k % 3]));
        }
    }
    let across = (fr.at(100.0, 0.0, 0.0) - fr.at(0.0, 0.0, 0.0)).normalized();
    let up = Vec3::new(0.0, 1.0, 0.0);
    b.mat = MAT_PLAIN;
    disc(b, n.at(0.0, 0.0, 1.6), across, up, n.at(0.0, 0.0, -9.0), 17.0, iron(pal));
    disc(b, n.at(0.0, 0.0, 2.2), across, up, n.at(0.0, 0.0, -9.0), 15.0, pal.hex(0xb0a992));
    for (u, h) in [(0.8, 12.5), (-7.5, -3.0)] {
        let l = (u * u + h * h as f64).sqrt();
        n.tri(b, [(-h / l * 1.1, u / l * 1.1), (h / l * 1.1, -u / l * 1.1), (u, h)], 2.8, pal.hex(0x35322d));
    }
}

fn bolt(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let n = Panel::of(fr, s);
    b.mat = MAT_ENAMEL;
    let col = pal.hex(0xa08a56);
    n.tri(b, [(-6.0, 30.0), (12.0, -5.0), (-3.0, -3.0)], 0.6, col);
    n.tri(b, [(6.0, -30.0), (-12.0, 5.0), (3.0, 3.0)], 0.9, col);
}

fn star(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let n = Panel::of(fr, s);
    b.mat = MAT_ENAMEL;
    let p = |k: usize| {
        let t = k as f32 * 0.6283185 + 1.5707963;
        let r = if k % 2 == 0 { 21.0 } else { 8.4 };
        (cos(t) as f64 * r, sin(t) as f64 * r)
    };
    for k in 0..10 {
        n.tri(b, [(0.0, 0.0), p(k), p(k + 1)], 0.6, pal.hex(if k % 2 == 0 { 0x8a5a4c } else { 0x744a40 }));
    }
}

// Three orbits and what they go round, in strips of tin.
fn atom(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let n = Panel::of(fr, s);
    b.mat = MAT_ENAMEL;
    let col = pal.hex(0xa9a28e);
    for e in 0..3 {
        let turn = e as f32 * 1.0471976;
        let p = |k: usize, r: f64| {
            let t = k as f32 * 0.5235988;
            let (u, v) = (cos(t) as f64 * 33.0 * r, sin(t) as f64 * 12.0 * r);
            n.at(u * cos(turn) as f64 - v * sin(turn) as f64, u * sin(turn) as f64 + v * cos(turn) as f64, 0.6 + 0.3 * e as f64)
        };
        for k in 0..12 {
            quad_pts(b, p(k, 1.0), p(k + 1, 1.0), p(k + 1, 0.91), p(k, 0.91), n.at(0.0, 0.0, -9.0), col);
        }
    }
    for k in 0..6 {
        let p = |k: usize| (cos(k as f32 * 1.0471976) as f64 * 5.0, sin(k as f32 * 1.0471976) as f64 * 5.0);
        n.tri(b, [(0.0, 0.0), p(k), p(k + 1)], 1.6, pal.hex(0x8a5a4c));
    }
}

// ---- the lookout in the woods ---------------------------------------------------------------------------------------------

// Boards on a frame of squared logs, braced crosswise, under a roof of sheet iron.
fn lookout(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let w = Walls::of(fr, s);
    let (z, roof) = (s.base, s.top());
    let log = pal.hex(0x7c715f);
    let brace = pal.hex(0x6b6151);
    b.mat = MAT_WOOD;
    for side in 0..4 {
        let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
        w.rib(b, side, [lo - 4.0, lo + 9.0], [z + 2.0, roof - 1.0], 4.0, [false, true, false, false], log);
        w.rib(b, side, [hi - 9.0, hi + 4.0], [z + 2.0, roof - 1.0], 4.0, [true, false, false, false], log);
        for k in 0..s.storeys {
            let h = s.level(k) + 18.0;
            for u in if k == 0 && side < 2 { [[lo + 9.0, s.shift - 28.0], [s.shift + 28.0, hi - 9.0]] } else { [[lo + 9.0, (lo + hi) * 0.5], [(lo + hi) * 0.5, hi - 9.0]] } {
                w.rib(b, side, u, [h, h + 9.0], 3.0, [k == 0 && u[0] > lo + 10.0, k == 0 && u[1] < hi - 10.0, true, true], log);
            }
        }
        // braces on both sides of the windows, which are in the middle
        for k in 0..s.storeys - 1 {
            if side < 2 && k == 0 {
                continue;
            }
            let (h0, h1) = (s.level(k) + 28.0, s.level(k + 1) + 17.0);
            for e in 0..2 {
                let (u, v) = if e == 0 { (lo + 12.0, lo + 34.0) } else { (hi - 12.0, hi - 34.0) };
                let (p, q) = if k % 2 == 0 { (u, v) } else { (v, u) };
                if near || e == 0 {
                    link(b, w.at(side, p, 2.6, h0), w.at(side, q, 2.6, h1), 2.8, 2.8, brace);
                }
            }
        }
    }
    // the roof: rafters' ends under it, a board round it, iron on it
    fr.cuboid(b, w.a[0] - 21.0, w.a[1] + 21.0, w.f[0] - 21.0, w.f[1] + 21.0, roof + 0.6, roof + 5.0, pal.hex(0x736a5b));
    if near {
        for side in 0..4 {
            let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
            for n in 0..5 {
                let u = lo + (hi - lo) * (n as f64 + 0.5) / 5.0;
                w.block(b, side, [u - 2.5, u + 2.5], [0.0, 19.0], [roof - 8.0, roof - 1.0], brace);
            }
        }
    }
    b.mat = MAT_TILE;
    b.grain = foot_byte(roof - 200.0);
    fr.cuboid(b, w.a[0] - 23.0, w.a[1] + 23.0, w.f[0] - 23.0, w.f[1] + 23.0, roof + 5.0, roof + 9.0, pal.hex(0x77716a));
    b.grain = GRAIN_NONE;
    b.mat = MAT_SIDING;
    // a shelter of two boards over the door
    b.mat = MAT_WOOD;
    let over = |u: f64, o: f64, h: f64| w.at(0, s.shift + u, o, z + h);
    quad_pts(b, over(-32.0, 0.0, 104.0), over(32.0, 0.0, 104.0), over(32.0, 26.0, 95.0), over(-32.0, 26.0, 95.0), over(0.0, 8.0, 60.0), log);
    quad_pts(b, over(-32.0, 0.0, 103.0), over(32.0, 0.0, 103.0), over(32.0, 26.0, 94.0), over(-32.0, 26.0, 94.0), over(0.0, 8.0, 200.0), brace);
}
