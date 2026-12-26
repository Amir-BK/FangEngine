// The same plan supplies real openings up close and window positions farther away.
use fang::batch::{Batch, MAT_CONCRETE, MAT_PLAIN, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::civic::{DINER, FIRE, FLATS, FUEL, POLICE, POWER, SCHOOL, SHOP};
use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};
use worldgen::furnish::{Piece, ARMCHAIR, BED, BOOKSHELF, CHAIR, PLANT, RUG, COUNTER, DESK, OF_SEED, TABLE, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, Stair, Wall, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW, FORM_HALF, FORM_STRAIGHT};
use crate::barn;
use crate::doors::FRONT_HALF;
use crate::flats;
use crate::gfx::Pal;
use crate::housewalk::INNER_T;
use crate::lodge;
use crate::wharf;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE};
use crate::premises;
use crate::shapes::{disc, link, quad_pts};
use crate::town::{Frame, HouseSpec};

pub const SERVICE: u8 = 10; // room kind, plus the building code. The lobby itself has no supplies.

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    if premises::is(s.civic) {
        return premises::spec(s);
    }
    if flats::is(s.civic) {
        return flats::spec(s);
    }
    if barn::is(s.civic) {
        return barn::spec(s);
    }
    if lodge::is(s.civic) {
        return lodge::spec(s);
    }
    if wharf::is(s.civic) {
        return wharf::spec(s);
    }
    if s.civic != 0 {
        s.storeys = if s.civic == WATCH { 5 } else if s.civic == BASE { 1 } else { 2 };
        s.wi = match s.civic {
            POLICE | LAB => 3,
            SCHOOL | FIRE | POWER => 2,
            _ => 1,
        };
        s.ri = match s.civic {
            FIRE | WATCH => 0,
            SCHOOL => 2,
            _ => 1,
        };
        s.pitched = false;
    }
    s
}

// Its walls, near and far: timber for a lookout, bare or painted concrete for the state's own compounds.
pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    match s.civic {
        WATCH => pal.hex(0x9a7850),
        PRISON => pal.hex(0xb9b5a6),
        BASE | crate::sites::GATEHOUSE => pal.hex(0xc3c1a2),
        crate::sites::STORE => pal.hex(0x80877c),
        SHOP | DINER | FUEL => premises::wall_colour(pal, s),
        FLATS => flats::wall_colour(pal, s),
        worldgen::civic::BARN => barn::wall_colour(pal, s),
        worldgen::civic::LODGE => lodge::wall_colour(pal, s),
        k if wharf::is(k) => wharf::wall_colour(pal, s),
        _ => pal.walls[s.wi],
    }
}

