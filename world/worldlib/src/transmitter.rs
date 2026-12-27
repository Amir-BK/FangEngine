// transmitter - the hall beside the radio tower (docs/design/landmarks.md, "The radio tower"): one of the houses of wharf.rs. Brick, two storeys.
// Downstairs one high room with the transmitter, a row of steel cabinets along the back wall with the main switch in a gap of it, and the
// generator's room beside it; upstairs the operator's room, where somebody lived for a long time, and a store.
//
// Places are the plan's, in units: x along the front from the end at `a` = shift - w/2, y from the back wall to the front; heights over a
// storey's floor.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_ENAMEL, MAT_INDOOR, MAT_LAMP, MAT_LIT, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};
use survival::item::{self, ItemId};
use worldgen::civic::TRANSMITTER;
use worldgen::furnish::{Piece, BED, BOOKSHELF, CHAIR, COUNTER, DESK, DRESSER, NIGHTSTAND, TABLE, WARDROBE};
use worldgen::houseplan::{FORM_STRAIGHT, HousePlan, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::housewalk::{to_world, Block, HouseWalk, GROUND_UP, OUTER_T};
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::town::{rich_window, Frame, HouseSpec};
use crate::wharf::{self, Make};

// Its rooms: the transmitter's, the generator's, the operator's and the store.
pub const APPARATUS: u8 = SERVICE + 70;
pub const GENERATOR: u8 = SERVICE + 71;
pub const OPERATOR: u8 = SERVICE + 72;
pub const STORE: u8 = SERVICE + 73;

const STOREY: f64 = 140.0; // from floor to floor: one high room downstairs
const SILL: f64 = 44.0; // a window's above its storey's foot, and its height upstairs and downstairs
const GLASS: f64 = 38.0;
const TALL: f64 = 80.0;
const RISE: f64 = 84.0; // the roof's ridge over the walls

// Where the main switch is, as `wharf::piece` has places in the plan, and its height over the floor: a knife switch on a panel in the gap of
// the row of cabinets, on the back wall of the ground floor, facing the front (survive_signal.rs).
pub const SWITCH: [f64; 3] = [440.0, 24.0, 46.0];

// The row: the cabinets' left ends (each 58 wide, from the wall to 44 out, 96 high), and the panel's ends.
const ROW: [f64; 5] = [112.0, 174.0, 236.0, 298.0, 360.0];
const PANEL: [f64; 2] = [422.0, 460.0];
const PARTITION: f64 = 30.5; // the wall between the two rooms of either storey, in cells
const STOVE: [f64; 2] = [352.0, 44.0]; // upstairs, its middle
const FEEDER_IN: [f64; 2] = [324.0, 132.0]; // where the feeder comes in through the end wall towards the tower: y, and height over the base (tower.rs)

pub fn is(civic: u8) -> bool {
    civic == TRANSMITTER
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 2;
    s.pitched = true;
    s.ridge_lat = true;
    s.ri = s.ri % 2;
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if is(civic) {
        Some(STOREY)
    } else {
        None
    }
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    let tones: [u32; 2] = [0x8e5c4a, 0x845646];
    pal.hex(tones[s.wi % 2])
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    MAT_BRICK
}

pub fn rise(s: &HouseSpec) -> Option<f64> {
    if is(s.civic) {
        Some(RISE)
    } else {
        None
    }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    let cut = PARTITION - 0.5;
    let mut g = Make::new();
    g.room(APPARATUS, vec![[0.0, 0.0, cut, h]]);
    g.room(GENERATOR, vec![[cut, 0.0, w, h]]);
    g.wall(false, PARTITION, 0.0, h);
    // the flight along the left wall, up towards the back
    g.stair([0.75, 6.0, 4.5, 20.0], 0, FORM_STRAIGHT);
    g.hole(OPEN_FRONT, true, h, 240.0, 21.0, 0, -1);
    g.hole(OPEN_INNER, false, PARTITION, 372.0, 22.0, 1, 0);
    g.hole(OPEN_WINDOW, true, h, 96.0, 30.0, 0, -1);
    g.hole(OPEN_WINDOW, true, h, 390.0, 30.0, 0, -1);
    g.hole(OPEN_WINDOW, true, h, 568.0, 24.0, 1, -1);
    g.hole(OPEN_WINDOW, false, w, 200.0, 26.0, 1, -1);
    let mut u = Make::new();
    u.room(OPERATOR, vec![[0.0, 0.0, cut, h]]);
    u.room(STORE, vec![[cut, 0.0, w, h]]);
    u.wall(false, PARTITION, 0.0, h);
    u.hole(OPEN_INNER, false, PARTITION, 300.0, 22.0, 1, 0);
    for x in [96.0, 240.0, 390.0] {
        u.hole(OPEN_WINDOW, true, h, x, 30.0, 0, -1);
    }
    u.hole(OPEN_WINDOW, true, h, 568.0, 24.0, 1, -1);
    u.hole(OPEN_WINDOW, true, 0.0, 100.0, 26.0, 0, -1);
    u.hole(OPEN_WINDOW, true, 0.0, 440.0, 26.0, 0, -1);
    u.hole(OPEN_WINDOW, false, 0.0, 200.0, 26.0, 0, -1);
    u.hole(OPEN_WINDOW, false, w, 200.0, 26.0, 1, -1);
    HousePlan { cw: cw, ch: ch, floors: vec![g.f, u.f] }
}

pub fn furnish(plan: &HousePlan, _s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let mut put = |what: u8, x: f64, y: f64, size: [f64; 3], turn: u8| wharf::piece(seed, floor, room, what, x, y, size, turn, out);
    if kind == APPARATUS {
        // the duty man's desk, facing the dials
        put(DESK, 270.0, 190.0, [104.0, 40.0, 26.0], 0);
        put(CHAIR, 270.0, 226.0, [15.0, 15.0, 30.0], 2);
        put(WARDROBE, 162.0, 424.0, [38.0, 22.0, 62.0], 2);
        put(COUNTER, 390.0, 422.0, [90.0, 26.0, 27.0], 2);
    } else if kind == GENERATOR {
        put(COUNTER, 614.0, 310.0, [80.0, 24.0, 27.0], 3);
        put(WARDROBE, 610.0, 423.0, [34.0, 22.0, 62.0], 2);
    } else if kind == OPERATOR {
        put(BED, 444.0, 66.0, [48.0, 96.0, 20.0], 0);
        put(NIGHTSTAND, 400.0, 27.0, [22.0, 20.0, 22.0], 0);
        put(WARDROBE, 290.0, 24.0, [44.0, 22.0, 64.0], 0);
        put(TABLE, 392.0, 224.0, [58.0, 34.0, 25.0], 0);
        put(CHAIR, 392.0, 254.0, [15.0, 15.0, 30.0], 2);
        put(DESK, 240.0, 416.0, [100.0, 34.0, 26.0], 2);
        put(CHAIR, 240.0, 382.0, [15.0, 15.0, 30.0], 0);
        put(BOOKSHELF, 20.0, 390.0, [46.0, 14.0, 60.0], 1);
    } else if kind == STORE {
        put(WARDROBE, 530.0, 24.0, [38.0, 22.0, 64.0], 0);
        put(WARDROBE, 572.0, 24.0, [38.0, 22.0, 64.0], 0);
        put(DRESSER, 614.0, 120.0, [60.0, 24.0, 40.0], 3);
        put(BOOKSHELF, 618.0, 370.0, [60.0, 16.0, 60.0], 3);
    }
}

// What stands on the floor besides the furniture: each a box of the plan, its height and its storey.
fn standing() -> [([f64; 4], f64, usize); 10] {
    [
        ([ROW[0], ROW[4] + 58.0, OUTER_T, 44.0], 96.0, 0), // the cabinets
        ([PANEL[0], PANEL[1], OUTER_T, 20.0], 92.0, 0),    // the switch's panel
        ([421.0, 469.0, 130.0, 178.0], 72.0, 0),           // the tuning coil
        ([518.0, 598.0, 96.0, 236.0], 58.0, 0),            // the engine
        ([510.0, 590.0, OUTER_T, 40.0], 52.0, 0),          // the accumulators
        ([606.0, 626.0, 240.0, 262.0], 24.0, 0),           // fuel cans
        ([STOVE[0] - 16.0, STOVE[0] + 16.0, STOVE[1] - 16.0, STOVE[1] + 16.0], 40.0, 1),
        ([500.0, 536.0, 400.0, 432.0], 34.0, 1),           // crates in the store
        ([542.0, 572.0, 408.0, 432.0], 24.0, 1),
        ([596.0, 622.0, 404.0, 430.0], 28.0, 1),           // a barrel of water
    ]
}

fn block(s: &HouseSpec, r: [f64; 4], high: f64, floor: usize) -> Block {
    let z = s.level(floor as i32) + GROUND_UP;
    wharf::block(s, r[0], r[1], r[2], r[3], z, z + high)
}

pub fn fit(h: &mut HouseWalk) {
    let s = h.spec;
    if !is(s.civic) {
        return;
    }
    for (r, high, floor) in standing() {
        h.pieces.push(block(&s, r, high, floor));
    }
}

// The ground floor's windows are tall.
pub fn reshape(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    for n in 0..h.cuts.len() {
        if !h.cuts[n].door && h.cuts[n].floor == 0 {
            h.cuts[n].z1 = h.cuts[n].z0 + TALL;
        }
    }
}

// A box of the plan drawn: from x0 to x1, y0 to y1, z0 to z1 over storey `floor`'s floor.
struct Draw<'a> {
    b: &'a mut Batch,
    fr: &'a Frame,
    pal: &'a Pal,
    s: &'a HouseSpec,
    floor: f64,
}

