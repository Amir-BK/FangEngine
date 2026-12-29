// port_cargo - what waits on the quay to be moved: containers, some open so that one goes in, the one stack that is a way up to the warehouse's
// roof (portside::STACK), crates, fish boxes, rope, a lift truck and a boat on trestles.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CONCRETE, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;

use crate::oldport;
use crate::port::Kit;
use crate::portside::{CRATE, STACK};
use crate::shapes::quad_pts;

const LONG: f64 = 240.0; // a container
const WIDE: f64 = 80.0;
const HIGH: f64 = 86.0;
const SKIN: f64 = 4.0; // of an open one's walls

const PAINT: [u32; 6] = [0x8f3b2e, 0x2f5b73, 0x3f6b4a, 0xa06a28, 0x6d6f70, 0x74332f];

// (in the richer look: faded, on corrugated iron that rusts; the iron is drawn darker than its colour)
const FADED: [u32; 6] = [0xa87468, 0x748c98, 0x7e9078, 0xb09870, 0x989890, 0x9a706a];

// The containers about the quay: middle (a, o), 0 long along `a` or 1 along `o`, how many on each other, open (0: no, 1: its end toward +a or
// +o, -1: the other), colour.
const YARD: [(f64, f64, u8, u8, i8, usize); 8] = [
    (-100.0, -900.0, 1, 2, 0, 0),
    (-240.0, -1250.0, 1, 1, 0, 1),
    (-350.0, -1560.0, 0, 1, 1, 2),
    (350.0, 1060.0, 1, 2, 0, 3),
    (-340.0, 1000.0, 0, 1, 1, 4),
    (640.0, -1340.0, 1, 1, 0, 5),
    (600.0, 940.0, 0, 2, 0, 1),
    (-300.0, 1740.0, 0, 1, 1, 0),
];

pub fn add(k: &mut Kit) {
    for n in 0..8 {
        let (a, o, along, levels, open, c) = YARD[n];
        for l in 0..levels {
            let i = (c + l as usize * 2) % 6;
            let col = k.hue(PAINT[i], FADED[i]);
            let h = k.ground(a) + (l as f64) * HIGH;
            // (from afar an open one is as good as shut)
            let shown = if l == 0 && !k.p.far { open } else { 0 };
            container(k, a, o, along == 1, h, col, shown, (n * 7 + l as usize * 3 + 12) % 100);
        }
        let (ha, ho) = if along == 1 { (WIDE * 0.5, LONG * 0.5) } else { (LONG * 0.5, WIDE * 0.5) };
        let z = k.ground(a);
        // (an open one has its walls instead: `container`)
        if open == 0 || k.p.far {
            k.block(a - ha, a + ha, o - ho, o + ho, z, z + (levels as f64) * HIGH, false);
        }
    }
    stack(k);
    if !k.p.far {
        crates(k);
        boxes(k);
        truck(k, 430.0, 760.0);
        boat(k, -170.0, -1700.0);
    }
}

