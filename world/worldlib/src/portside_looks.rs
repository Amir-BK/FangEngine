// portside_looks - what is seen of the port's houses besides their walls and furniture (portside.rs): signs, roofs, the bay over the sea, the
// warehouse's sliding door and its gallery, and what stands about them outside.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_ROCK, MAT_SHINGLE, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::civic::{FISH_HALL, HARBOUR_OFFICE, LIGHT_KEEPER, WAREHOUSE};
use worldgen::houseplan::{OPEN_INNER, OPEN_WINDOW};

use crate::gfx::Pal;
use crate::housewalk::{to_world, Block, GROUND_UP, OUTER_T};
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::portside::{flight, plan, wall_colour, wall_material, FREIGHT, GALLERY, GALLERY_FROM, HIGH_GLASS, HIGH_SILL, LORRY, ROOF, ROOF_BOXES};
use crate::stairlooks;
use crate::town::{rich_window, Frame, HouseSpec};
use crate::wharf;

const ORIEL: f64 = 30.0; // how far the office's bay stands out
const LEAF: f64 = 150.0; // the sliding door's one leaf

fn cube(b: &mut Batch, fr: &Frame, q: Block, col: Color) {
    fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, col);
}

// A word on an upright face of the house that looks along (da, df), its middle at (a, f, h).
fn text(b: &mut Batch, fr: &Frame, a: f64, f: f64, h: f64, da: f64, df: f64, ids: &[u8], high: f64, col: Color) {
    let origin = fr.at(a, f, h);
    let n = (fr.at(a + da, f + df, h) - origin).normalized();
    let right = Vec3::new(n.z, 0.0, -n.x);
    crate::cyrillic::add_text(b, origin, right, Vec3::new(0.0, 1.0, 0.0), n, ids, 1000.0, high as f32 * 0.01, high as f32 * 0.0007, col);
}