impl Draw<'_> {
    fn bx(&mut self, mat: u8, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, col: u32) {
        let q = wharf::block(self.s, x0, x1, y0, y1, self.floor + z0, self.floor + z1);
        self.b.mat = mat;
        let c = self.pal.hex(col);
        self.fr.cuboid(self.b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, c);
    }

    // A point of the plan over the storey's floor.
    fn at(&self, x: f64, y: f64, z: f64) -> Vec3 {
        let q = wharf::block(self.s, x, x, y, y, 0.0, 0.0);
        self.fr.at(q.a0, q.f0, self.floor + z)
    }

    // A round dial facing the front, on a face at y.
    fn dial(&mut self, mat: u8, x: f64, y: f64, z: f64, r: f64, col: Color) {
        self.b.mat = mat;
        let c = self.at(x, y, z);
        let behind = self.at(x, y - 10.0, z);
        for k in 0..8 {
            let p = |i: usize| {
                let a = (i as f32) * (TWO_PI / 8.0);
                self.at(x + r * (cos(a) as f64), y, z + r * (sin(a) as f64))
            };
            let (p0, p1) = (p(k), p(k + 1));
            crate::shapes::tri_pts(self.b, c, p0, p1, behind, col);
        }
    }

    // A lever or a wire from one point of the plan to another.
    fn rod(&mut self, mat: u8, from: (f64, f64, f64), to: (f64, f64, f64), r: f32, col: u32) {
        self.b.mat = mat;
        let (p, q) = (self.at(from.0, from.1, from.2), self.at(to.0, to.1, to.2));
        let c = self.pal.hex(col);
        crate::shapes::link(self.b, p, q, r, r, c);
    }

    fn cabinets(&mut self) {
        const M: u8 = MAT_ENAMEL | MAT_INDOOR;
        const P: u8 = MAT_PLAIN | MAT_INDOOR;
        for k in 0..ROW.len() {
            let x = ROW[k];
            self.bx(M, x, x + 58.0, OUTER_T + 0.5, 42.0, 0.0, 96.0, 0x5d6b63);
            self.bx(P, x + 3.0, x + 55.0, 42.0, 43.0, 4.0, 92.0, 0x6c7b72);
            self.bx(P, x + 1.0, x + 57.0, OUTER_T + 0.5, 44.0, 96.0, 100.0, 0x3f4943);
            // two meters and their needles; dead but for one cabinet's
            let live = k == 1;
            for side in [15.0, 43.0] {
                let face = if live { Color::rgb(70, 214, 176) } else { self.pal.hex(0xcfc9b4) };
                self.dial(P, x + side, 43.6, 74.0, 11.5, self.pal.hex(0x2b2f2c));
                self.dial(if live { MAT_LAMP | MAT_LIT } else { P }, x + side, 44.2, 74.0, 9.0, face);
                let lean = if live { 4.0 } else { -6.0 };
                self.rod(P, (x + side, 44.8, 70.0), (x + side + lean, 44.8, 80.0), 0.6, 0x1c1c1a);
            }
            // knobs, a label and the slats below
            for i in 0..4 {
                let u = x + 11.0 + (i as f64) * 12.0;
                self.dial(P, u, 43.8, 52.0, 3.6, self.pal.hex(0x1f201e));
                self.bx(P, u - 0.6, u + 0.6, 44.0, 45.0, 52.0, 55.4, 0xd8d4c6);
            }
            self.bx(P, x + 18.0, x + 40.0, 43.0, 44.0, 60.0, 65.0, 0xc9c2a8);
            for i in 0..5 {
                let z = 10.0 + (i as f64) * 6.0;
                self.bx(P, x + 9.0, x + 49.0, 43.0, 44.0, z, z + 2.5, 0x2b2f2c);
            }
            if live {
                self.b.mat = MAT_LAMP | MAT_LIT;
                self.dial(MAT_LAMP | MAT_LIT, x + 29.0, 43.8, 85.0, 3.0, Color::rgb(255, 46, 28));
            }
        }
        // the duct over the row, and the feeds up through the ceiling
        self.bx(M, ROW[0], PANEL[1], OUTER_T + 0.5, 28.0, 108.0, 120.0, 0x4a554e);
        for x in [141.0, 265.0, 389.0] {
            self.rod(P, (x, 22.0, 99.0), (x, 22.0, 109.0), 4.0, 0x2b2b28);
        }
    }

    // The main switch: a slate panel, two copper blades in their clips and the bar with its black grip.
    fn switch(&mut self) {
        const P: u8 = MAT_PLAIN | MAT_INDOOR;
        self.bx(P, PANEL[0], PANEL[1], OUTER_T + 0.5, 19.0, 0.0, 92.0, 0x34383a);
        self.bx(P, PANEL[0] + 3.0, PANEL[1] - 3.0, 19.0, 20.0, 22.0, 80.0, 0x23262a);
        let (x, y, z) = (SWITCH[0], SWITCH[1], SWITCH[2]);
        for side in [-9.0, 9.0] {
            self.bx(P, x + side - 2.5, x + side + 2.5, 20.0, 25.0, z - 17.0, z - 9.0, 0xb8793f);
            self.bx(P, x + side - 2.5, x + side + 2.5, 20.0, 25.0, z + 17.0, z + 25.0, 0xb8793f);
            self.rod(P, (x + side, 23.0, z - 13.0), (x + side, y + 6.0, z + 2.0), 2.0, 0xc98a4a);
        }
        self.rod(P, (x - 11.0, y + 6.0, z + 2.0), (x + 11.0, y + 6.0, z + 2.0), 3.6, 0x151515);
        // the plate over it, red
        self.bx(P, x - 13.0, x + 13.0, 20.0, 21.0, 82.0, 89.0, 0xa23a2c);
        self.bx(P, x - 10.0, x + 10.0, 21.0, 21.6, 84.0, 86.0, 0xe4ded0);
    }

    fn apparatus(&mut self) {
        const P: u8 = MAT_PLAIN | MAT_INDOOR;
        self.cabinets();
        self.switch();
        // the tuning coil on its wooden frame
        self.bx(MAT_WOOD | MAT_INDOOR, 421.0, 469.0, 130.0, 178.0, 0.0, 10.0, 0x6a4a30);
        for (x, y) in [(427.0, 136.0), (463.0, 136.0), (427.0, 172.0), (463.0, 172.0)] {
            self.rod(P, (x, y, 10.0), (x, y, 70.0), 2.5, 0xd8d4c6);
        }
        for k in 0..9 {
            let z = 16.0 + (k as f64) * 6.0;
            for i in 0..10 {
                let at = |n: usize| {
                    let a = (n as f32) * (TWO_PI / 10.0);
                    (445.0 + 20.0 * (cos(a) as f64), 154.0 + 20.0 * (sin(a) as f64), z)
                };
                self.rod(P, at(i), at(i + 1), 1.5, 0xb8793f);
            }
        }
        // a clock that stopped, and a board of orders
        self.dial(P, 66.0, OUTER_T + 1.0, 108.0, 17.0, self.pal.hex(0x3a2a1e));
        self.dial(P, 66.0, OUTER_T + 2.0, 108.0, 14.0, self.pal.hex(0xe4ded0));
        self.rod(P, (66.0, OUTER_T + 3.0, 108.0), (57.0, OUTER_T + 3.0, 112.0), 0.9, 0x1c1c1a);
        self.rod(P, (66.0, OUTER_T + 3.0, 108.0), (68.0, OUTER_T + 3.0, 120.0), 0.7, 0x1c1c1a);
        self.bx(MAT_WOOD | MAT_INDOOR, 476.0, 484.5, 120.0, 190.0, 50.0, 100.0, 0x7a5c3a);
        // (each a little further out than the one before, so that where they overlap one is on top)
        for (y, z, x, c) in [(127.0, 72.0, 475.2, 0xd9d3bd), (150.0, 66.0, 475.2, 0xcfc4a0), (168.0, 76.0, 474.5, 0xd9d3bd), (140.0, 55.0, 474.0, 0xa23a2c)] {
            self.bx(P, x, x + 0.8, y, y + 16.0, z, z + 20.0, c);
        }
        // the loudspeaker on the partition
        self.bx(MAT_WOOD | MAT_INDOOR, 476.0, 484.5, 240.0, 278.0, 82.0, 114.0, 0x5a3f2a);
        self.bx(P, 475.0, 476.0, 245.0, 273.0, 87.0, 109.0, 0x2a2824);
        for i in 0..4 {
            let z = 90.0 + (i as f64) * 5.0;
            self.bx(P, 474.4, 475.0, 247.0, 271.0, z, z + 1.5, 0x8c7a52);
        }
        // on the desk: the log and a lamp that is out
        self.bx(P, 238.0, 262.0, 182.0, 200.0, 26.0, 28.0, 0x6b2f27);
        self.bx(P, 306.0, 316.0, 176.0, 186.0, 26.0, 28.0, 0x2f3a34);
        self.rod(P, (311.0, 181.0, 27.0), (311.0, 181.0, 42.0), 1.4, 0x2f3a34);
        self.bx(P, 302.0, 320.0, 176.0, 188.0, 40.0, 46.0, 0x3b6a52);
    }

    fn generator(&mut self) {
        const P: u8 = MAT_PLAIN | MAT_INDOOR;
        const M: u8 = MAT_ENAMEL | MAT_INDOOR;
        // (in the richer look the paint is old and nothing shines back the sky)
        let old = self.pal.rich;
        let m: u8 = if old { P } else { M };
        let paint = |was: u32, now: u32| if old { now } else { was };
        // the bed plate, the engine with its heads, the radiator, the dynamo and the exhaust out through the wall
        self.bx(if old { P } else { MAT_CONCRETE | MAT_INDOOR }, 514.0, 602.0, 92.0, 240.0, 0.0, 6.0, paint(0x8c877b, 0x716d64));
        self.bx(m, 532.0, 584.0, 120.0, 190.0, 6.0, 42.0, paint(0x56704a, 0x4c5845));
        for k in 0..4 {
            let y = 124.0 + (k as f64) * 17.0;
            self.bx(P, 540.0, 576.0, y, y + 12.0, 42.0, 58.0, 0x3a3c36);
            self.rod(P, (558.0, y + 6.0, 58.0), (558.0, y + 6.0, 63.0), 2.0, 0xd8d4c6);
        }
        self.bx(m, 536.0, 580.0, 192.0, 204.0, 6.0, 46.0, paint(0x6a3b2c, 0x55392c));
        for k in 0..5 {
            let x = 540.0 + (k as f64) * 8.0;
            self.bx(P, x, x + 2.0, 204.0, 205.0, 10.0, 42.0, 0x2a2a27);
        }
        // the flywheel on the side towards the door, its spokes, and the fuel pipe along the block
        for i in 0..10 {
            let at = |n: usize| {
                let a = (n as f32) * (TWO_PI / 10.0);
                (526.0, 150.0 + 24.0 * (cos(a) as f64), 30.0 + 24.0 * (sin(a) as f64))
            };
            self.rod(P, at(i), at(i + 1), 4.0, 0x8a4a2e);
            if i % 2 == 0 {
                self.rod(P, (526.0, 150.0, 30.0), at(i), 1.8, 0x8a4a2e);
            }
        }
        self.rod(P, (526.0, 150.0, 30.0), (533.0, 150.0, 30.0), 5.0, 0x33352f);
        self.rod(P, (530.0, 118.0, 46.0), (530.0, 188.0, 46.0), 2.0, 0xb8793f);
        self.bx(m, 536.0, 580.0, 98.0, 120.0, 8.0, 40.0, paint(0x6b4a33, 0x505449));
        if old {
            // the dynamo's cooling slots, its plate and the rust under it
            for k in 0..4 {
                let z = 14.0 + (k as f64) * 5.0;
                self.bx(P, 535.4, 536.0, 101.0, 117.0, z, z + 2.0, 0x22231f);
            }
            self.bx(P, 548.0, 570.0, 97.4, 98.0, 26.0, 34.0, 0x8c8670);
            self.bx(P, 540.0, 556.0, 97.4, 98.0, 8.0, 13.0, 0x6a4630);
        }
        self.rod(P, (570.0, 140.0, 46.0), (570.0, 140.0, 108.0), 6.0, 0x3b3a36);
        self.rod(P, (570.0, 140.0, 108.0), (628.0, 140.0, 108.0), 6.0, 0x3b3a36);
        // accumulators in two tiers, their terminals and the lead to the wall
        for level in [0.0, 28.0] {
            self.bx(MAT_WOOD | MAT_INDOOR, 510.0, 590.0, OUTER_T + 0.5, 40.0, level + 2.0, level + 6.0, 0x6a5a42);
            for k in 0..4 {
                let x = 514.0 + (k as f64) * 19.0;
                self.bx(P, x, x + 15.0, 16.0, 36.0, level + 6.0, level + 24.0, 0x23282a);
                self.bx(P, x + 2.0, x + 5.0, 28.0, 31.0, level + 24.0, level + 27.0, 0xa23a2c);
            }
        }
        // cans of fuel
        self.bx(M, 606.0, 626.0, 240.0, 250.0, 0.0, 24.0, 0x5c6a3c);
        self.bx(M, 608.0, 626.0, 251.0, 262.0, 0.0, 22.0, 0x8a3a2c);
    }

    fn operator(&mut self) {
        const P: u8 = MAT_PLAIN | MAT_INDOOR;
        const W: u8 = MAT_WOOD | MAT_INDOOR;
        // the radio set on the desk: its case, the lit scale, knobs, the headphones; and the key
        self.bx(MAT_ENAMEL | MAT_INDOOR, 206.0, 260.0, 406.0, 428.0, 26.0, 48.0, 0x4a5248);
        self.bx(P, 214.0, 252.0, 404.8, 406.0, 38.0, 44.0, 0xd8cfa8);
        for k in 0..3 {
            let x = 216.0 + (k as f64) * 14.0;
            self.bx(P, x, x + 7.0, 403.0, 406.0, 29.0, 35.0, 0x1f201e);
        }
        self.rod(P, (264.0, 410.0, 28.0), (274.0, 418.0, 28.0), 3.0, 0x1f201e);
        self.rod(P, (274.0, 418.0, 28.0), (282.0, 408.0, 28.0), 1.0, 0x1f201e);
        self.rod(P, (282.0, 408.0, 28.0), (272.0, 400.0, 28.0), 3.0, 0x1f201e);
        // the Morse key: its board, the bar, the black button
        self.bx(W, 186.0, 202.0, 402.0, 412.0, 26.0, 28.0, 0x5a3f2a);
        self.bx(P, 188.0, 201.0, 406.0, 408.0, 29.0, 31.0, 0xb8a05a);
        self.bx(P, 187.0, 192.0, 404.5, 409.5, 31.0, 34.0, 0x151515);
        // the stove: its legs, its belly, its door with the grate, the pipe up through the ceiling
        let (x, y) = (STOVE[0], STOVE[1]);
        self.bx(P, x - 20.0, x + 20.0, y - 20.0, y + 20.0, 0.0, 1.5, 0x6f6a60);
        for (u, v) in [(-11.0, -11.0), (8.0, -11.0), (-11.0, 8.0), (8.0, 8.0)] {
            self.bx(P, x + u, x + u + 3.0, y + v, y + v + 3.0, 1.5, 9.0, 0x1d1c1a);
        }
        self.bx(P, x - 14.0, x + 14.0, y - 14.0, y + 14.0, 9.0, 36.0, 0x262522);
        self.bx(P, x - 16.0, x + 16.0, y - 16.0, y + 16.0, 36.0, 40.0, 0x34322e);
        self.bx(P, x - 8.0, x + 8.0, y + 14.0, y + 15.5, 14.0, 28.0, 0x3d3a34);
        self.bx(P, x - 5.0, x + 5.0, y + 15.5, y + 16.0, 17.0, 20.0, 0x8a4a26);
        self.rod(P, (x, y - 4.0, 40.0), (x, y - 4.0, STOREY - 8.0), 5.0, 0x2b2a27);
        self.bx(P, x + 20.0, x + 34.0, y - 8.0, y + 8.0, 0.0, 12.0, 0x5a4330); // wood for it
        // tins on the table and a shelf of them on the back wall
        for k in 0..3 {
            let u = 375.0 + (k as f64) * 11.0;
            self.rod(MAT_ENAMEL | MAT_INDOOR, (u, 219.0, 25.0), (u, 219.0, 33.0), 3.4, 0xa7a9a4);
        }
        self.rod(MAT_ENAMEL | MAT_INDOOR, (412.0, 233.0, 25.0), (412.0, 233.0, 32.0), 3.6, 0x8a3a2c);
        self.bx(W, 312.0, 384.0, OUTER_T + 0.5, 22.0, 70.0, 73.0, 0x6a4a30);
        for k in 0..8 {
            let u = 318.0 + (k as f64) * 8.5;
            self.rod(MAT_ENAMEL | MAT_INDOOR, (u, 17.0, 73.0), (u, 17.0, 81.0), 3.3, if k % 3 == 0 { 0x8a3a2c } else { 0x9b9d97 });
        }
        // the map on the back wall: paper, the island, the ring round the tower
        self.bx(P, 150.0, 254.0, OUTER_T + 0.5, OUTER_T + 1.5, 52.0, 112.0, 0xd9d0b2);
        let coast = [(164.0, 80.0), (172.0, 98.0), (188.0, 96.0), (198.0, 107.0), (214.0, 101.0), (232.0, 103.0), (236.0, 90.0), (246.0, 78.0), (230.0, 70.0), (224.0, 58.0), (206.0, 64.0), (192.0, 56.0), (180.0, 68.0)];
        let (mid, behind, green) = (self.at(204.0, OUTER_T + 2.2, 82.0), self.at(204.0, 0.0, 82.0), self.pal.hex(0x9aa878));
        self.b.mat = P;
        for k in 0..coast.len() {
            let (u, v) = (coast[k], coast[(k + 1) % coast.len()]);
            let (p, q) = (self.at(u.0, OUTER_T + 2.2, u.1), self.at(v.0, OUTER_T + 2.2, v.1));
            crate::shapes::tri_pts(self.b, mid, p, q, behind, green);
        }
        self.rod(P, (176.0, OUTER_T + 3.0, 72.0), (210.0, OUTER_T + 3.0, 90.0), 0.7, 0x6b5a40);
        self.dial(P, 204.0, OUTER_T + 3.2, 86.0, 3.5, self.pal.hex(0xa23a2c));
        // a rug, a coat on the wall, the bed's blanket thrown back
        self.bx(P, 200.0, 330.0, 270.0, 340.0, 0.0, 0.8, 0x7a3b32);
        self.bx(P, 212.0, 318.0, 280.0, 330.0, 0.8, 1.3, 0x8f6a44);
        self.bx(P, 424.0, 464.0, 70.0, 108.0, 20.5, 23.0, 0x4f5a45);
    }

    fn store(&mut self) {
        const W: u8 = MAT_WOOD | MAT_INDOOR;
        const M: u8 = MAT_ENAMEL | MAT_INDOOR;
        self.bx(W, 500.0, 536.0, 400.0, 432.0, 0.0, 34.0, 0x80683f);
        self.bx(W, 542.0, 572.0, 408.0, 432.0, 0.0, 24.0, 0x735d3a);
        self.bx(M, 596.0, 622.0, 404.0, 430.0, 0.0, 28.0, 0x54634f);
        for level in [54.0, 82.0] {
            self.bx(W, 496.0, 598.0, 421.0, 435.5, level, level + 3.0, 0x6a4a30);
        }
        // coils of wire on the floor
        for k in 0..3 {
            let z = (k as f64) * 3.0;
            self.bx(M, 516.0 + z, 540.0 - z, 60.0 + z, 84.0 - z, z, z + 3.0, 0x6b4a33);
        }
    }
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let ground = s.base + GROUND_UP;
    let mut d = Draw { b: b, fr: fr, pal: pal, s: s, floor: ground };
    d.apparatus();
    d.generator();
    d.floor = ground + STOREY;
    d.operator();
    d.store();
    d.b.mat = MAT_PLAIN;
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let p = plan(s);
    for k in 0..p.floors.len() {
        for o in p.floors[k].openings.iter() {
            if o.kind == OPEN_INNER {
                continue;
            }
            let (side, start) = if o.along_i { (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d) };
            let u = start + (o.from + o.to) * wharf::CELL * 0.5;
            if o.kind == OPEN_WINDOW {
                let glass = if k == 0 { TALL } else { GLASS };
                rich_window(b, fr, pal, s, side, u, s.level(k as i32) + SILL, (o.to - o.from) * wharf::CELL * 0.5, glass, near);
            } else {
                crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, ajar);
            }
        }
    }
}