// A container: corrugated sides, dark frames, its number on the long sides. `open`: a hollow one, with the end it opens at.
fn container(k: &mut Kit, a: f64, o: f64, across: bool, h: f64, col: Color, open: i8, number: usize) {
    if !k.has(a, o) {
        return;
    }
    // (u along the container, v across it)
    let q = |u0: f64, u1: f64, v0: f64, v1: f64| {
        if across {
            [a + v0, a + v1, o + u0, o + u1]
        } else {
            [a + u0, a + u1, o + v0, o + v1]
        }
    };
    let (hu, hv) = (LONG * 0.5, WIDE * 0.5);
    let frame = col.scaled(if k.p.pal.rich { 0.72 } else { 0.55 });
    let inside = col.scaled(0.45);
    let top = h + HIGH - 0.6;
    k.worn(MAT_SIDING, MAT_TILE, h - 12.0);
    if open == 0 {
        let b = q(-hu, hu, -hv, hv);
        k.cuboid(b[0], b[1], b[2], b[3], h, top, col);
    } else {
        let e = open as f64;
        for v in [-1.0, 1.0] {
            let b = q(-hu, hu, v * hv - (v + 1.0) * SKIN * 0.5, v * hv - (v - 1.0) * SKIN * 0.5);
            k.cuboid(b[0], b[1], b[2], b[3], h, top, col);
            k.block(b[0], b[1], b[2], b[3], h, h + HIGH, false);
        }
        let back = if e > 0.0 { q(-hu, -hu + SKIN, -hv + SKIN, hv - SKIN) } else { q(hu - SKIN, hu, -hv + SKIN, hv - SKIN) };
        k.cuboid(back[0], back[1], back[2], back[3], h, top - SKIN, inside); // (up to the lid)
        k.block(back[0], back[1], back[2], back[3], h, h + HIGH, false);
        let lid = q(-hu, hu, -hv + SKIN, hv - SKIN);
        k.cuboid(lid[0], lid[1], lid[2], lid[3], top - SKIN, top - 0.2, col);
        k.mat(MAT_WOOD);
        let floor = q(-hu + SKIN, hu - SKIN, -hv + SKIN, hv - SKIN);
        k.cuboid(floor[0], floor[1], floor[2], floor[3], h, h + 1.2, k.p.pal.hex(0x4a3a2a));
        k.worn(MAT_SIDING, MAT_TILE, h - 12.0);
        // one door swung right back against the side, the other gone
        let door = if e > 0.0 { q(hu - 38.0, hu, hv + 1.0, hv + 4.0) } else { q(-hu, -hu + 38.0, hv + 1.0, hv + 4.0) };
        k.cuboid(door[0], door[1], door[2], door[3], h + 1.0, top - 2.0, col.scaled(0.85));
        // what was not taken out
        if k.p.detail {
            let sack = k.p.pal.hex(0x9c8a66);
            k.mat(MAT_PLAIN);
            for n in 0..4 {
                let u = -e * (hu - 30.0 - (n % 2) as f64 * 34.0);
                let v = if n < 2 { -18.0 } else { 17.0 };
                let b = q(u - 15.0, u + 15.0, v - 14.0, v + 14.0);
                k.solid(b[0], b[1], b[2], b[3], h + 1.2, h + 20.0 + (n * 5) as f64, sack);
            }
        }
    }
    if k.p.far {
        return;
    }
    k.worn(MAT_PLAIN, MAT_CONCRETE, h - 12.0);
    // the frames at the corners
    for u in [-hu - 1.0, hu - 5.0] {
        for v in [-hv - 1.0, hv - 5.0] {
            let b = q(u, u + 6.0, v, v + 6.0);
            k.cuboid(b[0], b[1], b[2], b[3], h, h + HIGH, frame);
        }
    }
    if !k.p.detail {
        return;
    }
    for n in 0..9 {
        let u = -hu + 18.0 + (n as f64) * 25.0;
        for v in [-hv - 0.8, hv + 0.8] {
            // (not where an open one's door lies)
            if open != 0 && v > 0.0 && u * (open as f64) > hu - 45.0 {
                continue;
            }
            // (a flat strip: nine boxes a side would be half of what a chunk may cost)
            let p = |k: &Kit, u: f64, h: f64| {
                let b = q(u, u, v, v);
                k.v(b[0], b[2], h)
            };
            let inside = q(u, u, 0.0, 0.0);
            let core = k.v(inside[0], inside[2], h + HIGH * 0.5);
            let (p0, p1, p2, p3) = (p(k, u, h + 5.0), p(k, u + 6.0, h + 5.0), p(k, u + 6.0, h + HIGH - 7.0), p(k, u, h + HIGH - 7.0));
            quad_pts(k.p.b, p0, p1, p2, p3, core, frame);
        }
    }
    // its number, on both long sides
    let white = k.hue(0xd8d4c4, 0xaea994);
    k.mat(MAT_PLAIN);
    let ids = [35 + (number / 10) as u8, 35 + (number % 10) as u8, 2, 35 + ((number * 3 + 4) % 10) as u8];
    for v in [-1.0, 1.0] {
        let (ta, to, fa, fo) = if across { (a + v * (hv + 2.0), o - 30.0, v, 0.0) } else { (a - 30.0, o + v * (hv + 2.0), 0.0, v) };
        k.text(ta, to, h + HIGH - 26.0, fa, fo, &ids, 18.0, white);
    }
}

// The stack by the warehouse: containers one on another, and crates that make steps up them. One stands on them in the open house
// (portside::fit); here they are drawn, and the containers stop cars.
fn stack(k: &mut Kit) {
    let z = k.at.z;
    for n in 0..STACK.len() {
        let s = STACK[n];
        let (a, o) = ((s[0] + s[1]) * 0.5, (s[2] + s[3]) * 0.5);
        if s[6] == CRATE {
            if !k.p.far && k.has(a, o) {
                crate_box(k, s[0] + 0.3, s[1] - 0.3, s[2] + 0.5, s[3] - 0.5, z + s[4], z + s[5]);
            }
        } else {
            let col = k.hue(PAINT[(n * 3 + 1) % 6], FADED[(n * 3 + 1) % 6]);
            // (turned: long along `a`)
            container(k, a, o, false, z + s[4], col, 0, 40 + n);
            if s[4] == 0.0 {
                k.block(s[0], s[1], s[2], s[3], z, z + 20.0, false);
            }
        }
    }
}