fn opening(f: &mut Floor, kind: u8, along: bool, at: f64, mid: f64, hw: f64, a: i32, b: i32) {
    f.openings.push(Opening { kind: kind, along_i: along, at: at, from: mid - hw, to: mid + hw, a: a, b: b });
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    if premises::is(s.civic) {
        return premises::plan(s);
    }
    if flats::is(s.civic) {
        return flats::plan(s);
    }
    if barn::is(s.civic) {
        return barn::plan(s);
    }
    if lodge::is(s.civic) {
        return lodge::plan(s);
    }
    if wharf::is(s.civic) {
        return wharf::plan(s);
    }
    let watch = s.civic == WATCH;
    let mut p = HousePlan { cw: if watch { 12 } else { 24 }, ch: 16, floors: Vec::new() };
    let w = p.cw as f64;
    for k in 0..s.storeys {
        let mut f = Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() };
        let mut hall = Room { kind: SERVICE, rects: Vec::new() };
        if k == 0 {
            opening(&mut f, OPEN_FRONT, true, 16.0, w * 0.5, 21.0 * w / s.w, 0, -1);
        }
        if watch {
            hall.rects.push([0.0, 0.0, w, 16.0]);
            if k == s.storeys - 1 {
                hall.kind += WATCH;
            } else {
                // up along the left wall and back: the same corner on every storey, and the rest of it floor
                f.stairs.push(Stair { rect: [0.0, 0.0, 112.0 * w / s.w, 9.0], up: 0, form: FORM_HALF });
            }
            f.rooms.push(hall);
            for side in [0.0, 1.0] {
                let hw = if k == s.storeys - 1 { 4.4 } else { 1.5 };
                opening(&mut f, OPEN_WINDOW, false, side * w, 8.0, hw, 0, -1);
                if k > 0 {
                    opening(&mut f, OPEN_WINDOW, true, side * 16.0, 6.0, hw, 0, -1);
                }
            }
        } else {
            // A stair hall and four rooms, each opening onto a landing.
            hall.rects.push([8.5, 0.0, 14.5, 16.0]);
            f.rooms.push(hall);
            if k == 0 {
                opening(&mut f, OPEN_BACK, true, 0.0, 12.0, 21.0 * w / s.w, -1, 0);
                if s.storeys > 1 {
                    // two lanes and a landing, where the hall leaves a way past them to the back door
                    let cell = s.w / w;
                    let wide = (6.0 * cell - INNER_T - 46.0).min(104.0);
                    if wide >= 88.0 {
                        f.stairs.push(Stair { rect: [9.0, 4.4, 9.0 + (INNER_T * 0.5 + wide) / cell, 11.2], up: 0, form: FORM_HALF });
                    } else {
                        f.stairs.push(Stair { rect: [9.5, 4.8, 12.0, 11.2], up: 0, form: FORM_STRAIGHT });
                    }
                }
            } else {
                opening(&mut f, OPEN_WINDOW, true, 0.0, 12.0, 1.5, -1, 0);
            }
            for wing in 0..2 {
                let x = wing as f64 * 15.0;
                let edge = if wing == 0 { 9.0 } else { 15.0 };
                f.walls.push(Wall { along_i: false, outer: false, at: edge, from: 0.0, to: 16.0 });
                f.walls.push(Wall { along_i: true, outer: false, at: 8.0, from: x, to: x + 9.0 });
                for row in 0..2 {
                    let y = row as f64 * 8.0;
                    let n = f.rooms.len() as i32;
                    f.rooms.push(Room { kind: SERVICE + s.civic, rects: vec![[(x - 0.5).max(0.0), (y - 0.5).max(0.0), if wing == 0 { 8.5 } else { w }, if row == 0 { 7.5 } else { 16.0 }]] });
                    opening(&mut f, OPEN_INNER, false, edge, if row == 0 { 2.8 } else { 13.2 }, 21.0 * 16.0 / s.d, n, 0);
                    opening(&mut f, OPEN_WINDOW, false, wing as f64 * w, y + 4.0, 1.4, n, -1);
                    if row == 1 && k == 0 && s.civic == FIRE {
                        continue; // closed engine shutters
                    }
                    for col in 0..3 {
                        opening(&mut f, OPEN_WINDOW, true, y * 2.0, x + 1.65 + col as f64 * 2.85, if s.civic == SCHOOL { 1.12 } else { 0.91 }, n, -1);
                    }
                }
            }
        }
        p.floors.push(f);
    }
    p
}

