// portside - the port's houses (docs/design/landmarks.md, "The port"): the harbour master's office, the warehouse, the fish hall and the light
// keeper's house, all of them houses of wharf.rs. Their plans, furniture and supplies are here; what is drawn and what stands about them is
// portside_looks.rs's.
//
// Places are the plan's, in units: x along the front from its end at the smaller `o`, y from the back wall to the front, which looks to the sea.

use fang::batch::Batch;
use crate::mats::{MAT_PLASTER, MAT_SIDING};
use fang::color::Color;
use survival::item::{self, ItemId};
use worldgen::civic::{FISH_HALL, HARBOUR_OFFICE, LIGHT_KEEPER, WAREHOUSE};
use worldgen::furnish::{furnish_room, Piece, BOOKSHELF, CHAIR, COAT_STAND, COUNTER, DESK, FRIDGE, SINK, SOFA, TABLE, WARDROBE};
use worldgen::houseplan::{FORM_STRAIGHT, HousePlan, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW, ROOM_BEDROOM, ROOM_KITCHEN, ROOM_LIVING};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{Block, HouseWalk, GROUND_UP, OUTER_T};
use crate::obstacle::Obstacle;
use crate::stairs::Flight;
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, piece, Make};

// (kinds of rooms of its own: SERVICE + 75 to 79)
pub const WAREHOUSE_ROOM: u8 = SERVICE + WAREHOUSE;
pub const FISH_ROOM: u8 = SERVICE + FISH_HALL;
pub const LOBBY: u8 = SERVICE + 75;
pub const FILES: u8 = SERVICE + 76; // and the fish hall's store
pub const CHARTS: u8 = SERVICE + 77;
pub const RADIO: u8 = SERVICE + 78;
pub const COLD: u8 = SERVICE + 79;

// The warehouse's hall, and what is in it.
pub const HALL_STOREY: f64 = 170.0;
pub const ROOF: f64 = 6.0; // the roof's deck over the walls' top
pub const GALLERY: f64 = 100.0; // over the floor
pub const GALLERY_FROM: f64 = 640.0; // x of its edge
pub const LORRY: [f64; 3] = [300.0, 75.0, 130.0]; // the sliding door's middle (x), half its width and its height
pub const HIGH_SILL: f64 = GALLERY + 26.0; // the warehouse's windows over its floor: as high over the gallery as any window over its storey's floor,
pub const HIGH_GLASS: f64 = 30.0; // and up to under the roof
pub const STEPS: usize = 14; // of the stair to the gallery
// crates on the floor beside the lorry's way: x0, x1, y0, y1, height
pub const FREIGHT: [[f64; 5]; 4] = [[238.0, 300.0, 24.0, 84.0, 44.0], [302.0, 366.0, 24.0, 84.0, 36.0], [258.0, 318.0, 30.0, 78.0, 74.0], [330.0, 390.0, 150.0, 210.0, 30.0]];

// The one way up to the warehouse's roof: containers and crates beside the wall at its smaller `o`, no step higher than a walker takes (housewalk's
// STEP_UP). Each in the port's frame: a0, a1, o0, o1, from and to (over the yard), and what it is.
pub const BOX: f64 = 0.0; // a container
pub const CRATE: f64 = 1.0;
pub const STACK: [[f64; 7]; 9] = [
    [-810.0, -770.0, -1566.0, -1484.0, 0.0, 22.0, CRATE],
    [-850.0, -810.0, -1566.0, -1484.0, 0.0, 43.0, CRATE],
    [-890.0, -850.0, -1566.0, -1484.0, 0.0, 65.0, CRATE],
    [-1130.0, -890.0, -1566.0, -1484.0, 0.0, 86.0, BOX],
    [-970.0, -930.0, -1566.0, -1484.0, 86.0, 108.0, CRATE],
    [-1010.0, -970.0, -1566.0, -1484.0, 86.0, 129.0, CRATE],
    [-1050.0, -1010.0, -1566.0, -1484.0, 86.0, 150.0, CRATE],
    [-1250.0, -1010.0, -1484.0, -1400.0, 0.0, 86.0, BOX],
    [-1250.0, -1010.0, -1484.0, -1400.0, 86.0, 172.0, BOX],
];
const WAREHOUSE_AT: [f64; 2] = [-1000.0, -1000.0]; // the warehouse's middle (a, o): places::Quay's lot