fn crate_box(k: &mut Kit, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64) {
    let wood = k.hue(0x93774f, 0x67645b); // (grey weathered planks)
    k.worn(MAT_WOOD, MAT_SIDING, h0 - 20.0);
    if k.p.pal.rich {
        let (worn, near, h) = ((k.p.b.mat, k.p.b.grain), k.p.detail, k.here(0.0, 0.0, 0.0));
        oldport::crate_of(k.p.b, &h, a0, a1, o0, o1, h0, h1 - 0.2, wood, worn, near);
        return;
    }
    k.cuboid(a0, a1, o0, o1, h0, h1 - 0.2, wood);
    if k.p.detail {
        let dark = wood.scaled(if k.p.pal.rich { 0.74 } else { 0.65 });
        k.cuboid(a0 - 0.7, a1 + 0.7, o0 - 0.7, o1 + 0.7, h1 - 5.0, h1 - 2.0, dark);
        k.cuboid(a0 - 0.6, a1 + 0.6, o0 - 0.6, o1 + 0.6, h0 + 2.0, h0 + 5.0, dark);
    }
}

// Heaps of crates to hide behind, coils of rope, barrels.
fn crates(k: &mut Kit) {
    let heaps: [[f64; 2]; 6] = [[-180.0, 420.0], [620.0, -520.0], [-180.0, -640.0], [520.0, 1260.0], [-620.0, -1780.0], [1500.0, 1760.0]];
    for n in 0..6 {
        let (a, o) = (heaps[n][0], heaps[n][1]);
        if !k.has(a, o) {
            continue;
        }
        let z = k.ground(a);
        let small = o > 1700.0;
        let s: f64 = if small { 26.0 } else { 42.0 };
        let piece = |k: &mut Kit, da: f64, doo: f64, up: f64, size: f64| {
            crate_box(k, a + da, a + da + size, o + doo, o + doo + size, z + up, z + up + size);
            k.block(a + da, a + da + size, o + doo, o + doo + size, z + up, z + up + size, false);
        };
        piece(k, 0.0, 0.0, 0.0, s);
        piece(k, -s - 2.0, 6.0, 0.0, s * 0.9);
        if !small {
            piece(k, 4.0, s + 3.0, 0.0, s * 0.8);
            piece(k, -8.0, 8.0, s, s * 0.8);
        }
    }
    // coils of rope, low enough to step over
    let rope = k.p.pal.hex(0x8b7a52);
    let coils: [[f64; 2]; 5] = [[780.0, -1100.0], [770.0, 320.0], [760.0, -200.0], [2100.0, 1490.0], [3000.0, 1760.0]];
    for n in 0..5 {
        let (a, o) = (coils[n][0], coils[n][1]);
        if k.p.detail && k.has(a, o) {
            let z = k.ground(a);
            if k.p.pal.rich {
                let h = k.here(a, o, z).moved(0.0, 0.0, 0.0, n as f64 * 1.3);
                oldport::coil(k.p.b, &h, rope);
                continue;
            }
            let (x, y) = k.at.at(a, o);
            let (lx, ly) = (x - k.p.ox(), y - k.p.oy());
            k.mat(MAT_PLAIN);
            crate::shapes::prism(k.p.b, lx, ly, z, 22.0, 4.0, 9, true, rope);
            crate::shapes::prism(k.p.b, lx, ly, z + 4.0, 16.0, 3.0, 9, true, rope.scaled(0.8));
        }
    }
    let barrel = k.hue(0x2f5b73, 0x62747a);
    let barrels: [[f64; 2]; 5] = [[-650.0, -520.0], [-650.0, -483.0], [-615.0, -502.0], [560.0, -1100.0], [-640.0, 1180.0]];
    for n in 0..5 {
        let (a, o) = (barrels[n][0], barrels[n][1]);
        if !k.has(a, o) {
            continue;
        }
        let z = k.ground(a);
        let (x, y) = k.at.at(a, o);
        let (lx, ly) = (x - k.p.ox(), y - k.p.oy());
        k.worn(MAT_PLAIN, MAT_CONCRETE, z - 20.0);
        let col = if n % 2 == 0 { barrel } else { barrel.scaled(0.7) };
        if k.p.pal.rich {
            let (worn, near, h) = ((k.p.b.mat, k.p.b.grain), k.p.detail, k.here(a, o, z).moved(0.0, 0.0, 0.0, n as f64 * 2.1));
            oldport::drum(k.p.b, &h, col, worn, near);
        } else {
            crate::shapes::prism(k.p.b, lx, ly, z, 16.0, 40.0, 9, true, col);
        }
        k.block(a - 15.0, a + 15.0, o - 15.0, o + 15.0, z, z + 40.0, false);
    }
}

