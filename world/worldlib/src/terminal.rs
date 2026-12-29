// terminal - the ferry's two terminals (docs/design/landmarks.md, "The ferry"), houses of wharf.rs: a low hall with a glass front to the water,
// a ticket office behind its window, a kiosk's store and a lavatory, with rows of seats and luggage that nobody came back for.
//
// Places are the plan's, in units: x along the front from the end toward land to the one toward the water (the front looks at the lane), y from
// the back wall, by the walkway, to the front.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_PLASTER, MAT_SHINGLE};
use fang::color::Color;
use fang::math::Vec3;
use survival::item::{self, ItemId};
use worldgen::civic::TERMINAL;
use worldgen::furnish::{Piece, BASIN, BOOKSHELF, CHAIR, COUNTER, DESK, FRIDGE, TOILET, WARDROBE};
use worldgen::houseplan::{HousePlan, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::housewalk::{Block, HouseWalk, GROUND_UP};
use crate::obstacle::Obstacle;
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, block, piece, Make, CELL};

pub const HALL: u8 = SERVICE + TERMINAL; // the waiting room, then the ticket office, the kiosk's store and the lavatory
pub const TICKETS: u8 = SERVICE + 95;
pub const KIOSK: u8 = SERVICE + 96;
pub const LAVATORY: u8 = SERVICE + 97;

const SILL: f64 = 44.0;
const GLASS: f64 = 38.0;
const INNER: f64 = 152.0; // the wall between the hall and the small rooms
const DOORS: f64 = 208.0; // the front door's and the back one's middle

// Letters of cyrillic.rs: ПАРОМ, КАССА, КИОСК; a figure d is 35 + d, the point 45.
const PAROM: [u8; 5] = [18, 3, 19, 17, 15];
const KASSA: [u8; 5] = [13, 3, 20, 20, 3];
const KIOSK_WORD: [u8; 5] = [13, 11, 17, 20, 13];
const HOURS: [[u8; 5]; 4] = [[35, 42, 45, 35, 35], [36, 35, 45, 38, 35], [36, 39, 45, 35, 35], [36, 43, 45, 38, 35]];

// Luggage left in the hall: x, y, half its length and width, its height.
const LUGGAGE: [[f64; 5]; 5] = [[252.0, 66.0, 7.0, 13.0, 20.0], [266.0, 92.0, 12.0, 6.0, 14.0], [470.0, 190.0, 8.0, 15.0, 17.0], [256.0, 318.0, 14.0, 7.0, 22.0], [344.0, 152.0, 9.0, 9.0, 11.0]];

pub fn is(civic: u8) -> bool {
    civic == TERMINAL
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 1;
    s.pitched = false;
    s
}

pub fn storey(_civic: u8) -> Option<f64> {
    None
}

pub fn wall_colour(pal: &Pal, _s: &HouseSpec) -> Color {
    pal.hex(if pal.rich { 0xaca796 } else { 0xb9b4a2 })
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    MAT_PLASTER
}

pub fn rise(_s: &HouseSpec) -> Option<f64> {
    None
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    let mut m = Make::new();
    m.room(HALL, vec![[9.0, 0.0, w, h]]);
    m.room(TICKETS, vec![[0.0, 0.0, 9.0, 8.0]]);
    m.room(LAVATORY, vec![[0.0, 8.0, 9.0, 14.0]]);
    m.room(KIOSK, vec![[0.0, 14.0, 9.0, h]]);
    m.wall(false, 9.5, 0.0, h);
    m.wall(true, 8.5, 0.0, 9.5);
    m.wall(true, 14.5, 0.0, 9.5);
    m.hole(OPEN_INNER, false, 9.5, 36.0, 21.0, 1, 0);
    m.hole(OPEN_INNER, false, 9.5, 190.0, 21.0, 2, 0);
    m.hole(OPEN_INNER, false, 9.5, 292.0, 21.0, 3, 0);
    m.hole(OPEN_FRONT, true, h, DOORS, 21.0, 0, -1);
    m.hole(OPEN_BACK, true, 0.0, DOORS, 21.0, 0, -1);
    // the glass to the water, and along both sides of the hall's far end
    for y in [66.0, 176.0, 286.0] {
        m.hole(OPEN_WINDOW, false, w, y, 46.0, 0, -1);
    }
    for x in [300.0, 388.0, 460.0] {
        m.hole(OPEN_WINDOW, true, 0.0, x, 34.0, 0, -1);
        m.hole(OPEN_WINDOW, true, h, x, 34.0, 0, -1);
    }
    m.hole(OPEN_WINDOW, true, 0.0, 72.0, 22.0, 1, -1);
    m.hole(OPEN_WINDOW, true, h, 72.0, 22.0, 3, -1);
    HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
}