pub fn is(civic: u8) -> bool {
    civic == HARBOUR_OFFICE || civic == WAREHOUSE || civic == FISH_HALL || civic == LIGHT_KEEPER
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = if s.civic == HARBOUR_OFFICE { 2 } else { 1 };
    s.pitched = s.civic == FISH_HALL || s.civic == LIGHT_KEEPER;
    s.ridge_lat = s.civic == FISH_HALL;
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if civic == WAREHOUSE {
        Some(HALL_STOREY)
    } else if civic == FISH_HALL {
        Some(130.0)
    } else {
        None
    }
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    if pal.rich {
        // (long unpainted; the warehouse's red sheets light enough to tell apart in the shade)
        return pal.hex(if s.civic == HARBOUR_OFFICE {
            0x9ca6a2
        } else if s.civic == WAREHOUSE {
            0xa47a6a
        } else if s.civic == FISH_HALL {
            0xb4b1a4
        } else {
            0xc2bcad
        });
    }
    pal.hex(if s.civic == HARBOUR_OFFICE {
        0x9fb0b0
    } else if s.civic == WAREHOUSE {
        0x8d5640
    } else if s.civic == FISH_HALL {
        0xc3c1b4
    } else {
        0xd5cfc0
    })
}

pub fn wall_material(s: &HouseSpec) -> u8 {
    if s.civic == WAREHOUSE {
        MAT_SIDING
    } else {
        MAT_PLASTER
    }
}

pub fn rise(s: &HouseSpec) -> Option<f64> {
    if s.civic == FISH_HALL {
        Some(70.0)
    } else {
        None
    }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    if s.civic == HARBOUR_OFFICE {
        office(s, w, h)
    } else if s.civic == WAREHOUSE {
        let mut m = Make::new();
        m.room(SERVICE + WAREHOUSE, vec![[0.0, 0.0, w, h]]);
        m.hole(OPEN_BACK, true, h, LORRY[0], 21.0, 0, -1); // (widened to a lorry's way by `fit`)
        m.hole(OPEN_FRONT, true, h, 560.0, 21.0, 0, -1);
        m.hole(OPEN_BACK, true, 0.0, 200.0, 24.0, 0, -1);
        for x in [90.0, 165.0, 460.0, 680.0] {
            m.hole(OPEN_WINDOW, true, h, x, 28.0, 0, -1);
        }
        for x in [90.0, 330.0, 450.0, 570.0, 700.0] {
            m.hole(OPEN_WINDOW, true, 0.0, x, 28.0, 0, -1);
        }
        // (none where the containers stand high against the wall)
        for y in [330.0, 460.0] {
            m.hole(OPEN_WINDOW, false, 0.0, y, 28.0, 0, -1);
        }
        for y in [120.0, 420.0] {
            m.hole(OPEN_WINDOW, false, w, y, 28.0, 0, -1);
        }
        HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
    } else if s.civic == FISH_HALL {
        let mut m = Make::new();
        m.room(SERVICE + FISH_HALL, vec![[0.0, 0.0, 29.0, h]]);
        m.room(COLD, vec![[29.0, 0.0, w, 15.0]]);
        m.room(FILES, vec![[29.0, 15.0, w, h]]);
        m.wall(false, 29.5, 0.0, h);
        m.wall(true, 15.5, 29.5, w);
        m.hole(OPEN_INNER, false, 29.5, 130.0, 24.0, 1, 0);
        m.hole(OPEN_INNER, false, 29.5, 350.0, 21.0, 2, 0);
        m.hole(OPEN_FRONT, true, h, 240.0, 24.0, 0, -1);
        m.hole(OPEN_BACK, true, 0.0, 120.0, 24.0, 0, -1);
        for x in [80.0, 150.0, 340.0, 410.0] {
            m.hole(OPEN_WINDOW, true, h, x, 26.0, 0, -1);
        }
        m.hole(OPEN_WINDOW, true, h, 590.0, 26.0, 2, -1);
        for x in [230.0, 330.0, 420.0] {
            m.hole(OPEN_WINDOW, true, 0.0, x, 26.0, 0, -1);
        }
        for y in [130.0, 320.0] {
            m.hole(OPEN_WINDOW, false, 0.0, y, 30.0, 0, -1);
        }
        m.hole(OPEN_WINDOW, false, w, 350.0, 24.0, 2, -1);
        HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
    } else {
        // the light keeper's: homes' rooms, which worldgen furnishes
        let mut m = Make::new();
        m.room(ROOM_LIVING, vec![[0.0, 10.0, w, h]]);
        m.room(ROOM_KITCHEN, vec![[0.0, 0.0, 10.0, 10.0]]);
        m.room(ROOM_BEDROOM, vec![[10.0, 0.0, w, 10.0]]);
        m.wall(false, 10.5, 0.0, 10.5);
        m.wall(true, 10.5, 0.0, w);
        m.hole(OPEN_FRONT, true, h, 176.0, 21.0, 0, -1);
        m.hole(OPEN_INNER, true, 10.5, 96.0, 21.0, 1, 0);
        m.hole(OPEN_INNER, true, 10.5, 248.0, 21.0, 2, 0);
        for x in [70.0, 282.0] {
            m.hole(OPEN_WINDOW, true, h, x, 26.0, 0, -1);
        }
        m.hole(OPEN_WINDOW, true, 0.0, 88.0, 22.0, 1, -1);
        m.hole(OPEN_WINDOW, false, 0.0, 84.0, 22.0, 1, -1);
        m.hole(OPEN_WINDOW, true, 0.0, 264.0, 22.0, 2, -1);
        m.hole(OPEN_WINDOW, false, w, 84.0, 22.0, 2, -1);
        for side in [0.0, w] {
            m.hole(OPEN_WINDOW, false, side, 260.0, 24.0, 0, -1);
        }
        HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
    }
}