// A board with a word, flat on the front (df) or on an end (da).
fn board(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, a: f64, f: f64, h: f64, da: f64, df: f64, half: f64, high: f64, ids: &[u8], back: u32) {
    b.mat = MAT_PLAIN;
    let mut col = pal.hex(back);
    let was = b.grain;
    if pal.rich {
        // (faded, on rusty iron)
        col = col.mix(pal.hex(0x8d8778), 0.34);
        b.mat = MAT_CONCRETE;
        b.grain = crate::roompaint::foot_byte(h - 150.0);
    }
    let (tall, out) = (high * 0.5 + 6.0, 2.5);
    if da == 0.0 {
        let (f0, f1) = ((f + df * 0.5).min(f + df * out), (f + df * 0.5).max(f + df * out));
        fr.cuboid(b, a - half, a + half, f0, f1, h - tall, h + tall, col);
    } else {
        let (a0, a1) = ((a + da * 0.5).min(a + da * out), (a + da * 0.5).max(a + da * out));
        fr.cuboid(b, a0, a1, f - half, f + half, h - tall, h + tall, col);
    }
    b.grain = was;
    if pal.rich {
        b.mat = MAT_PLAIN;
        let origin = fr.at(a + da * (out + 0.7), f + df * (out + 0.7), h);
        let n = (fr.at(a + da * (out + 1.7), f + df * (out + 1.7), h) - origin).normalized();
        crate::oldtrade::worn_word(b, pal, s, origin, n, ids, high, pal.hex(0xbdb69f));
        return;
    }
    text(b, fr, a + da * (out + 0.7), f + df * (out + 0.7), h, da, df, ids, high, pal.hex(0xe8e2ca));
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    if s.civic != WAREHOUSE {
        wharf::closed_as(b, fr, pal, s, &plan(s), 44.0, 38.0, near, ajar);
        return;
    }
    let p = plan(s);
    let floor = s.base + GROUND_UP;
    for o in p.floors[0].openings.iter() {
        if o.kind == OPEN_INNER {
            continue;
        }
        let (side, start) = if o.along_i { (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d) };
        let u = start + (o.from + o.to) * wharf::CELL * 0.5;
        if o.kind == OPEN_WINDOW {
            rich_window(b, fr, pal, s, side, u, floor + HIGH_SILL, (o.to - o.from) * wharf::CELL * 0.5, HIGH_GLASS, near);
        } else if side == 0 && (u - (s.shift - s.w * 0.5 + LORRY[0])).abs() < 40.0 {
            // the sliding door stands open: the dark of the hall behind it
            b.mat = MAT_PLAIN;
            fr.cuboid(b, u - LORRY[1], u + LORRY[1], s.front_b - 1.0, s.front_b + 0.7, floor + 0.5, floor + LORRY[2], pal.hex(0x1c1917));
        } else {
            crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, ajar);
        }
    }
}

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let (mid, front, half) = (s.shift, s.front_b, s.w * 0.5);
    let back = front - s.d;
    let top = s.top();
    let floor = s.base + GROUND_UP;
    let dark = pal.hex(if pal.rich { 0x5c554c } else { 0x35302c });
    let pale = pal.hex(if pal.rich { 0x9a968a } else { 0xd8d4c6 });
    let tin = if pal.rich { crate::roompaint::tin(pal) } else { dark };
    if s.civic == HARBOUR_OFFICE {
        if pal.rich {
            // no thick slab of an edge: the walls go on over the flat roof under tin
            b.mat = MAT_SHINGLE;
            fr.cuboid(b, mid - half + 1.0, mid + half - 1.0, back + 1.0, front - 1.0, top + 0.4, top + 4.0, pal.roofs[s.ri]);
            crate::oldtrade::roof_edge(b, fr, pal, s, wall_material(s), wall_colour(pal, s), 19.0);
            let was = crate::oldtrade::weather(b, MAT_CONCRETE, top - 150.0);
            fr.cuboid(b, mid - 90.0, mid - 40.0, back + s.d * 0.5 - 30.0, back + s.d * 0.5 + 20.0, top + 4.0, top + 34.0, pale);
            b.grain = was;
        } else {
            crate::town::roof_on(b, fr, pal, s, wall_material(s));
        }
        // a band between the storeys, and the bay upstairs over the sea
        let up = s.level(1) + GROUND_UP;
        b.mat = MAT_PLAIN;
        let was = b.grain;
        if pal.rich {
            b.mat = MAT_CONCRETE;
            b.grain = crate::roompaint::foot_byte(s.base);
        }
        fr.cuboid(b, mid - half - 1.0, mid + half + 1.0, front - 1.0, front + 2.0, up - 8.0, up - 1.0, pale);
        let (w, low, high) = (80.0, s.level(1) + 34.0, s.level(1) + 94.0);
        fr.cuboid(b, mid - w, mid + w, front + 0.5, front + ORIEL, low - 6.0, low + 8.0, pale);
        fr.cuboid(b, mid - w - 6.0, mid + w + 6.0, front + 0.5, front + ORIEL + 6.0, high - 4.0, high + 6.0, dark);
        for u in [-w, -w * 0.34, w * 0.34, w - 5.0] {
            fr.cuboid(b, mid + u, mid + u + 5.0, front + ORIEL - 5.0, front + ORIEL, low + 8.0, high - 4.0, pale);
        }
        for u in [-w, w - 4.0] {
            fr.cuboid(b, mid + u, mid + u + 4.0, front + 0.5, front + ORIEL - 5.0, low + 8.0, low + 14.0, pale);
        }
        b.grain = was;
        if pal.rich {
            // boards over one of the bay's panes, what is left of a pipe, a meter box, posters
            b.mat = MAT_PLAIN;
            for (k, z) in [(0, low + 16.0), (1, low + 31.0), (2, low + 45.0)] {
                if !crate::upkeep::left(pal) {
                    break;
                }
                let o = front + ORIEL + 0.4 + 0.4 * k as f64;
                fr.cuboid(b, mid + w * 0.36, mid + w - 3.0, o - 0.4, o, z, z + 9.0 - k as f64, pal.hex(0x857d6c));
            }
            let walls = crate::walls::Walls::of(fr, s);
            crate::oldtrade::pipe(b, &walls, pal, 0, mid + half - 9.0, s.base, top - 2.0);
            crate::oldtrade::pipe(b, &walls, pal, 1, mid - half + 9.0, s.base, top - 2.0);
            crate::oldtrade::meter(b, &walls, pal, 0, mid - half + 26.0, floor + 40.0);
            crate::oldtrade::posters(b, &walls, pal, s, 0, mid - 62.0, floor + 30.0);
            crate::oldtrade::patch(b, &walls, pal, 1, mid + half * 0.45, floor + 20.0);
        }
        // ПОРТ on the front, and on the end toward the street
        let word = [18, 17, 19, 21];
        board(b, fr, pal, s, mid, front + 5.0, top + 10.0, 0.0, 1.0, 76.0, 28.0, &word, 0x24435c);
        board(b, fr, pal, s, mid - half, mid + front - s.d * 0.5, s.level(1) + 10.5, -1.0, 0.0, 80.0, 34.0, &word, 0x24435c); // (between the windows' frames)
        // the mast on the roof with its yard, and a vane
        b.mat = MAT_PLAIN;
        let (ma, mf) = (mid + 140.0, back + 90.0);
        fr.cuboid(b, ma - 4.0, ma + 4.0, mf - 4.0, mf + 4.0, top + 6.0, top + 190.0, dark);
        fr.cuboid(b, ma - 46.0, ma + 46.0, mf - 2.0, mf + 2.0, top + 150.0, top + 154.0, dark);
        fr.cuboid(b, ma - 26.0, ma + 26.0, mf - 1.5, mf + 1.5, top + 178.0, top + 181.0, dark);
    } else if s.civic == WAREHOUSE {
        // the roof: a deck of tar with a low coping, vents, a hatch
        let roof = top + ROOF;
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, mid - half, mid + half, back, front, top + 0.4, roof, pal.hex(0x55524d));
        let trim = if pal.rich { tin } else { pal.hex(0x6a4434) };
        let under = if pal.rich { top - 2.0 } else { top - 8.0 };
        for q in [[-half - 3.0, half + 3.0, -3.0, 0.0], [-half - 3.0, half + 3.0, s.d, s.d + 3.0], [half, half + 3.0, 0.0, s.d]] {
            fr.cuboid(b, mid + q[0], mid + q[1], back + q[2], back + q[3], under, roof + 4.0, trim);
        }
        // (no coping on the side one steps over from the containers)
        fr.cuboid(b, mid - half - 3.0, mid - half, back, front, under, roof - 0.6, trim);
        for n in 0..4 {
            let q = ROOF_BOXES[n];
            b.mat = if n == 3 { MAT_WOOD } else { MAT_SIDING };
            let was = b.grain;
            if pal.rich {
                b.grain = crate::roompaint::foot_byte(roof - 20.0);
            }
            cube(b, fr, wharf::block(s, q[0], q[1], q[2], q[3], roof, roof + q[4]), pal.hex(if n == 3 { if pal.rich { 0x8a8272 } else { 0x6e573c } } else { 0x8c8e8a }));
            b.grain = was;
        }
        // the sliding door's rail and its leaf, run right open
        let m = mid - half + LORRY[0];
        b.mat = MAT_PLAIN;
        fr.cuboid(b, m - LORRY[1] - 6.0, m + LORRY[1] + LEAF + 6.0, front - 1.0, front + 9.0, floor + LORRY[2] + 6.0, floor + LORRY[2] + 12.0, dark);
        let (u0, u1) = (m + LORRY[1] + 1.0, m + LORRY[1] + 1.0 + LEAF);
        b.mat = MAT_SIDING;
        let was = b.grain;
        if pal.rich {
            b.mat = MAT_TILE;
            b.grain = crate::roompaint::foot_byte(floor - 10.0);
        }
        fr.cuboid(b, u0, u1, front + 3.0, front + 7.0, floor + 1.0, floor + LORRY[2] + 4.0, pal.hex(if pal.rich { 0x819a8e } else { 0x4d6a62 }));
        b.grain = was;
        b.mat = MAT_PLAIN;
        for h in [floor + 10.0, floor + LORRY[2] - 14.0] {
            fr.cuboid(b, u0 + 4.0, u1 - 4.0, front + 7.0, front + 8.0, h, h + 7.0, dark);
        }
        text(b, fr, (u0 + u1) * 0.5, front + 8.4, floor + 74.0, 0.0, 1.0, &[42], 54.0, pale);
        // СКЛАД over the door, and its number on the end toward the street
        let word = [20, 13, 14, 3, 7];
        board(b, fr, pal, s, m, front, floor + LORRY[2] + 36.0, 0.0, 1.0, 74.0, 26.0, &word, 0x2e2a27);
        board(b, fr, pal, s, mid + half, back + s.d * 0.5, floor + 108.0, 1.0, 0.0, 34.0, 56.0, &[42], 0x2e2a27);
        if near {
            // downpipes
            b.mat = MAT_PLAIN;
            for u in [mid - half + 6.0, mid + half - 10.0] {
                fr.cuboid(b, u, u + 5.0, front + 0.5, front + 5.0, s.base, top, tin);
                fr.cuboid(b, u, u + 5.0, back - 5.0, back - 0.5, s.base, top, tin);
            }
            if pal.rich {
                let walls = crate::walls::Walls::of(fr, s);
                crate::oldtrade::meter(b, &walls, pal, 0, mid + half - 34.0, floor + 40.0);
                crate::oldtrade::blocked(b, &walls, pal, 1, mid + half * 0.55, floor + 34.0, 24.0, 34.0, false);
                let was = crate::oldtrade::weather(b, MAT_TILE, s.base);
                for (u, z) in [(mid - half * 0.62, 14.0), (mid + half * 0.08, 52.0)] {
                    walls.flat(b, 1, [u - 36.0, u + 30.0], [s.base + z, s.base + z + 52.0], 0.6, pal.hex(0x929a94));
                }
                b.grain = was;
            }
        }
    } else if s.civic == FISH_HALL {
        crate::town::roof_on(b, fr, pal, s, wall_material(s));
        // a blue dado of tiles round the foot of the front, the name over it, and on the end toward the street
        let word = [19, 30, 4, 3];
        b.mat = MAT_PLAIN;
        let blue = if pal.rich { 0x56727a } else { 0x2f6078 };
        board(b, fr, pal, s, mid - half + 240.0, front, top - 26.0, 0.0, 1.0, 88.0, 32.0, &word, blue);
        board(b, fr, pal, s, mid - half, back + s.d * 0.5, floor + 90.0, -1.0, 0.0, 80.0, 30.0, &word, blue);
        // two round vents on the ridge and the cold room's pipes on the far end
        let rh = wharf::rise(s).unwrap_or(70.0);
        b.mat = MAT_SIDING;
        let was = b.grain;
        if pal.rich {
            b.mat = MAT_CONCRETE;
            b.grain = crate::roompaint::foot_byte(top - 100.0);
        }
        for u in [-180.0, 120.0] {
            fr.cuboid(b, mid + u - 18.0, mid + u + 18.0, back + s.d * 0.5 - 18.0, back + s.d * 0.5 + 18.0, top + rh, top + rh + 34.0, pal.hex(0x8c8e8a));
            fr.cuboid(b, mid + u - 26.0, mid + u + 26.0, back + s.d * 0.5 - 26.0, back + s.d * 0.5 + 26.0, top + rh + 34.0, top + rh + 40.0, dark);
        }
        b.mat = MAT_SIDING;
        if pal.rich {
            b.mat = MAT_CONCRETE;
            b.grain = crate::roompaint::foot_byte(s.base);
        }
        fr.cuboid(b, mid + half + 0.5, mid + half + 34.0, back + 40.0, back + 120.0, s.base, s.base + 62.0, pal.hex(0x8c8e8a));
        b.grain = was;
        b.mat = MAT_PLAIN;
        for f in [back + 56.0, back + 96.0] {
            fr.cuboid(b, mid + half + 0.6, mid + half + 7.0, f, f + 7.0, s.base + 62.0, top - 14.0, dark);
        }
        if pal.rich && near {
            let walls = crate::walls::Walls::of(fr, s);
            crate::oldtrade::meter(b, &walls, pal, 0, mid + half - 30.0, floor + 40.0);
            crate::oldtrade::posters(b, &walls, pal, s, 0, mid - half + 291.0, floor + 26.0); // (between the door and the next window)
            crate::oldtrade::patch(b, &walls, pal, 1, mid - 150.0, floor + 30.0);
        }
    } else if s.civic == LIGHT_KEEPER {
        crate::town::roof_on(b, fr, pal, s, wall_material(s));
        // the chimney, a lamp by the door, a water butt and stacked wood
        b.mat = MAT_ROCK;
        fr.cuboid(b, mid - 110.0, mid - 76.0, back + 60.0, back + 96.0, top, top + 130.0, pal.hex(0x8b877e));
        b.mat = MAT_PLAIN;
        fr.cuboid(b, mid + 34.0, mid + 44.0, front + 0.5, front + 9.0, floor + 62.0, floor + 74.0, dark);
        b.mat = MAT_WOOD;
        fr.cuboid(b, mid + half + 1.0, mid + half + 31.0, front - 60.0, front - 30.0, s.base, s.base + 46.0, pal.hex(if pal.rich { 0x827a6a } else { 0x5d4a35 }));
        if near {
            for r in 0..4 {
                for n in 0..7 {
                    let (f, h) = (back + 90.0 + (n as f64) * 15.0, s.base + (r as f64) * 10.0);
                    fr.cuboid(b, mid - half - 24.0, mid - half - 1.0, f, f + 13.0, h, h + 9.0, pal.hex(match ((n + r) % 3 == 0, pal.rich) {
                        (true, false) => 0xa98a5e,
                        (false, false) => 0x7c6040,
                        (true, true) => 0x988a74,
                        (false, true) => 0x756a5a,
                    }));
                }
            }
        }
    }
    b.mat = MAT_PLAIN;
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let floor = s.base + GROUND_UP;
    let timber = pal.hex(0x6a5138);
    let dark = pal.hex(0x35302c);
    let at = |x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64| wharf::block(s, x0, x1, y0, y1, z0, z1);
    if s.civic == WAREHOUSE {
        // the gallery: boards on beams and posts, its rail, the stair up to it
        b.mat = MAT_WOOD | MAT_INDOOR;
        let deck = floor + GALLERY;
        cube(b, fr, at(GALLERY_FROM, s.w - OUTER_T, OUTER_T, s.d - OUTER_T, deck - 8.0, deck - 0.2), pal.hex(0x8a6f4d));
        cube(b, fr, at(GALLERY_FROM - 1.0, GALLERY_FROM + 9.0, OUTER_T, s.d - OUTER_T, deck - 18.0, deck - 8.0), timber);
        for y in [150.0, 300.0, 450.0] {
            cube(b, fr, at(GALLERY_FROM, GALLERY_FROM + 8.0, y, y + 8.0, floor, deck - 18.0), timber);
        }
        cube(b, fr, at(GALLERY_FROM, GALLERY_FROM + 4.0, 64.0, s.d - OUTER_T, deck + 27.0, deck + 30.0), timber);
        for n in 0..13 { // (a fourteenth would stand in the front wall)
            let y = 64.0 + (n as f64) * 36.0;
            cube(b, fr, at(GALLERY_FROM + 0.5, GALLERY_FROM + 3.5, y, y + 3.0, deck - 0.4, deck + 27.0), timber);
        }
        stairlooks::single(b, fr, s, pal, flight(s));
        b.mat = MAT_WOOD | MAT_INDOOR;
        // freight that was never loaded
        for n in 0..4 {
            let q = FREIGHT[n];
            let col = pal.hex(if n % 2 == 0 { 0x93774f } else { 0x7d6a4a });
            cube(b, fr, at(q[0], q[1], q[2], q[3], floor, floor + q[4] - 0.2), col);
            cube(b, fr, at(q[0] - 0.7, q[1] + 0.7, q[2] - 0.7, q[3] + 0.7, floor + q[4] - 6.0, floor + q[4] - 3.0), col.scaled(0.65));
        }
        // a floor of concrete, the lorry's way painted on it, and the beams under the roof with their lamps
        b.mat = MAT_PLAIN | MAT_INDOOR;
        cube(b, fr, at(OUTER_T, s.w - OUTER_T, OUTER_T, s.d - OUTER_T, floor - 1.0, floor + 0.6), pal.hex(0x8d8a82));
        b.mat = MAT_PLAIN | MAT_INDOOR;
        for x in [LORRY[0] - LORRY[1] + 4.0, LORRY[0] + LORRY[1] - 10.0] {
            cube(b, fr, at(x, x + 6.0, 130.0, s.d - OUTER_T, floor, floor + 1.2), pal.hex(0xb99b3a));
        }
        let ceil = s.top() - 1.0;
        b.mat = MAT_WOOD | MAT_INDOOR;
        for x in [200.0, 420.0, 620.0] {
            cube(b, fr, at(x - 6.0, x + 6.0, OUTER_T + 0.5, s.d - OUTER_T - 0.5, ceil - 16.0, ceil - 0.4), timber);
        }
        b.mat = MAT_PLAIN | MAT_INDOOR;
        for (x, y) in [(200.0, 280.0), (420.0, 280.0)] {
            cube(b, fr, at(x - 0.8, x + 0.8, y - 0.8, y + 0.8, ceil - 40.0, ceil - 16.0), dark);
            cube(b, fr, at(x - 12.0, x + 12.0, y - 12.0, y + 12.0, ceil - 48.0, ceil - 40.0), pal.hex(0x46574a));
        }
    } else if s.civic == HARBOUR_OFFICE {
        // the chart on its table, the radio on its desk, a clock that stopped
        let up = s.level(1) + GROUND_UP;
        b.mat = MAT_PLAIN | MAT_INDOOR;
        cube(b, fr, at(100.0, 180.0, 270.0, 314.0, up + 27.2, up + 27.8), pal.hex(0xe4dcc0));
        for (x, y, w, d) in [(110.0, 278.0, 24.0, 2.0), (134.0, 278.0, 2.0, 22.0), (134.0, 300.0, 34.0, 2.0), (150.0, 286.0, 12.0, 9.0)] {
            cube(b, fr, at(x, x + w, y, y + d, up + 27.9, up + 28.4), pal.hex(0x3d6f86));
        }
        cube(b, fr, at(48.0, 92.0, 20.0, 36.0, up + 26.2, up + 48.0), pal.hex(0x4a5248));
        for x in [56.0, 72.0] {
            cube(b, fr, at(x, x + 8.0, 36.2, 37.2, up + 34.0, up + 42.0), pal.hex(0xd8d4c4));
        }
        cube(b, fr, at(100.0, 101.5, 24.0, 25.5, up + 26.2, up + 46.0), dark);
        // tide tables on the wall behind the counter's clerk, and the clock over the door to the files
        cube(b, fr, at(190.0, 224.0, 188.5, 190.0, floor + 62.0, floor + 80.0), pal.hex(0xd8d4c4));
        cube(b, fr, at(192.0, 222.0, 190.2, 190.8, floor + 64.0, floor + 67.0), dark);
    } else if s.civic == FISH_HALL {
        // a tiled floor with a drain down it, rails with hooks in the cold room, baskets under the tables
        b.mat = MAT_TILE | MAT_INDOOR;
        cube(b, fr, at(OUTER_T, s.w - OUTER_T, OUTER_T, s.d - OUTER_T, floor - 1.0, floor + 0.6), pal.hex(0x9aa8a6));
        b.mat = MAT_PLAIN | MAT_INDOOR;
        cube(b, fr, at(226.0, 238.0, 40.0, s.d - 60.0, floor, floor + 1.2), dark);
        let ceil = s.top() - 1.0;
        for x in [540.0, 610.0] {
            cube(b, fr, at(x, x + 4.0, OUTER_T, 230.0, ceil - 14.0, ceil - 10.0), dark);
            for n in 0..6 {
                let y = 46.0 + (n as f64) * 30.0;
                cube(b, fr, at(x + 1.0, x + 3.0, y, y + 2.0, ceil - 34.0, ceil - 14.0), pal.hex(0x8c8e8a));
                if n % 2 == 0 {
                    cube(b, fr, at(x - 2.0, x + 6.0, y - 3.0, y + 5.0, ceil - 60.0, ceil - 34.0), pal.hex(0xaab4b6));
                }
            }
        }
        for (x, y) in [(160.0, 150.0), (340.0, 270.0)] {
            cube(b, fr, at(x - 24.0, x + 24.0, y - 12.0, y + 12.0, floor, floor + 12.0), pal.hex(0x3d6f86));
        }
        // fish still on one table
        for n in 0..6 {
            let x = 126.0 + (n as f64) * 13.0;
            cube(b, fr, at(x, x + 5.0, 260.0, 276.0, floor + 27.2, floor + 29.0), pal.hex(0xaab4b6));
        }
    }
    b.mat = MAT_PLAIN;
}