// Rows of seats that look out to the water, lockers by the office wall (clear of the ticket window); a desk and files behind the ticket window; the kiosk's counter and
// shelves; the lavatory's two.
pub fn furnish(_plan: &HousePlan, _s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let mut add = |kind: u8, x: f64, y: f64, size: [f64; 3], turn: u8| piece(seed, floor, room, kind, x, y, size, turn, out);
    if room == 0 {
        for (k, x) in [312.0, 372.0, 432.0].iter().enumerate() {
            for n in 0..4 {
                // a seat or two are gone
                if (k * 4 + n + (seed % 7) as usize) % 9 != 4 {
                    add(CHAIR, *x, 66.0 + 22.0 * (n as f64), [17.0, 17.0, 30.0], 1);
                }
                add(CHAIR, *x, 222.0 + 22.0 * (n as f64), [17.0, 17.0, 30.0], 1);
            }
        }
        add(WARDROBE, INNER + 14.0, 236.0, [38.0, 20.0, 62.0], 1);
    } else if room == 1 {
        add(DESK, 130.0, 94.0, [46.0, 24.0, 30.0], 3);
        add(CHAIR, 102.0, 94.0, [15.0, 15.0, 30.0], 1);
        add(BOOKSHELF, 31.0, 19.0, [34.0, 12.0, 60.0], 0);
        add(WARDROBE, 22.0, 82.0, [38.0, 20.0, 62.0], 1);
    } else if room == 2 {
        add(TOILET, 26.0, 158.0, [17.0, 24.0, 25.0], 1);
        add(BASIN, 24.0, 210.0, [22.0, 18.0, 34.0], 1);
    } else {
        add(COUNTER, 90.0, 292.0, [50.0, 22.0, 27.0], 1);
        add(BOOKSHELF, 19.0, 262.0, [44.0, 12.0, 60.0], 1);
        add(BOOKSHELF, 19.0, 314.0, [44.0, 12.0, 60.0], 1);
        add(FRIDGE, 128.0, 328.0, [24.0, 20.0, 56.0], 2);
    }
}

// The luggage and the ticket window's shelf.
fn standing(s: &HouseSpec) -> [Block; 6] {
    let floor = s.base + GROUND_UP;
    let of = |k: usize| {
        let l = LUGGAGE[k];
        block(s, l[0] - l[2], l[0] + l[2], l[1] - l[3], l[1] + l[3], floor, floor + l[4])
    };
    [of(0), of(1), of(2), of(3), of(4), block(s, INNER + 3.0, INNER + 9.0, 100.0, 136.0, floor, floor + 34.0)]
}

pub fn fit(h: &mut HouseWalk) {
    let s = h.spec;
    for b in standing(&s) {
        h.pieces.push(b);
    }
}

// Letters on an inner face that looks toward the water, their middle at (x, y) of the plan.
fn words(b: &mut Batch, fr: &Frame, s: &HouseSpec, x: f64, y: f64, z: f64, ids: &[u8], wide: f64, high: f64, col: Color) {
    let q = block(s, x, x, y, y, z, z);
    let zero = fr.at(0.0, 0.0, 0.0);
    let (along, out) = (fr.at(100.0, 0.0, 0.0) - zero, fr.at(0.0, 100.0, 0.0) - zero);
    cyrillic::add_text(b, fr.at(q.a0, q.f0, z), out, Vec3::new(0.0, 1.0, 0.0), along, ids, (wide * 0.01) as f32, (high * 0.01) as f32, (high * 0.0008) as f32, col);
}

fn panel(b: &mut Batch, fr: &Frame, s: &HouseSpec, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, col: Color) {
    let q = block(s, x0, x1, y0, y1, z0, z1);
    fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, col);
}