// Downstairs the public's hall with its counter and the files behind it, the stair along the back; upstairs the chart office over the sea and the
// radio room.
fn office(s: &HouseSpec, w: f64, h: f64) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let mut floors = Vec::new();
    for k in 0..2 {
        let mut m = Make::new();
        m.room(if k == 0 { LOBBY } else { CHARTS }, vec![[15.0, 0.0, w, 11.0], [0.0, 11.0, w, h]]);
        m.room(if k == 0 { FILES } else { RADIO }, vec![[0.0, 0.0, 15.0, 11.0]]);
        m.wall(true, 11.5, 0.0, 15.5);
        m.wall(false, 15.5, 0.0, 11.5);
        m.hole(OPEN_INNER, true, 11.5, 150.0, 21.0, 1, 0);
        m.hole(OPEN_WINDOW, false, 0.0, 100.0, 24.0, 1, -1);
        m.hole(OPEN_WINDOW, false, 0.0, 290.0, 30.0, 0, -1);
        m.hole(OPEN_WINDOW, false, w, 290.0, 30.0, 0, -1);
        m.hole(OPEN_WINDOW, true, 0.0, 120.0, 24.0, 1, -1);
        if k == 0 {
            m.stair([23.5, 4.0, 27.0, 13.0], 0, FORM_STRAIGHT);
            m.hole(OPEN_FRONT, true, h, s.w * 0.5, 21.0, 0, -1);
            m.hole(OPEN_BACK, true, 0.0, 320.0, 21.0, 0, -1);
            for x in [80.0, 368.0] {
                m.hole(OPEN_WINDOW, true, h, x, 32.0, 0, -1);
            }
        } else {
            m.hole(OPEN_WINDOW, true, h, s.w * 0.5, 68.0, 0, -1); // the bay over the sea
            for x in [62.0, 386.0] {
                m.hole(OPEN_WINDOW, true, h, x, 26.0, 0, -1);
            }
            m.hole(OPEN_WINDOW, true, 0.0, 320.0, 26.0, 0, -1);
        }
        floors.push(m.f);
    }
    HousePlan { cw: cw, ch: ch, floors: floors }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let (w, d) = (s.w, s.d);
    let wall = OUTER_T + 6.5; // the middle of a shelf against an outer wall
    let mut put = |kind: u8, x: f64, y: f64, wide: f64, deep: f64, high: f64, turn: u8| piece(seed, floor, room, kind, x, y, [wide, deep, high], turn, out);
    if s.civic == LIGHT_KEEPER {
        furnish_room(plan, s.w, s.d, seed, floor, room, out);
    } else if kind == LOBBY {
        put(COUNTER, 130.0, 278.0, 130.0, 24.0, 28.0, 0);
        put(CHAIR, 130.0, 250.0, 15.0, 15.0, 30.0, 0);
        put(BOOKSHELF, wall, 215.0, 46.0, 12.0, 70.0, 1);
        put(SOFA, w - 32.0, 340.0, 62.0, 28.0, 27.0, 3);
        // a table to fill in papers at
        put(TABLE, 312.0, 210.0, 62.0, 34.0, 25.0, 0);
        put(CHAIR, 312.0, 184.0, 15.0, 15.0, 30.0, 0);
        put(CHAIR, 312.0, 236.0, 15.0, 15.0, 30.0, 2);
        put(COAT_STAND, 28.0, d - 30.0, 12.0, 12.0, 54.0, 2);
    } else if kind == FILES && s.civic == HARBOUR_OFFICE {
        for x in [46.0, 188.0] {
            put(BOOKSHELF, x, wall, 46.0, 12.0, 70.0, 0);
        }
        put(BOOKSHELF, wall, 148.0, 46.0, 12.0, 70.0, 1);
        put(TABLE, 110.0, 92.0, 62.0, 34.0, 25.0, 0);
        put(WARDROBE, 234.0, 90.0, 38.0, 20.0, 62.0, 3); // its back to the wall of the lobby
    } else if kind == CHARTS {
        put(TABLE, 140.0, 292.0, 96.0, 56.0, 27.0, 0); // the chart table
        put(DESK, 300.0, d - 38.0, 60.0, 28.0, 26.0, 2);
        put(CHAIR, 300.0, d - 66.0, 15.0, 15.0, 30.0, 0);
        put(WARDROBE, OUTER_T + 11.0, 230.0, 38.0, 20.0, 62.0, 1);
        put(COUNTER, w - OUTER_T - 14.0, 340.0, 62.0, 26.0, 27.0, 3);
        put(BOOKSHELF, wall, 347.0, 46.0, 12.0, 60.0, 1); // in the corner past the window at 290
    } else if kind == RADIO {
        put(DESK, 70.0, 30.0, 70.0, 28.0, 26.0, 0); // the set stands on it
        put(CHAIR, 70.0, 62.0, 15.0, 15.0, 30.0, 2);
        put(SOFA, 186.0, 32.0, 66.0, 28.0, 27.0, 0); // slept on
        put(BOOKSHELF, wall, 148.0, 46.0, 12.0, 60.0, 1);
    } else if s.civic == WAREHOUSE {
        // rows of racks, the lorry's way and the back door's kept clear
        for y in [130.0, 228.0, 326.0, 424.0] {
            put(BOOKSHELF, OUTER_T + 12.0, y, 92.0, 22.0, 90.0, 1);
        }
        for x in [118.0, 448.0, 540.0] {
            for y in [180.0, 278.0, 376.0] {
                put(BOOKSHELF, x, y, 92.0, 22.0, 90.0, if x > 500.0 { 3 } else { 1 });
            }
        }
        for y in [170.0, 268.0, 366.0] {
            put(BOOKSHELF, w - OUTER_T - 12.0, y, 92.0, 22.0, 70.0, 3);
        }
        // the foreman's office on the gallery
        let first = out.len();
        piece(seed, floor, room, DESK, 716.0, 420.0, [62.0, 30.0, 26.0], 3, out);
        piece(seed, floor, room, CHAIR, 748.0, 420.0, [15.0, 15.0, 30.0], 3, out);
        piece(seed, floor, room, WARDROBE, w - OUTER_T - 11.0, 300.0, [38.0, 20.0, 62.0], 3, out);
        piece(seed, floor, room, COUNTER, 726.0, d - OUTER_T - 14.0, [90.0, 26.0, 27.0], 2, out);
        for n in first..out.len() {
            out[n].base = GALLERY;
        }
    } else if kind == SERVICE + FISH_HALL {
        for y in [180.0, 262.0, 344.0] {
            put(SINK, OUTER_T + 14.0, y, 60.0, 26.0, 27.0, 1);
        }
        // the long tables where the fish were gutted
        for x in [160.0, 340.0] {
            for y in [150.0, 270.0] {
                put(TABLE, x, y, 104.0, 40.0, 27.0, 0);
            }
        }
        put(COUNTER, 390.0, OUTER_T + 14.0, 90.0, 26.0, 27.0, 0);
        put(FRIDGE, 175.0, OUTER_T + 14.0, 26.0, 24.0, 58.0, 0);
    } else if kind == COLD {
        for x in [520.0, 580.0, 640.0] {
            put(BOOKSHELF, x, OUTER_T + 8.0, 54.0, 16.0, 66.0, 0);
        }
        for y in [60.0, 130.0, 200.0] {
            put(BOOKSHELF, w - OUTER_T - 8.0, y, 54.0, 16.0, 66.0, 3);
        }
    } else {
        // (the fish hall's store)
        put(WARDROBE, w - OUTER_T - 11.0, 290.0, 38.0, 20.0, 62.0, 3);
        put(BOOKSHELF, 540.0, d - OUTER_T - 6.5, 46.0, 12.0, 60.0, 2);
        put(TABLE, 600.0, 280.0, 62.0, 34.0, 25.0, 0);
    }
}