// What stands about the houses and stops people.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    let (mid, front, half) = (s.shift, s.front_b, s.w * 0.5);
    let back = front - s.d;
    let mut add = |a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, z1: f64, over: bool| {
        let mut o = Obstacle::new(KIND_STAND);
        let (x, y) = to_world(s, (a0 + a1) * 0.5, (f0 + f1) * 0.5);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = (a1 - a0) * 0.5;
        o.hv = (f1 - f0) * 0.5;
        o.z0 = z0;
        o.top = z1;
        o.rooftop = over;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    };
    if s.civic == HARBOUR_OFFICE {
        let top = s.top();
        add(mid - 86.0, mid + 86.0, front, front + ORIEL + 6.0, s.level(1) + 28.0, s.level(1) + 100.0, true);
        add(mid + 136.0, mid + 144.0, back + 86.0, back + 94.0, top, top + 190.0, true);
    } else if s.civic == WAREHOUSE {
        // the leaf of the sliding door
        let m = mid - half + LORRY[0];
        add(m + LORRY[1] + 1.0, m + LORRY[1] + 1.0 + LEAF, front, front + 8.0, s.base, s.base + GROUND_UP + LORRY[2], false);
    } else if s.civic == FISH_HALL {
        add(mid + half, mid + half + 34.0, back + 40.0, back + 120.0, s.base, s.base + 62.0, false);
    } else if s.civic == LIGHT_KEEPER {
        add(mid + half, mid + half + 31.0, front - 60.0, front - 30.0, s.base, s.base + 46.0, false);
        add(mid - half - 24.0, mid - half, back + 90.0, back + 195.0, s.base, s.base + 40.0, false);
        add(mid - 110.0, mid - 76.0, back + 60.0, back + 96.0, s.top(), s.top() + 130.0, true);
    }
}