// The ticket window with its bars, the signs, the board with the times and the luggage.
pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let floor = s.base + GROUND_UP;
    let (dark, wood, brass, white, board) = (pal.hex(0x1f2427), pal.hex(0x6b4a30), pal.hex(0xa89058), pal.hex(0xd6d2c2), pal.hex(0x2f4658));
    let x = INNER + 3.0;
    b.mat = MAT_PLAIN | MAT_INDOOR;
    panel(b, fr, s, x, x + 1.0, 102.0, 134.0, floor + 34.0, floor + 62.0, dark);
    for k in 0..4 {
        let y = 106.0 + 8.0 * (k as f64);
        panel(b, fr, s, x + 1.6, x + 2.8, y, y + 1.2, floor + 34.0, floor + 62.0, brass);
    }
    panel(b, fr, s, x, x + 6.0, 100.0, 136.0, floor + 30.0, floor + 34.0, wood);
    panel(b, fr, s, x, x + 3.0, 100.0, 136.0, floor + 62.0, floor + 66.0, wood);
    words(b, fr, s, x + 0.8, 118.0, floor + 73.0, &KASSA, 40.0, 9.0, board);
    words(b, fr, s, x + 0.8, 292.0, floor + 77.0, &KIOSK_WORD, 40.0, 7.0, board);
    // the times, beside the window
    panel(b, fr, s, x, x + 1.0, 139.0, 167.0, floor + 28.0, floor + 68.0, board);
    for (k, row) in HOURS.iter().enumerate() {
        words(b, fr, s, x + 1.6, 153.0, floor + 61.0 - 8.5 * (k as f64), row, 24.0, 5.5, white);
    }
    let colours: [u32; 5] = [0x7a4636, 0x4d6046, 0x3d4a63, 0x8a7a52, 0x5a3a48];
    let q = standing(s);
    for k in 0..5 {
        let c = pal.hex(colours[k]);
        let l = q[k];
        b.mat = MAT_PLAIN | MAT_INDOOR;
        fr.cuboid(b, l.a0, l.a1, l.f0, l.f1, floor + 0.6, l.z1, c);
        // a strap round it and a handle
        let mid = (l.a0 + l.a1) * 0.5;
        fr.cuboid(b, mid - 1.5, mid + 1.5, l.f0 - 0.6, l.f1 + 0.6, floor + 0.9, l.z1 + 0.6, c.scaled(0.55));
        let fm = (l.f0 + l.f1) * 0.5;
        fr.cuboid(b, mid - 4.0, mid + 4.0, fm - 1.0, fm + 1.0, l.z1 + 0.6, l.z1 + 3.0, dark);
    }
    b.mat = MAT_PLAIN;
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    wharf::closed_as(b, fr, pal, s, &plan(s), SILL, GLASS, near, ajar);
}

// The roof, the board with ПАРОМ over the front door, the eaves that stand out along the glass end.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    if pal.rich {
        weathered_exterior(b, fr, pal, s, near);
        return;
    }
    crate::town::roof_on(b, fr, pal, s, wall_material(s));
    let (board, white) = (pal.hex(0x2f4658), pal.hex(0xd6d2c2));
    let (start, f, top) = (s.shift - s.w * 0.5, s.front_b, s.top());
    b.mat = MAT_PLAIN;
    // a band under the roof, all round the hall's glass end
    let trim = pal.hex(0x4a6272);
    fr.cuboid(b, start + s.w, start + s.w + 14.0, f - s.d - 8.0, f + 8.0, top - 12.0, top - 6.0, trim);
    fr.cuboid(b, start + CELL * 17.0, start + s.w, f, f + 8.0, top - 12.0, top - 6.0, trim);
    fr.cuboid(b, start + DOORS - 54.0, start + DOORS + 54.0, f + 8.6, f + 11.0, top - 6.0, top + 24.0, board);
    let zero = fr.at(0.0, 0.0, 0.0);
    let (along, out) = (fr.at(100.0, 0.0, 0.0) - zero, fr.at(0.0, 100.0, 0.0) - zero);
    cyrillic::add_text(b, fr.at(start + DOORS, f + 11.8, top + 9.0), along * -1.0, Vec3::new(0.0, 1.0, 0.0), out, &PAROM, 0.96, 0.2, 0.017, white);
    if near {
        // a drain pipe and its stain
        fr.cuboid(b, start + 6.0, start + 10.0, f + 0.5, f + 4.0, s.base, top, pal.hex(0x6b5b4a));
    }
}