// The roof, the brickwork's trim, the name over the door, the chimney, the exhaust, and where the feeder and the fuel come in.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    crate::town::roof_on(b, fr, pal, s, wall_material(s));
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    let top = s.top();
    let stone = pal.hex(0xb3ad9f);
    // a cornice under the eaves and a band between the storeys, round all four walls
    let upper = s.level(1) + GROUND_UP;
    b.mat = MAT_CONCRETE;
    for (z0, z1, out) in [(upper - 7.0, upper + 1.0, 2.0), (top - 9.0, top + 1.0, 4.0)] {
        fr.cuboid(b, a0 - out, a1 + out, f1, f1 + out, z0, z1, stone);
        fr.cuboid(b, a0 - out, a1 + out, f0 - out, f0, z0, z1, stone);
        fr.cuboid(b, a0 - out, a0, f0, f1, z0, z1, stone);
        fr.cuboid(b, a1, a1 + out, f0, f1, z0, z1, stone);
    }
    // РАДИО over the door, on an enamel board gone brown at the edges
    let door = a0 + 240.0;
    let z = s.base + 110.0;
    b.mat = MAT_PLAIN;
    fr.cuboid(b, door - 66.0, door + 66.0, f1, f1 + 3.0, z - 16.0, z + 16.0, pal.hex(0x6b4a33));
    fr.cuboid(b, door - 62.0, door + 62.0, f1 + 3.0, f1 + 4.0, z - 13.0, z + 13.0, pal.hex(0xd9d3bd));
    {
        let origin = fr.at(door, f1 + 4.8, z);
        // (who faces the front has its `a` running to his left)
        let right = (fr.at(door - 100.0, f1, z) - fr.at(door, f1, z)) * 1.0;
        let normal = (fr.at(door, f1 + 100.0, z) - fr.at(door, f1, z)) * 1.0;
        cyrillic::add_text(b, origin, right, Vec3::new(0.0, 1.0, 0.0), normal, &[19, 3, 7, 11, 17], 1.12, 0.19, 0.016, pal.hex(0x8c2a20));
    }
    // the chimney over the operator's stove
    let (ca, cf) = (a0 + STOVE[0], f0 + STOVE[1] - 4.0);
    b.mat = MAT_BRICK;
    fr.cuboid(b, ca - 13.0, ca + 13.0, cf - 13.0, cf + 13.0, top, top + 58.0, wall_colour(pal, s));
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, ca - 16.0, ca + 16.0, cf - 16.0, cf + 16.0, top + 58.0, top + 64.0, stone);
    // the engine's exhaust up the far end wall, and its cap
    let ex = f0 + 140.0;
    let base = s.base;
    b.mat = MAT_PLAIN;
    let iron = pal.hex(0x4b4d48);
    let ground = base + GROUND_UP;
    fr.cuboid(b, a1 + 0.5, a1 + 12.0, ex - 6.0, ex + 6.0, ground + 102.0, ground + 114.0, iron);
    fr.cuboid(b, a1 + 8.0, a1 + 20.0, ex - 6.0, ex + 6.0, ground + 102.0, top + 34.0, iron);
    fr.cuboid(b, a1 + 5.0, a1 + 23.0, ex - 9.0, ex + 9.0, top + 34.0, top + 39.0, iron);
    // the bushing where the feeder comes in at the end towards the tower
    let y = f0 + FEEDER_IN[0];
    let h = base + FEEDER_IN[1];
    fr.cuboid(b, a0 - 4.0, a0, y - 12.0, y + 12.0, h - 12.0, h + 12.0, iron);
    fr.cuboid(b, a0 - 12.0, a0 - 4.0, y - 4.0, y + 4.0, h - 4.0, h + 4.0, pal.hex(0xd8d4c6));
    if !near {
        return;
    }
    // stone heads and sills of the windows
    b.mat = MAT_CONCRETE;
    let p = plan(s);
    for k in 0..p.floors.len() {
        for o in p.floors[k].openings.iter() {
            if o.kind != OPEN_WINDOW {
                continue;
            }
            let glass = if k == 0 { TALL } else { GLASS };
            let foot = s.level(k as i32) + SILL;
            // (the sill holds the lower part of `rich_window`'s wooden one in it, and touches the thinner one of the opened house)
            for (z0, z1, out, more) in [(foot - 8.8, foot - 3.5, 10.0, 9.5), (foot + glass + 5.5, foot + glass + 12.0, 4.0, 8.0)] {
                let (lo, hi) = (o.from * wharf::CELL - more, o.to * wharf::CELL + more);
                if o.along_i {
                    let (v0, v1) = if o.at == 0.0 { (f0 - out, f0) } else { (f1, f1 + out) };
                    fr.cuboid(b, a0 + lo, a0 + hi, v0, v1, z0, z1, stone);
                } else {
                    let (v0, v1) = if o.at == 0.0 { (a0 - out, a0) } else { (a1, a1 + out) };
                    fr.cuboid(b, v0, v1, f0 + lo, f0 + hi, z0, z1, stone);
                }
            }
        }
    }
    // downpipes at the front corners
    b.mat = MAT_PLAIN;
    for a in [a0 + 10.0, a1 - 14.0] {
        fr.cuboid(b, a, a + 4.0, f1 + 1.0, f1 + 5.0, base - 6.0, top - 9.0, iron);
    }
}