// Stacks of fish boxes by the fish hall, one of them spilled.
fn boxes(k: &mut Kit) {
    let blue = k.hue(0x3d6f86, 0x667c82);
    let fish = k.p.pal.hex(0xaab4b6);
    let z = k.at.z;
    let stacks: [(f64, f64, i32); 7] = [(-690.0, 1190.0, 4), (-690.0, 1232.0, 3), (-690.0, 1274.0, 4), (-650.0, 1210.0, 2), (-690.0, 1780.0, 3), (-690.0, 1822.0, 2), (-600.0, 1120.0, 1)];
    for n in 0..7 {
        let (a, o, high) = stacks[n];
        if !k.has(a, o) {
            continue;
        }
        k.mat(MAT_PLAIN);
        for l in 0..high {
            let h = z + (l as f64) * 13.0;
            if k.p.pal.rich {
                // (each a little beside the one under it)
                k.worn(MAT_PLAIN, MAT_CONCRETE, z - 20.0);
                let worn = (k.p.b.mat, k.p.b.grain);
                // (the fourth stack would stand in the first: turned, and a little away)
                let (away, turn) = if n == 3 { (9.0, 1.5707963) } else { (0.0, 0.0) };
                let q = k.here(a + away, o, z + l as f64 * 11.0).moved(0.0, 0.0, 0.0, turn).moved((l * 7 % 3) as f64 - 1.0, (l * 5 % 3) as f64 - 1.0, 0.0, 0.03 * ((l + n as i32) % 3 - 1) as f64);
                oldport::fish_box(k.p.b, &q, blue.scaled(0.94 + 0.04 * ((l * 2 + n as i32) % 4) as f32), worn, l == high - 1);
                continue;
            }
            k.cuboid(a - 27.0, a + 27.0, o - 19.0, o + 19.0, h, h + 11.0, blue);
            k.cuboid(a - 23.0, a + 23.0, o - 15.0, o + 15.0, h + 11.0, h + 12.4, blue.scaled(0.5));
        }
        k.block(a - 27.0, a + 27.0, o - 19.0, o + 19.0, z, z + (high as f64) * 13.0, false);
    }
    if k.p.detail {
        for n in 0..14 {
            let f = n as f64;
            let (a, o) = (-590.0 + (f * 31.0) % 70.0, 1060.0 + (f * 47.0) % 110.0);
            if k.p.pal.rich {
                if k.has(a, o) {
                    let q = k.here(a, o, z + 0.4).moved(0.0, 0.0, 0.0, f * 2.4);
                    oldport::fish(k.p.b, &q, fish.scaled(0.8));
                }
            } else if k.has(a, o) {
                k.cuboid(a, a + 13.0, o, o + 4.0, z + 0.3, z + 3.0 + (n % 2) as f64, fish);
            }
        }
    }
}