// The inner third of each wing stays clear for the door leaf and circulation.
pub fn furnish(s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    if premises::is(s.civic) {
        premises::furnish(s, seed, room, out);
        return;
    }
    if barn::is(s.civic) {
        barn::furnish(s, seed, room, out);
        return;
    }
    let add = |out: &mut Vec<Piece>, kind, x, y, hx, hy, h, turn| {
        out.push(Piece { kind: kind, floor: floor, room: room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: h, turn: turn, blocks: true, house: seed, tint: mix(seed, out.len() as u32), state: OF_SEED });
    };
    if s.civic == WATCH {
        if floor == 4 {
            add(out, DESK, 164.0, 132.0, 13.0, 34.0, 26.0, 3);
        }
        return;
    }
    if room == 0 {
        return;
    }
    let left = room <= 2;
    let rear = room % 2 == 1;
    let x = |a: f64| if left { a } else { s.w - a };
    let y = |f: f64| if rear { s.d * 0.5 - f } else { s.d * 0.5 + f };
    let turn = if rear { 2 } else { 0 };
    if s.civic == SCHOOL {
        add(out, BOOKSHELF, x(45.0), y(15.0), 24.0, 7.0, 55.0, turn);
        for a in [48.0, 113.0] {
            for f in [53.0, 116.0] {
                add(out, TABLE, x(a), y(f), 22.0, 10.0, 24.0, turn);
                add(out, CHAIR, x(a), y(f + 21.0), 8.0, 8.0, 31.0, 2 - turn);
            }
        }
    } else if s.civic == PRISON || s.civic == BASE {
        add(out, WARDROBE, x(121.0), y(19.0), 22.0, 11.0, 60.0, turn);
        for f in [35.0, 128.0] {
            add(out, BED, x(56.0), y(f), 34.0, 17.0, 19.0, 1);
        }
    } else {
        if s.civic == POLICE {
            // files along the wall; upstairs, to the front, the guard sleeps
            add(out, BOOKSHELF, x(114.0), y(15.0), 24.0, 7.0, 56.0, turn);
            add(out, PLANT, x(20.0), y(20.0), 7.0, 7.0, 30.0, turn);
            if floor > 0 && !rear {
                add(out, WARDROBE, x(62.0), y(19.0), 23.0, 11.0, 62.0, turn);
                for a in [40.0, 100.0] {
                    add(out, BED, x(a), y(110.0), 17.0, 34.0, 19.0, turn);
                }
                return;
            }
            add(out, ARMCHAIR, x(30.0), y(62.0), 15.0, 14.0, 28.0, turn);
            out.push(Piece { kind: RUG, floor: floor, room: room, x: x(88.0), y: y(104.0), hx: 46.0, hy: 32.0, base: 0.0, height: 1.0, turn: turn, blocks: false, house: seed, tint: mix(seed, 77 + room as u32), state: 0 });
        }
        add(out, WARDROBE, x(if s.civic == POLICE { 62.0 } else { 48.0 }), y(19.0), 23.0, 11.0, 62.0, turn);
        let lab = s.civic == LAB || s.civic == POWER || s.civic == NUCLEAR;
        add(out, if lab { COUNTER } else { DESK }, x(85.0), y(99.0), 40.0, 13.0, 26.0, turn);
        if lab {
            add(out, COUNTER, x(113.0), y(21.0), 34.0, 13.0, 27.0, turn);
        } else {
            add(out, CHAIR, x(85.0), y(125.0), 10.0, 10.0, 33.0, turn);
        }
    }
}

pub fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    if premises::is(s.civic) {
        premises::closed(b, fr, pal, s, near, ajar);
        return;
    }
    if flats::is(s.civic) {
        flats::closed(b, fr, pal, s, near, ajar);
        return;
    }
    if barn::is(s.civic) {
        barn::closed(b, fr, pal, s, near, ajar);
        return;
    }
    if lodge::is(s.civic) {
        lodge::closed(b, fr, pal, s, near, ajar);
        return;
    }
    if wharf::is(s.civic) {
        wharf::closed(b, fr, pal, s, near, ajar);
        return;
    }
    let p = plan(s);
    for k in 0..p.floors.len() {
        let holes = &p.floors[k].openings;
        for j in 0..holes.len() {
            let o = holes[j];
            if o.kind == OPEN_INNER {
                continue;
            }
            if o.kind != OPEN_WINDOW {
                let f = if o.kind == OPEN_FRONT { s.front_b } else { s.front_b - s.d };
                b.mat = if ajar && o.kind == OPEN_FRONT { MAT_PLAIN } else { MAT_WOOD };
                let col = if ajar && o.kind == OPEN_FRONT { pal.hex(0x252524) } else { pal.door };
                // the leaf the open house hangs there (interior.rs)
                let (u, hw) = (s.shift, FRONT_HALF - 1.0);
                fr.cuboid(b, u - hw, u + hw, f - 3.0, f + 3.0, s.base + 18.5, s.base + 17.0 + s.door_h(), col);
                continue;
            }
            let (side, start, scale) = if o.along_i {
                (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5, s.w / p.cw as f64)
            } else {
                (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d, s.d / p.ch as f64)
            };
            let u = start + (o.from + o.to) * scale * 0.5;
            crate::town::rich_window(b, fr, pal, s, side, u, s.level(k as i32) + 44.0, (o.to - o.from) * scale * 0.5, 38.0, near);
        }
    }
}