// The chimney and the exhaust's head, over everybody: an aeroplane minds them.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    for (a, f, half) in [(a0 + STOVE[0], f0 + STOVE[1] - 4.0, 16.0), (a0 + s.w + 14.0, f0 + 140.0, 9.0)] {
        let mut o = Obstacle::new(KIND_BOX);
        let (x, y) = to_world(s, a, f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = half;
        o.hv = half;
        o.z0 = s.top();
        o.top = s.top() + 64.0;
        o.rooftop = true;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    }
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == APPARATUS {
        Some(pal.hex(0x93a48f))
    } else if room == GENERATOR {
        Some(pal.hex(0x8d8b80))
    } else if room == OPERATOR {
        Some(pal.hex(0xc2a678))
    } else if room == STORE {
        Some(pal.hex(0xaaa598))
    } else {
        None
    }
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == APPARATUS {
        Some((1, 2, &[item::TAPE, item::BATTERIES, item::SCRAP]))
    } else if room == GENERATOR {
        Some((1, 2, &[item::SCRAP, item::TAPE, item::BATTERIES]))
    } else if room == OPERATOR {
        Some((2, 3, &[item::BATTERIES, item::TAPE, item::WATER, item::BEANS, item::SOUP]))
    } else if room == STORE {
        Some((2, 3, &[item::BEANS, item::SOUP, item::CRACKERS, item::WATER, item::BATTERIES]))
    } else {
        None
    }
}