// The richer look: a thin edge to the roof, the band in what is left of its green paint with a length gone, ПАРОМ on rusty iron with a
// letter hanging, and by the door a meter box and posters.
fn weathered_exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let (start, f, back, top) = (s.shift - s.w * 0.5, s.front_b, s.front_b - s.d, s.top());
    b.mat = MAT_SHINGLE;
    fr.cuboid(b, start + 1.0, start + s.w - 1.0, back + 1.0, f - 1.0, top + 0.4, top + 4.0, pal.roofs[s.ri]);
    crate::oldtrade::roof_edge(b, fr, pal, s, wall_material(s), wall_colour(pal, s), 19.0);
    let green = pal.hex(0x66827c);
    let was = crate::oldtrade::weather(b, MAT_CONCRETE, top - 160.0);
    // (the band, past the glass end)
    fr.cuboid(b, start + s.w, start + s.w + 14.0, back - 8.0, f + 8.0, top - 12.0, top - 6.0, green);
    let end = if crate::upkeep::left(pal) { 130.0 } else { 86.8 };
    fr.cuboid(b, start + CELL * 17.0, start + s.w - end, f, f + 8.0, top - 12.0, top - 6.0, green);
    fr.cuboid(b, start + s.w - 86.0, start + s.w, f, f + 8.0, top - 12.0, top - 6.0, green.scaled(0.9));
    fr.cuboid(b, start + DOORS - 54.0, start + DOORS + 54.0, f + 8.6, f + 11.0, top - 6.0, top + 24.0, pal.hex(0x5c7874));
    b.grain = was;
    b.mat = MAT_PLAIN;
    for u in [-44.0, 42.0] {
        fr.cuboid(b, start + DOORS + u - 1.0, start + DOORS + u + 1.0, f, f + 8.6, top + 2.0, top + 4.0, pal.hex(0x4a443d));
    }
    let origin = fr.at(start + DOORS, f + 11.8, top + 9.0);
    let n = (fr.at(start + DOORS, f + 12.8, top + 9.0) - origin).normalized();
    crate::oldtrade::worn_word(b, pal, s, origin, n, &PAROM, 20.0, pal.hex(0xbdb69f));
    if near {
        let walls = crate::walls::Walls::of(fr, s);
        crate::oldtrade::pipe(b, &walls, pal, 0, start + 9.0, s.base, top - 2.0);
        crate::oldtrade::pipe(b, &walls, pal, 1, start + s.w - 9.0, s.base, top - 2.0);
        crate::oldtrade::meter(b, &walls, pal, 0, start + DOORS - 44.0, s.base + GROUND_UP + 38.0);
        crate::oldtrade::posters(b, &walls, pal, s, 0, start + DOORS + 44.0, s.base + GROUND_UP + 30.0);
        crate::oldtrade::patch(b, &walls, pal, 1, start + DOORS - 90.0, s.base + GROUND_UP + 12.0);
    }
    b.mat = MAT_PLAIN;
}

pub fn collision(_s: &HouseSpec, _obs: &mut Vec<Obstacle>) {}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == HALL {
        Some(pal.hex(0x9db0ad))
    } else if room == TICKETS {
        Some(pal.hex(0xa89a78))
    } else if room == KIOSK {
        Some(pal.hex(0xb08a5e))
    } else if room == LAVATORY {
        Some(pal.hex(0xc4cbc6))
    } else {
        None
    }
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == HALL {
        Some((1, 2, &[item::WATER, item::CHOCOLATE, item::JACKET, item::DAYPACK, item::BATTERIES]))
    } else if room == TICKETS {
        Some((2, 2, &[item::TAPE, item::BATTERIES, item::SCRAP, item::CRACKERS]))
    } else if room == KIOSK {
        Some((3, 3, &[item::SODA, item::CHIPS, item::CHOCOLATE, item::CRACKERS, item::WATER, item::BEANS]))
    } else if room == LAVATORY {
        Some((1, 1, &[item::SOAP, item::BANDAGE]))
    } else {
        None
    }
}