// A lift truck, its forks up with a pallet on them.
fn truck(k: &mut Kit, a: f64, o: f64) {
    if !k.has(a, o) {
        return;
    }
    let z = k.ground(a);
    let yellow = k.hue(0xc7862a, 0xa68c58);
    let dark = k.p.pal.hex(0x2b2827);
    let wood = k.hue(0x93774f, 0x67645b);
    k.block(a - 46.0, a + 36.0, o - 32.0, o + 32.0, z, z + 100.0, false);
    k.block(a + 36.0, a + 90.0, o - 28.0, o + 28.0, z + 56.0, z + 100.0, false);
    k.worn(MAT_PLAIN, MAT_CONCRETE, z - 20.0);
    if k.p.pal.rich {
        let (worn, near, h) = ((k.p.b.mat, k.p.b.grain), k.p.detail, k.here(a, o, z));
        oldport::lift_truck(k.p.b, k.p.pal, &h, yellow, worn, near);
        oldport::pallet(k.p.b, &h.moved(57.0, 0.0, 53.4, 0.0), wood, near);
        crate_box(k, a + 42.6, a + 71.0, o - 15.0, o + 15.0, z + 60.0, z + 86.0);
        if near {
            let white = k.p.pal.hex(0x3b3a36);
            k.mat(MAT_PLAIN);
            for v in [-1.0, 1.0] {
                k.text(a - 30.0, o + v * 22.1, z + 29.0, 0.0, v, &[36, 39], 10.0, white);
            }
        }
        return;
    }
    k.cuboid(a - 40.0, a + 30.0, o - 26.0, o + 26.0, z + 10.0, z + 38.0, yellow);
    k.cuboid(a - 46.0, a - 40.0, o - 27.0, o + 27.0, z + 8.0, z + 46.0, dark);
    for da in [-30.0, 20.0] {
        for doo in [-32.0, 26.0] {
            k.cuboid(a + da - 11.0, a + da + 11.0, o + doo, o + doo + 6.0, z, z + 22.0, dark);
        }
    }
    // the seat under its guard
    k.cuboid(a - 24.0, a - 8.0, o - 10.0, o + 10.0, z + 38.0, z + 52.0, dark);
    for da in [-36.0, 12.0] {
        for doo in [-22.0, 19.0] {
            k.cuboid(a + da, a + da + 3.0, o + doo, o + doo + 3.0, z + 38.0, z + 96.0, dark);
        }
    }
    k.cuboid(a - 38.0, a + 16.0, o - 24.0, o + 24.0, z + 96.0, z + 100.0, yellow);
    // mast, forks and the pallet
    for doo in [-17.0, 14.0] {
        k.cuboid(a + 30.0, a + 36.0, o + doo, o + doo + 3.0, z + 4.0, z + 118.0, dark);
        k.cuboid(a + 36.0, a + 86.0, o + doo, o + doo + 3.0, z + 56.0, z + 60.0, dark);
    }
    k.mat(MAT_WOOD);
    k.cuboid(a + 40.0, a + 90.0, o - 28.0, o + 28.0, z + 60.0, z + 66.0, wood);
    crate_box(k, a + 46.0, a + 84.0, o - 20.0, o + 20.0, z + 66.0, z + 100.0);
}

// A small boat on two trestles, waiting for its paint.
fn boat(k: &mut Kit, a: f64, o: f64) {
    if !k.has(a, o) {
        return;
    }
    let z = k.ground(a);
    let white = k.hue(0xc9c5b6, 0xa8a496);
    let red = k.hue(0x8d3a30, 0x86584c);
    let wood = k.p.pal.hex(0x6e573c);
    k.mat(MAT_WOOD);
    for da in [-60.0, 55.0] {
        k.cuboid(a + da - 6.0, a + da + 6.0, o - 34.0, o + 34.0, z + 18.0, z + 24.0, wood);
        for doo in [-30.0, 24.0] {
            k.cuboid(a + da - 4.0, a + da + 4.0, o + doo, o + doo + 6.0, z, z + 18.0, wood);
        }
    }
    // the hull: a keel, a bottom and sides that draw together to the bow
    let ribs: [[f64; 3]; 5] = [[-95.0, 30.0, 30.0], [-45.0, 40.0, 26.0], [10.0, 41.0, 25.0], [60.0, 30.0, 27.0], [105.0, 2.0, 34.0]]; // a, half width, keel
    k.mat(MAT_WOOD);
    for n in 0..4 {
        let (p, q) = (ribs[n], ribs[n + 1]);
        for side in [-1.0, 1.0] {
            let keel0 = k.v(a + p[0], o, z + p[2]);
            let keel1 = k.v(a + q[0], o, z + q[2]);
            let low0 = k.v(a + p[0], o + side * p[1] * 0.8, z + p[2] + 12.0);
            let low1 = k.v(a + q[0], o + side * q[1] * 0.8, z + q[2] + 12.0);
            let rim0 = k.v(a + p[0], o + side * p[1], z + 58.0 + p[0] * 0.04);
            let rim1 = k.v(a + q[0], o + side * q[1], z + 58.0 + q[0] * 0.04);
            let core = k.v(a + (p[0] + q[0]) * 0.5, o, z + 50.0);
            crate::shapes::quad_pts(k.p.b, keel0, keel1, low1, low0, core, red);
            crate::shapes::quad_pts(k.p.b, low0, low1, rim1, rim0, core, white);
        }
    }
    let (l, r) = (k.v(a - 95.0, o - 30.0, z + 54.0), k.v(a - 95.0, o + 30.0, z + 54.0));
    let (k0, ahead) = (k.v(a - 95.0, o, z + 30.0), k.v(a, o, z + 40.0));
    crate::shapes::tri_pts(k.p.b, l, r, k0, ahead, white);
    k.cuboid(a - 90.0, a + 40.0, o - 20.0, o + 20.0, z + 40.0, z + 43.0, wood);
    k.mat(MAT_CONCRETE);
    k.block(a - 95.0, a + 100.0, o - 41.0, o + 41.0, z, z + 60.0, false);
}