// Enamel placards. Five rows per letter, read from outside (positive a is left).
// П О Ж А Р Н Я М И Л Ц Ш К Т Э Б З В С Д У Ы Ф Е
pub(crate) const FUEL_WORD: [usize; 3] = [3, 16, 18];

fn glyph_width(i: usize) -> usize {
    if i == 2 || i == 7 || i == 11 || i == 19 || i == 21 || i == 22 { 5 } else if i == 8 || i == 10 { 4 } else { 3 }
}

// The columns a word takes: its letters' and one between two.
fn word_width(word: &[usize]) -> i32 {
    let mut count: i32 = -1;
    for j in 0..word.len() {
        count += glyph_width(word[j]) as i32 + 1;
    }
    count
}

// A word on a face at `f`, its middle at `a`, the foot of its letters 4.5 above z, a dot `step` wide. `dir` 1: on a face to the front,
// -1: on one to the back.
pub(crate) fn letters(b: &mut Batch, fr: &Frame, pal: &Pal, word: &[usize], a: f64, f: f64, z: f64, step: f64, dir: f64) {
    let glyphs = [[7,5,5,5,5], [7,5,5,5,7], [21,21,14,21,21], [2,5,7,5,5], [7,5,7,4,4],
        [5,5,7,5,5], [7,5,7,3,5], [17,27,21,17,17], [9,11,13,9,9], [3,5,5,5,5],
        [10,10,10,15,1], [21,21,21,21,31], [5,5,6,5,5], [7,2,2,2,2], [6,1,7,1,6],
        [7,4,7,5,7], [6,1,2,1,6], [6,5,6,5,6], [7,4,4,4,7], [14,10,10,31,17], [5,5,3,1,6],
        [17,17,29,21,29], [14,21,21,14,4], [7,4,7,4,7]];
    let w = word_width(word) as f64 * step * 0.5;
    let mut left = a + w;
    for j in 0..word.len() {
        let id = word[j];
        for row in 0..5 {
            let bottom = z + 4.5 + (4 - row) as f64 * step;
            let bits = glyphs[id][row];
            for col in 0..glyph_width(id) {
                if bits & (1 << col) == 0 {
                    continue;
                }
                let x = left - (glyph_width(id) - col) as f64 * step;
                let p = |u: f64, h| fr.at(if dir > 0.0 { u } else { 2.0 * a - u }, f + 0.6 * dir, h);
                quad_pts(b, p(x,bottom), p(x+step,bottom), p(x+step,bottom+step), p(x,bottom+step), fr.at(a,f,z), pal.hex(0xffefca));
            }
        }
        left -= (glyph_width(id) + 1) as f64 * step;
    }
}

pub(crate) fn sign(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, paint: u32) {
    let word = match s.civic {
        POLICE => vec![7,8,9,8,10,8,6],
        FIRE => vec![0,1,2,3,4,5,3,6],
        SCHOOL => vec![11,12,1,9,3],
        POWER => vec![13,14,10],
        NUCLEAR => vec![3,14,18],
        LAB => vec![9,3,15],
        BASE => vec![15,3,16,3],
        SHOP => vec![0,4,1,19,20,12,13,21],
        DINER => vec![12,3,22,23],
        FUEL => FUEL_WORD.to_vec(),
        _ => vec![16,1,5,3],
    };
    let a = s.shift;
    let (f, z) = if premises::is(s.civic) { (s.front_b + 9.0, s.base + premises::fascia(s.civic) + 0.5) } else { (s.front_b + 14.0, s.base + 106.0) };
    let step = 4.2;
    let w = word_width(&word) as f64 * step * 0.5;
    fr.cuboid(b, a - w - 8.0, a + w + 8.0, f - 15.0, f, z, z + 30.0, pal.hex(paint));
    letters(b, fr, pal, &word, a, f, z, step, 1.0);
}