// A block of the warehouse, from x, y and heights over its floor.
fn over_floor(s: &HouseSpec, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Block {
    let floor = s.base + GROUND_UP;
    wharf::block(s, x0, x1, y0, y1, floor + z0, floor + z1)
}

// Tread k of the gallery's stair, along the back wall from x = 480 up to the gallery's edge.
pub fn tread(s: &HouseSpec, k: usize) -> Block {
    let run = (GALLERY_FROM - 480.0) / STEPS as f64;
    let x = 480.0 + (k as f64) * run;
    over_floor(s, x, x + run, OUTER_T, 62.0, 0.0, GALLERY * ((k + 1) as f64) / STEPS as f64)
}

// And the whole of it, as it is drawn.
pub fn flight(s: &HouseSpec) -> Flight {
    let mut q = Flight::new(0, over_floor(s, 480.0, GALLERY_FROM, OUTER_T, 62.0, 0.0, GALLERY), 1, FORM_STRAIGHT, false);
    q.open = true;
    q.rails = [false, true, false];
    q
}

// The warehouse's lorry door, its windows high up, the gallery, the roof that one can walk on and the stack that leads there.
pub fn fit(h: &mut HouseWalk) {
    if h.spec.civic != WAREHOUSE {
        return;
    }
    let s = h.spec;
    let floor = s.base + GROUND_UP;
    let start = s.shift - s.w * 0.5;
    let middle = start + LORRY[0];
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if !c.door {
            h.cuts[n].z0 = floor + HIGH_SILL;
            h.cuts[n].z1 = floor + HIGH_SILL + HIGH_GLASS;
        } else if c.side == 1 && ((c.lo + c.hi) * 0.5 - middle).abs() < 40.0 {
            // the sliding door stands open: no leaf in it
            h.cuts[n].lo = middle - LORRY[1];
            h.cuts[n].hi = middle + LORRY[1];
            h.cuts[n].z1 = floor + LORRY[2];
            h.doors.retain(|d| d.cut != n);
            h.leaves.retain(|l| (l.b.a0 - middle).abs() > 60.0 || l.b.f1 < s.front_b - 40.0);
            for q in 0..h.steps.len() {
                if h.steps[q].side == 1 && (h.steps[q].mid - middle).abs() < 40.0 {
                    h.steps[q].half = LORRY[1];
                }
            }
        }
    }
    h.solid.clear();
    h.add_solid();
    // the gallery: its floor, the rail at its edge (open at the stair's head) and the stair
    let (a0, a1, f0, f1) = (h.a0, h.a1, h.f0, h.f1);
    let edge = start + GALLERY_FROM;
    h.floors.push(Block::new(edge, a1, f0, f1, floor + GALLERY - 8.0, floor + GALLERY));
    h.cover.push(Block::new(edge, a1, f0, f1, floor + GALLERY - 8.0, floor + GALLERY));
    h.solid.push(over_floor(&s, GALLERY_FROM, GALLERY_FROM + 4.0, 64.0, s.d - OUTER_T, GALLERY - 8.0, GALLERY + 30.0));
    for k in 0..STEPS {
        let t = tread(&s, k);
        h.floors.push(t);
        h.solid.push(t);
    }
    for q in FREIGHT {
        h.pieces.push(over_floor(&s, q[0], q[1], q[2], q[3], 0.0, q[4]));
    }
    // the roof, and what stands on it
    let roof = s.top() + ROOF;
    h.floors.push(Block::new(a0, a1, f0, f1, s.top() - 1.0, roof));
    for q in ROOF_BOXES {
        h.solid.push(wharf::block(&s, q[0], q[1], q[2], q[3], roof, roof + q[4]));
    }
    // (the sliding leaf, parked beside its opening)
    h.solid.push(wharf::block(&s, LORRY[0] + 76.0, LORRY[0] + 226.0, s.d, s.d + 8.0, floor, floor + LORRY[2]));
    // the stack, in the house's frame: across is `o`, forward is `a`
    let z = s.base;
    for q in STACK {
        let (la, ha) = (s.shift + q[2] - WAREHOUSE_AT[1], s.shift + q[3] - WAREHOUSE_AT[1]);
        let mid = s.front_b - s.d * 0.5;
        let (lf, hf) = (mid + q[0] - WAREHOUSE_AT[0], mid + q[1] - WAREHOUSE_AT[0]);
        let low = if q[4] == 0.0 { z - 6.0 } else { z + q[4] };
        let b = Block::new(la, ha, lf, hf, low, z + q[5]);
        h.floors.push(b);
        h.solid.push(b);
    }
}

// The vents and the hatch on the warehouse's roof: x0, x1, y0, y1, height.
pub const ROOF_BOXES: [[f64; 5]; 4] = [[150.0, 200.0, 140.0, 190.0, 34.0], [370.0, 420.0, 140.0, 190.0, 34.0], [590.0, 640.0, 140.0, 190.0, 34.0], [420.0, 500.0, 340.0, 400.0, 16.0]];

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    crate::portside_looks::inside(b, fr, pal, s);
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    crate::portside_looks::closed(b, fr, pal, s, near, ajar);
}

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    crate::portside_looks::exterior(b, fr, pal, s, near);
}

pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    crate::portside_looks::collision(s, obs);
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    let c = if room == LOBBY {
        0xa8b59c
    } else if room == FILES {
        0xb3a583
    } else if room == CHARTS {
        0x93a7b6
    } else if room == RADIO {
        0x999a7a
    } else if room == COLD {
        0xbccbd0
    } else if room == SERVICE + FISH_HALL {
        0xb9d0ca
    } else if room == SERVICE + WAREHOUSE {
        0x9a8c78
    } else {
        return None;
    };
    Some(pal.hex(c))
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == SERVICE + WAREHOUSE {
        Some((4, 3, &[item::TAPE, item::CLOTH, item::CLOTH, item::SCRAP, item::SCRAP, item::NAILS, item::WOOD, item::TWINE, item::HATCHET, item::BATTERIES, item::DAYPACK]))
    } else if room == SERVICE + FISH_HALL {
        Some((2, 2, &[item::BEANS, item::SOUP, item::BREAD, item::KNIFE, item::SOAP, item::WATER, item::TWINE]))
    } else if room == LOBBY {
        Some((1, 2, &[item::BATTERIES, item::CHOCOLATE, item::WATER, item::TAPE]))
    } else if room == FILES {
        Some((1, 2, &[item::TAPE, item::BATTERIES, item::CRACKERS]))
    } else if room == CHARTS {
        // (there is no map and no flare among the items: a fire bottle stands for the flare)
        Some((2, 2, &[item::BATTERIES, item::FIRE_BOTTLE, item::TAPE, item::MEDKIT, item::RATION_BAR]))
    } else if room == RADIO {
        Some((2, 1, &[item::BATTERIES, item::BATTERIES, item::FIRE_BOTTLE, item::CHOCOLATE]))
    } else if room == COLD {
        Some((2, 2, &[item::MRE, item::CHEESE, item::APPLE, item::BEANS, item::SOUP, item::WATER]))
    } else {
        None
    }
}