pub fn rooftop_collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if s.civic != POWER && s.civic != FIRE && s.civic != POLICE && s.civic != LAB {
        return;
    }
    let (x, y) = crate::housewalk::to_world(s, s.shift + s.w * 0.31, s.front_b - s.d * 0.7);
    let roof = s.top();
    let (r,h) = match s.civic {
        POWER => (39.0, 550.0),
        FIRE => (68.0, 230.0),
        _ => (5.0, 215.0),
    };
    let mut o = Obstacle::circle(if s.civic == FIRE { KIND_BOX } else { KIND_POLE }, x, y, r, roof, roof + h);
    o.rooftop = true;
    o.hv = r;
    o.ux = -s.fy;
    o.uy = s.fx;
    obs.push(o);
}

pub fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    if premises::is(s.civic) {
        premises::exterior(b, fr, pal, s, near);
        return;
    }
    if flats::is(s.civic) {
        flats::exterior(b, fr, pal, s, near);
        return;
    }
    if barn::is(s.civic) {
        barn::exterior(b, fr, pal, s, near);
        return;
    }
    if lodge::is(s.civic) {
        lodge::exterior(b, fr, pal, s, near);
        return;
    }
    if wharf::is(s.civic) {
        wharf::exterior(b, fr, pal, s, near);
        return;
    }
    let paint = match s.civic {
        POWER | NUCLEAR => 0x8d4732,
        FIRE => 0xad3127,
        SCHOOL => 0x267770,
        POLICE => 0x244675,
        LAB => 0x267386,
        BASE => 0x4c5841,
        WATCH => 0x91391c,
        _ => 0x515452,
    };
    let accent = pal.hex(paint);
    let dark = pal.hex(0x343d40);
    let chalk = pal.hex(0xd4d1bb);
    let a = s.shift;
    let f = s.front_b;
    let z = s.base;
    let w = s.w * 0.5;
    let roof = s.top();
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a-w-7.0, a+w+7.0, f-s.d-7.0, f+7.0, roof, roof+6.0, pal.roofs[s.ri]);
    // Precast floor bands and exposed end columns.
    for k in 0..s.storeys {
        let h = s.level(k);
        let col = if k == 0 || s.civic == WATCH { accent } else { chalk };
        for side in [-1.0, 1.0] {
            let x = a + side * w;
            fr.cuboid(b, x-2.0, x+2.0, f-s.d, f, h+18.0, h+34.0, col);
            let u = if k == 0 { 28.0 } else { 0.0 };
            let lo = if side < 0.0 { a-w } else { a+u };
            let hi = if side < 0.0 { a-u } else { a+w };
            for edge in [f-s.d, f] {
                fr.cuboid(b, lo, hi, edge-2.0, edge+2.0, h+18.0, h+34.0, col);
            }
        }
    }
    for side in [-1.0, 1.0] {
        let x = a + (w - 6.0) * side;
        fr.cuboid(b, x-8.6, x+8.6, f-4.0, f+7.0, z+12.0, roof, accent); // (0.6 past the bands on the ends)
    }
    if s.civic == WATCH {
        fr.cuboid(b, a-w-23.0, a+w+23.0, f-s.d-23.0, f+23.0, roof-3.0, roof+9.0, accent);
        for k in 0..4 {
            let h = s.level(k);
            for side in [-1.0, 1.0] {
                let x = a + side * w;
                link(b, fr.at(x, f+7.0, h+2.0), fr.at(a+side*34.0, f+7.0, h+88.0), 4.0, 4.0, dark);
            }
        }
        return;
    }
    b.mat = MAT_PLAIN;
    fr.cuboid(b, a-66.0, a+66.0, f-1.0, f+54.0, z+95.0, z+104.0, accent);
    if s.storeys > 1 {
        fr.cuboid(b, a-55.0, a+55.0, f-1.0, f+6.0, z+102.0, roof+14.0, accent);
    }
    if near {
        sign(b, fr, pal, s, paint);
    }
    let x = a + s.w * 0.31;
    let v = f - s.d * 0.7;
    let p = |h| fr.at(x, v, roof + h);
    if s.civic == FIRE {
        // Hose drying tower, clerestory and the pair of ribbed folding doors.
        fr.cuboid(b, x-68.0, x+68.0, v-68.0, v+68.0, roof+3.0, roof+219.0, chalk); // (it stands in the roof's slab)
        fr.cuboid(b, x-70.0, x+70.0, v-70.0, v+70.0, roof+162.0, roof+201.0, dark);
        fr.cuboid(b, x-79.0, x+79.0, v-79.0, v+79.0, roof+216.0, roof+230.0, accent);
        for k in 0..4 {
            let h = roof + 15.0 + k as f64 * 37.0;
            fr.cuboid(b, x-23.0, x+23.0, v+67.0, v+71.0, h, h+22.0, dark);
        }
        for side in [-1.0, 1.0] {
            let u = a + side * s.w * 0.31;
            fr.cuboid(b, u-81.0, u+81.0, f, f+6.0, z+5.0, z+119.0, dark);
            for i in 0..4 {
                let q = u-76.0+i as f64*38.0;
                fr.cuboid(b, q, q+36.0, f+5.0, f+9.0, z+7.0, z+114.0, accent);
                fr.cuboid(b, q+3.0, q+33.0, f+8.0, f+11.0, z+65.0, z+89.0, dark);
                fr.cuboid(b, q+0.5, q+35.5, f+8.0, f+10.0, z+42.0, z+49.0, chalk);
            }
        }
    } else if s.civic == POWER {
        for i in 0..7 {
            let h = i as f64 * 78.0;
            let r = 39.0 - i as f32 * 2.4;
            link(b, p(h), p(h+78.0), r, r-2.4, if i % 2 == 0 { accent } else { chalk });
        }
        link(b, p(546.0), p(550.0), 24.0, 24.0, dark);
        // Transformer fins and three porcelain bushings per bank.
        for i in 0..3 {
            let q = a - w * 0.66 + i as f64 * 92.0;
            let d = f - s.d * 0.4;
            fr.cuboid(b, q-35.0, q+35.0, d-47.0, d+47.0, roof+5.0, roof+67.0, dark);
            for k in 0..6 {
                let u = q - 30.0 + k as f64 * 11.0;
                fr.cuboid(b, u, u+4.0, d+44.0, d+57.0, roof+12.0, roof+58.0, pal.hex(0x65716b));
            }
            for j in 0..3 {
                let u = q-20.0+j as f64*20.0;
                link(b, fr.at(u,d,roof+66.0), fr.at(u,d,roof+98.0), 6.0, 3.0, chalk);
            }
        }
    } else if s.civic == POLICE || s.civic == LAB {
        link(b, p(6.0), p(215.0), 5.0, 2.0, dark);
        for i in 0..4 {
            let h = roof + 130.0 + i as f64 * 22.0;
            link(b, fr.at(x-27.0,v,h), fr.at(x+27.0,v,h), 1.8, 1.8, dark);
        }
    } else if s.civic == SCHOOL {
        // A clock over the entrance, set into the coloured stair bay.
        let centre = |u,h| fr.at(a+u, f+10.0, z+158.0+h);
        let across = (fr.at(a+100.0,f,z) - fr.at(a,f,z)).normalized();
        disc(b, fr.at(a,f+8.0,z+158.0), across, Vec3::new(0.0,1.0,0.0), fr.at(a,f,z+158.0), 23.0, dark);
        disc(b, fr.at(a,f+9.0,z+158.0), across, Vec3::new(0.0,1.0,0.0), fr.at(a,f,z+158.0), 20.0, chalk);
        link(b, centre(0.0,0.0), centre(0.0,14.0), 1.7, 1.7, dark);
        link(b, centre(0.0,0.0), centre(9.0,-4.0), 1.7, 1.7, dark);
    }
    if near && (s.civic == POLICE || s.civic == PRISON) {
        b.mat = MAT_PLAIN;
        for wing in [-1.0, 1.0] {
            for col in -1..2 {
                let u = a + wing * (7.5 + col as f64 * 2.85) * s.w / 24.0;
                for j in -2..3 {
                    let q = u + j as f64 * s.w / 72.0;
                    fr.cuboid(b, q-1.0, q+1.0, f+6.0, f+8.0, z+40.0, z+86.0, dark);
                }
                fr.cuboid(b, u-0.045*s.w, u+0.045*s.w, f+5.0, f+7.4, z+60.0, z+63.0, dark); // (past the end column's face at 7)
            }
        }
    }
}
