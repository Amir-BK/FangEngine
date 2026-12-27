// bunker - the command post under the mountains and the hut over its way in (docs/design/bunker.md), houses of wharf.rs. The hut is a lot of the
// island (worldgen's bunker.rs says where): weathered boards, a bench, a trap door in the floor. The bunker is no lot: `below` makes it from the
// hut, and town.rs opens it with the hut. Two storeys of concrete under ground that nobody has touched. What a house under the ground needs
// of the others is little: HouseWalk::buried and ::well (housewalk.rs), and `World::under`, which says whether a place is in it and not in the
// hill, so that whoever asks how high the ground is (the camera, bullets, trees) knows when that is over his head.
//
// Places are the plan's, in units: x along the front, y from the back wall to the front; heights over a storey's floor. The ground
// storey, 0, is the deeper one.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_INDOOR, MAT_LAMP, MAT_LIT, MAT_PLASTER, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use survival::item::{self, ItemId};
use worldgen::bunker::{DEEP, DOWN, SHAFT, SHAFT_IN_HUT, WELL, WIDE};
use worldgen::civic::{BUNKER, BUNKER_SHED};
use worldgen::furnish::{Piece, BASIN, BED, BOOKSHELF, CHAIR, COUNTER, DESK, DRESSER, FRIDGE, NIGHTSTAND, STOVE, TABLE, TOILET, WARDROBE};
use worldgen::hash::Seed;
use worldgen::houseplan::{HousePlan, FORM_STRAIGHT, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};
use worldgen::terrain::{Cache, Ctx};

use crate::civic::SERVICE;
use crate::doors::{DoorAt, Doors};
use crate::gfx::Pal;
use crate::housewalk::{to_local, to_world, Block, Cut, HouseWalk, GROUND_UP, HATCH, OUTER_T};
use crate::ladders::Mount;
use crate::shapes::{link, quad_pts, SCALE};
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, Make};
use crate::world::World;

pub const HUT: u8 = SERVICE + 100;
// upstairs
pub const PASSAGE: u8 = SERVICE + 101;
pub const BUNKS: u8 = SERVICE + 102;
pub const OFFICER: u8 = SERVICE + 103;
pub const INFIRMARY: u8 = SERVICE + 104;
pub const GUARD: u8 = SERVICE + 105;
pub const ENTRY: u8 = SERVICE + 106;
pub const MESS: u8 = SERVICE + 107;
pub const WASH: u8 = SERVICE + 108;
// and below
pub const COMMAND: u8 = SERVICE + 109;
pub const RADIO: u8 = SERVICE + 110;
pub const POWER_ROOM: u8 = SERVICE + 111;
pub const STORES: u8 = SERVICE + 112;
pub const ARMOURY: u8 = SERVICE + 113;
pub const PUMPS: u8 = SERVICE + 114;

const HUT_STOREY: f64 = 104.0;
const STOREY: f64 = 104.0;
const LEAF: f64 = 4.0; // the trap door's thickness
const SHAFT_T: f64 = 4.0; // and that of the shaft's lining
const BEHIND: f64 = 4.0; // from the rungs to the shaft's wall
const RUNGS: f64 = 13.0; // from the rungs to a climber's middle (ladders.rs, AWAY)

pub fn is(civic: u8) -> bool {
    civic == BUNKER_SHED || civic == BUNKER
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = if s.civic == BUNKER { 2 } else { 1 };
    s.pitched = s.civic == BUNKER_SHED;
    s.ridge_lat = true;
    s.wi = 1;
    s.ri = 3;
    s
}

// The bunker under a hut.
pub fn below(hut: &HouseSpec) -> HouseSpec {
    let a = hut.shift - hut.w * 0.5 + SHAFT_IN_HUT[0] - SHAFT[0] + WIDE * 0.5;
    let f = hut.front_b - hut.d + SHAFT_IN_HUT[1] - SHAFT[1] + DEEP * 0.5;
    let (x, y) = to_world(hut, a, f);
    let high = crate::sites::height_of(BUNKER, 2);
    spec(HouseSpec { civic: BUNKER, lcx: x, lcy: y, w: WIDE, d: DEEP, front_b: DEEP * 0.5, shift: 0.0, base: hut.base - DOWN - high, ..*hut })
}

// The shaft in the frame of the house `s`, the hut or the bunker: from the bunker's ceiling to the hut's floor.
fn well(s: &HouseSpec) -> Block {
    let (at, bottom, floor) = if s.civic == BUNKER { (SHAFT, s.top() - 1.0, s.top() + DOWN + GROUND_UP) } else { (SHAFT_IN_HUT, s.base - DOWN - 1.0, s.base + GROUND_UP) };
    wharf::block(s, at[0] - WELL, at[0] + WELL, at[1] - WELL, at[1] + WELL, bottom, floor)
}

pub fn dig(h: &mut HouseWalk) {
    if is(h.spec.civic) {
        h.well = Some(well(&h.spec));
        h.buried = h.spec.civic == BUNKER;
    }
}

// ---- where it is in the world -----------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Deep {
    pub hut: HouseSpec,
    pub house: HouseSpec,
    pub at: (f64, f64), // the hut's middle: its chunk draws both
    well: Block, // in the hut's frame
}

pub fn deep(cache: &Cache, seed: &Seed) -> Option<Deep> {
    let lot = cache.laid(seed)?.lots.last()?;
    if lot.civic != BUNKER_SHED {
        return None;
    }
    let hut = crate::town::organic_spec_of(seed, lot);
    Some(Deep { hut: hut, house: below(&hut), at: (lot.px, lot.py), well: well(&hut) })
}

impl Deep {
    // Before the hut's door, looking at it.
    pub fn before(&self) -> (f64, f64, f32) {
        let s = &self.hut;
        let (x, y) = to_world(s, s.door(), s.front_b + 170.0);
        (x, y, fang::math::atan2(s.fx as f32, s.fy as f32))
    }

    // Is the point in the shaft, under the hut's floor?
    pub fn in_well(&self, x: f64, y: f64, z: f64) -> bool {
        let (a, f) = to_local(&self.hut, x, y);
        z < self.well.z1 && z > self.house.base && self.well.has(a, f)
    }

    pub fn has(&self, x: f64, y: f64, z: f64) -> bool {
        if z >= self.well.z1 || (x - self.hut.lcx).abs() > 2.0 * WIDE || (y - self.hut.lcy).abs() > 2.0 * WIDE {
            return false;
        }
        if z > self.house.top() {
            return self.in_well(x, y, z);
        }
        let (a, f) = to_local(&self.house, x, y);
        a.abs() <= WIDE * 0.5 && f.abs() <= DEEP * 0.5 && z > self.house.base - 40.0
    }
}

impl World {
    // Is (x, y, z) in the bunker or its shaft: with the ground over it, and not in it? (Whether or not its rooms are there just now.)
    pub fn under(&self, x: f64, y: f64, z: f64) -> bool {
        match &self.deep {
            Some(d) => self.houses && d.has(x, y, z),
            None => false,
        }
    }

    // Does one see down the shaft?
    pub fn hatch_open(&self) -> bool {
        let slot = match self.deep.and_then(|d| self.get((d.at.0 / 1000.0).floor() as i32, (d.at.1 / 1000.0).floor() as i32)) {
            Some(i) => i,
            None => return false,
        };
        self.slots[slot].open.iter().any(|h| h.pit().is_some())
    }

    // Is a door the trap door? (One does not step out of that to shut it, nor bar it.)
    pub fn is_hatch(&self, at: DoorAt) -> bool {
        let h = &self.slots[at.slot].open[at.house];
        h.cuts[h.doors[at.n].cut].side == HATCH
    }

    // Is (x, y, z) in the earth?
    pub fn in_earth(&self, x: f64, y: f64, z: f64) -> bool {
        z < self.footing(x, y) && !self.under(x, y, z)
    }

    // The ground under who is at (x, y, z), where no house has a floor for him: in the bunker, while its rooms are not there, what he stands on.
    pub fn bare_ground(&self, x: f64, y: f64, z: f64) -> f64 {
        if self.under(x, y, z) { z } else { self.footing(x, y) }
    }
}

// The hole that the ground has for the shaft: its corners round, in units of the chunk at (ox, oy). None where there is none.
pub fn opening(ctx: &Ctx, ox: f64, oy: f64) -> Option<[(f64, f64); 4]> {
    let k = (0..ctx.olots.len()).find(|&k| ctx.olots[k].civic == BUNKER_SHED)?;
    let hut = crate::town::organic_spec_of(&ctx.seed, &ctx.olots[k]);
    if crate::town::house_gone(&ctx.edits, &hut) {
        return None;
    }
    let w = well(&hut);
    let at = |a: f64, f: f64| {
        let (x, y) = to_world(&hut, a, f);
        (x - ox, y - oy)
    };
    Some([at(w.a0, w.f0), at(w.a1, w.f0), at(w.a1, w.f1), at(w.a0, w.f1)])
}

// Does it reach into the cell of the ground whose low corner is (x, y)?
pub fn meets(m: &[(f64, f64); 4], x: f64, y: f64) -> bool {
    let (mut lo, mut hi) = (m[0], m[0]);
    for p in m {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    hi.0 > x && lo.0 < x + 100.0 && hi.1 > y && lo.1 < y + 100.0
}

// One triangle of the ground (three of the batch's vertices) without the hole `m`: what lies beyond each of its sides in turn.
pub fn less_mouth(b: &mut Batch, m: &[(f64, f64); 4], t: [u32; 3], col: Color) {
    let p = [b.positions[t[0] as usize], b.positions[t[1] as usize], b.positions[t[2] as usize]];
    let flat = |v: Vec3| (v.x as f64 / SCALE, v.z as f64 / SCALE);
    let smooth = b.smooth_colors.len() == b.positions.len();
    let (q0, q1, q2) = (flat(p[0]), flat(p[1]), flat(p[2]));
    let area = (q1.0 - q0.0) * (q2.1 - q0.1) - (q1.1 - q0.1) * (q2.0 - q0.0);
    let mut left = vec![q0, q1, q2];
    let mid = ((m[0].0 + m[2].0) * 0.5, (m[0].1 + m[2].1) * 0.5);
    for k in 0..4 {
        let (u, v) = (m[k], m[(k + 1) % 4]);
        let (mut a, mut c) = (v.1 - u.1, u.0 - v.0);
        if a * (mid.0 - u.0) + c * (mid.1 - u.1) < 0.0 {
            a = -a;
            c = -c;
        }
        let d = -(a * u.0 + c * u.1); // >= 0 on the hole's side
        let out = crate::town::clip_plane(&left, -a, -c, -d);
        left = crate::town::clip_plane(&left, a, c, d);
        if out.len() >= 3 {
            let first = b.positions.len() as u32;
            for o in out.iter() {
                let w1 = (((o.0 - q0.0) * (q2.1 - q0.1) - (o.1 - q0.1) * (q2.0 - q0.0)) / area) as f32;
                let w2 = (((q1.0 - q0.0) * (o.1 - q0.1) - (q1.1 - q0.1) * (o.0 - q0.0)) / area) as f32;
                let w0 = 1.0 - w1 - w2;
                b.add_vertex(p[0] * w0 + p[1] * w1 + p[2] * w2);
                if smooth {
                    let c = [b.smooth_colors[t[0] as usize], b.smooth_colors[t[1] as usize], b.smooth_colors[t[2] as usize]];
                    let n = [b.smooth_normals[t[0] as usize], b.smooth_normals[t[1] as usize], b.smooth_normals[t[2] as usize]];
                    let k = if w0 >= w1 && w0 >= w2 { 0 } else if w1 >= w2 { 1 } else { 2 }; // (under the hut's floor)
                    b.smooth_colors.push(c[k]);
                    b.smooth_normals.push((n[0] * w0 + n[1] * w1 + n[2] * w2).normalized());
                }
            }
            for i in 1..(out.len() as u32 - 1) {
                b.add_tri(first, first + i, first + i + 1, col);
            }
        }
        if left.len() < 3 {
            return;
        }
    }
}

// ---- the trap door and the ladder -------------------------------------------------------------------------------------------

// The leaf open: it leans against the back wall. Its hinge and its free end, in the hut's frame: (f, z).
fn leant(h: &Block) -> [(f64, f64); 2] {
    let (f, z) = (h.f0 - 1.5, h.z1 + 1.0);
    let far = f - 19.0;
    let long = h.f1 - h.f0;
    [(f, z), (far, z + (long * long - (f - far) * (f - far)).sqrt())]
}

// Hangs it, as a door of the hut that lies flat: how it was left, who may work it and what it stops are a door's (doors.rs).
pub fn hang_hatch(h: &mut HouseWalk, doors: &Doors) {
    let w = match h.well {
        Some(w) if !h.buried && doors.worked => w,
        _ => return,
    };
    h.cuts.push(Cut { floor: h.storeys, door: true, front: false, along_i: true, lo: w.a0, hi: w.a1, t0: w.f0, t1: w.f1, z0: w.z1 - LEAF, z1: w.z1, side: HATCH });
    let [hinge, free] = leant(&w);
    let rest = Block::new(w.a0, w.a1, free.0, hinge.0, hinge.1, free.1);
    h.hang(doors, h.cuts.len() - 1, -1.0, -1.0, false, rest, false);
}

// The leaf, `t` 0 shut to 1 open: boards on two battens, a ring to lift it by.
pub(crate) fn draw_leaf(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, t: f64, broken: bool) {
    let w = well(s);
    let t = t * t * (3.0 - 2.0 * t);
    let [hinge, free] = leant(&w);
    let full = ((free.1 - hinge.1) as f32).atan2((free.0 - hinge.0) as f32) as f64;
    let turn = (full * t) as f32;
    let (c, n) = (fang::math::cos(turn) as f64, fang::math::sin(turn) as f64);
    // (its hinge goes up onto the floor as it opens)
    let (hf, hz) = (w.f0 + 0.5 + (hinge.0 - w.f0 - 0.5) * t, w.z1 - 0.4 + (hinge.1 - w.z1 + 0.4) * t);
    // u from the hinge to the free end, v over its upper face
    let at = |a: f64, u: f64, v: f64| fr.at(a, hf + c * u - n * v, hz + n * u + c * v);
    let mut slab = |mat: u8, a: [f64; 2], u: [f64; 2], v: [f64; 2], col: Color| {
        b.mat = mat | MAT_INDOOR;
        let inside = at((a[0] + a[1]) * 0.5, (u[0] + u[1]) * 0.5, (v[0] + v[1]) * 0.5);
        let p = |i: usize, j: usize, k: usize| at(a[i], u[j], v[k]);
        quad_pts(b, p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1), inside, col);
        quad_pts(b, p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0), inside, col);
        for (i, q) in [([0, 0], [1, 0]), ([1, 0], [1, 1]), ([1, 1], [0, 1]), ([0, 1], [0, 0])] {
            quad_pts(b, p(i[0], i[1], 0), p(q[0], q[1], 0), p(q[0], q[1], 1), p(i[0], i[1], 1), inside, col);
        }
    };
    let long = 2.0 * WELL - 1.0;
    let wood = pal.hex(0x6f5c46);
    let board = (w.a1 - w.a0 - 1.0) / 5.0;
    for k in 0..5 {
        if broken && k % 2 == 1 {
            continue;
        }
        let a = w.a0 + 0.5 + board * (k as f64);
        let u1 = if broken { long * (0.2 + 0.11 * (k as f64)) } else { long };
        slab(MAT_WOOD, [a + 0.3, a + board - 0.3], [0.0, u1], [-2.4, 0.0], wood.scaled([1.0, 0.92, 1.05, 0.95, 1.02][k]));
    }
    if broken {
        return;
    }
    for u in [8.0, long - 12.0] {
        slab(MAT_WOOD, [w.a0 + 3.0, w.a1 - 3.0], [u, u + 5.0], [-4.0, -2.4], wood.scaled(0.75));
    }
    let iron = pal.hex(0x4a4138);
    let am = (w.a0 + w.a1) * 0.5;
    for a in [w.a0 + 9.0, w.a1 - 12.0] {
        slab(MAT_PLAIN, [a, a + 3.0], [0.0, 20.0], [0.0, 0.5], iron); // the hinges' straps
    }
    slab(MAT_PLAIN, [am - 4.5, am + 4.5], [long - 14.0, long - 5.0], [0.0, 0.4], iron);
    for (a, u) in [([am - 3.5, am + 3.5], [long - 13.0, long - 11.8]), ([am - 3.5, am + 3.5], [long - 7.2, long - 6.0]), ([am - 3.5, am - 2.3], [long - 13.0, long - 6.0]), ([am + 2.3, am + 3.5], [long - 13.0, long - 6.0])] {
        slab(MAT_PLAIN, a, u, [0.4, 1.4], iron.scaled(1.5));
    }
}

// The ladder of the hut: on the shaft's wall towards the door, so that one climbs out with the door before him.
pub fn mount(s: &HouseSpec) -> Mount {
    let w = well(s);
    let under = below(s);
    let deck = s.base + GROUND_UP;
    Mount { a: (w.a0 + w.a1) * 0.5, f: w.f1 - BEHIND - RUNGS, oa: 0.0, of: -1.0, back: BEHIND, deep: 4.0, foot: under.level(1) + GROUND_UP, deck: deck, crest: deck, over: RUNGS + BEHIND + 4.0 + 13.0 }
}

// ---- the houses -------------------------------------------------------------------------------------------------------------

pub fn storey(civic: u8) -> Option<f64> {
    if civic == BUNKER { Some(STOREY) } else if civic == BUNKER_SHED { Some(HUT_STOREY) } else { None }
}

// The colours of the hut: nobody has painted it for a long time, and one does not see it from afar.
pub fn weathered(pal: &Pal, s: &HouseSpec) -> Pal {
    let mut p = pal.clone();
    if s.civic == BUNKER {
        // steel, in the grey-green it was painted
        p.marker = pal.hex(0x6f7770);
        p.door = pal.hex(0x56625a);
        return p;
    }
    p.marker = pal.hex(0x5f5445);
    p.door = pal.hex(0x5c4c3a);
    p.kerb = pal.hex(0x7d7a70);
    for i in 0..p.roofs.len() {
        p.roofs[i] = pal.hex(0x554a3e);
    }
    p
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    pal.hex(if s.civic == BUNKER { 0x7f8079 } else { 0x776a58 })
}

pub fn wall_material(s: &HouseSpec) -> u8 {
    if s.civic == BUNKER { MAT_CONCRETE } else { MAT_SIDING }
}

pub fn rise(s: &HouseSpec) -> Option<f64> {
    if s.civic == BUNKER_SHED { Some(58.0) } else { None }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    if s.civic == BUNKER_SHED {
        let mut m = Make::new();
        m.room(HUT, vec![[0.0, 0.0, w, h]]);
        m.hole(OPEN_FRONT, true, h, SHAFT_IN_HUT[0], 21.0, 0, -1);
        m.hole(OPEN_WINDOW, false, w, 92.0, 20.0, 0, -1);
        return HousePlan { cw: cw, ch: ch, floors: vec![m.f] };
    }
    // Both storeys: a passage from end to end, wider at the end where the stairs are, and rooms on both sides of it.
    const BACK: f64 = 17.0;
    const FRONT: f64 = 22.0;
    const STAIRS: f64 = 38.0;
    let storey = |kinds_back: &[(u8, f64, f64)], kinds_front: &[(u8, f64, f64)]| {
        let mut m = Make::new();
        m.room(PASSAGE, vec![[0.0, BACK, w, FRONT], [STAIRS, 0.0, w, BACK]]);
        m.wall(true, BACK + 0.5, 0.0, STAIRS + 0.5);
        m.wall(false, STAIRS + 0.5, 0.0, BACK + 0.5);
        m.wall(true, FRONT + 0.5, 0.0, w);
        // (each room: its kind, where it ends, where its door is; the first begins at the end of the house)
        for (list, along, y0, y1) in [(kinds_back, BACK + 0.5, 0.0, BACK), (kinds_front, FRONT + 0.5, FRONT, h)] {
            let mut from = 0.0;
            for &(kind, to, door) in list {
                m.room(kind, vec![[from, y0, to, y1]]);
                let n = m.f.rooms.len() as i32 - 1;
                m.hole(OPEN_INNER, true, along, door, 22.0, if y0 == 0.0 { n } else { 0 }, if y0 == 0.0 { 0 } else { n });
                if to < STAIRS || (y0 > 0.0 && to < w) {
                    m.wall(false, to + 0.5, if y0 == 0.0 { 0.0 } else { FRONT + 0.5 }, if y0 == 0.0 { BACK + 0.5 } else { h });
                }
                from = to;
            }
        }
        m
    };
    let mut low = storey(&[(COMMAND, 24.0, 200.0), (RADIO, STAIRS, 500.0)], &[(POWER_ROOM, 14.0, 120.0), (STORES, 30.0, 360.0), (ARMOURY, 42.0, 584.0), (PUMPS, w, 735.0)]);
    low.stair([45.5, 5.0, 49.25, 16.0], 0, FORM_STRAIGHT);
    let mut high = storey(&[(BUNKS, 14.0, 130.0), (OFFICER, 24.0, 330.0), (INFIRMARY, STAIRS, 500.0)], &[(GUARD, 12.0, 110.0), (ENTRY, 26.0, 370.0), (MESS, 42.0, 550.0), (WASH, w, 735.0)]);
    // from the guard's room one gets straight to who comes down the ladder
    high.hole(OPEN_INNER, false, 12.5, 470.0, 22.0, 4, 5);
    HousePlan { cw: cw, ch: ch, floors: vec![low.f, high.f] }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let mut put = |what: u8, x: f64, y: f64, size: [f64; 3], turn: u8| wharf::piece(seed, floor, room, what, x, y, size, turn, out);
    const LOCKER: [f64; 3] = [38.0, 20.0, 62.0];
    const SEAT: [f64; 3] = [15.0, 15.0, 30.0];
    let (far, front) = (WIDE - OUTER_T, DEEP - OUTER_T); // the inner faces of the end and of the front wall
    match kind {
        HUT => {
            put(DESK, s.w - OUTER_T - 14.0, 92.0, [96.0, 28.0, 27.0], 3);
            put(WARDROBE, s.w - OUTER_T - 22.0, s.d - OUTER_T - 10.5, LOCKER, 2);
        }
        BUNKS => {
            for x in [38.0, 112.0, 186.0] {
                put(BED, x, 62.0, [46.0, 96.0, 20.0], 0);
            }
            put(WARDROBE, 23.0, 160.0, LOCKER, 1);
            put(WARDROBE, 23.0, 200.0, LOCKER, 1);
            put(WARDROBE, 23.0, 240.0, LOCKER, 1);
            put(WARDROBE, 218.0, 180.0, LOCKER, 3);
        }
        OFFICER => {
            put(BED, 362.0, 62.0, [46.0, 96.0, 20.0], 0);
            put(NIGHTSTAND, 326.0, 23.0, [22.0, 20.0, 22.0], 0);
            put(DESK, 256.0, 90.0, [90.0, 38.0, 26.0], 1);
            put(CHAIR, 290.0, 90.0, SEAT, 3);
            put(BOOKSHELF, 243.0, 190.0, [60.0, 14.0, 60.0], 1);
            put(WARDROBE, 378.0, 200.0, LOCKER, 3);
        }
        INFIRMARY => {
            put(BED, 424.0, 62.0, [46.0, 96.0, 20.0], 0);
            put(BED, 500.0, 62.0, [46.0, 96.0, 20.0], 0);
            put(WARDROBE, 582.0, 23.0, LOCKER, 0);
            put(COUNTER, 599.0, 130.0, [100.0, 26.0, 27.0], 3);
            put(DRESSER, 407.0, 200.0, [56.0, 22.0, 40.0], 1);
        }
        GUARD => {
            put(DESK, 100.0, front - 20.0, [96.0, 38.0, 26.0], 2);
            put(CHAIR, 100.0, front - 56.0, SEAT, 0);
            put(WARDROBE, 23.0, 420.0, LOCKER, 1);
            put(WARDROBE, 23.0, 460.0, LOCKER, 1);
            put(TABLE, 40.0, 530.0, [56.0, 40.0, 25.0], 1);
        }
        ENTRY => {
            put(WARDROBE, 409.0, 450.0, LOCKER, 3);
            put(COUNTER, 407.0, 540.0, [80.0, 26.0, 27.0], 3);
        }
        MESS => {
            put(TABLE, 540.0, 470.0, [120.0, 40.0, 25.0], 0);
            for x in [505.0, 540.0, 575.0] {
                put(CHAIR, x, 438.0, SEAT, 0);
                put(CHAIR, x, 502.0, SEAT, 2);
            }
            put(COUNTER, 500.0, front - 13.0, [110.0, 26.0, 27.0], 2);
            put(STOVE, 580.0, front - 13.0, [30.0, 26.0, 28.0], 2);
            put(FRIDGE, 650.0, front - 10.5, [24.0, 20.0, 56.0], 2);
            put(BOOKSHELF, 434.5, 560.0, [60.0, 14.0, 60.0], 1);
        }
        WASH => {
            put(TOILET, 700.0, front - 13.0, [17.0, 24.0, 25.0], 2);
            put(BASIN, far - 10.0, 430.0, [22.0, 18.0, 34.0], 3);
            put(BASIN, far - 10.0, 465.0, [22.0, 18.0, 34.0], 3);
        }
        COMMAND => {
            put(TABLE, 196.0, 150.0, [150.0, 76.0, 27.0], 0);
            put(CHAIR, 150.0, 98.0, SEAT, 0);
            put(CHAIR, 240.0, 202.0, SEAT, 2);
            put(DESK, 70.0, 32.0, [100.0, 38.0, 26.0], 0);
            put(CHAIR, 70.0, 66.0, SEAT, 2);
            put(DESK, 324.0, 32.0, [100.0, 38.0, 26.0], 0);
            put(CHAIR, 324.0, 66.0, SEAT, 2);
            put(BOOKSHELF, 20.0, 180.0, [70.0, 14.0, 60.0], 1);
            put(WARDROBE, 378.0, 190.0, LOCKER, 3);
        }
        RADIO => {
            put(DESK, 460.0, 32.0, [100.0, 38.0, 26.0], 0);
            put(CHAIR, 460.0, 66.0, SEAT, 2);
            put(WARDROBE, 406.0, 200.0, LOCKER, 1);
            put(DRESSER, 601.0, 200.0, [56.0, 22.0, 40.0], 3);
        }
        POWER_ROOM => {
            put(COUNTER, 26.0, 430.0, [90.0, 26.0, 27.0], 1);
            put(WARDROBE, 217.0, 560.0, LOCKER, 3);
        }
        STORES => {
            for y in [420.0, 486.0, 552.0] {
                put(BOOKSHELF, 242.5, y, [60.0, 14.0, 60.0], 1);
            }
            put(BOOKSHELF, 300.0, front - 7.5, [60.0, 14.0, 60.0], 2);
            put(BOOKSHELF, 366.0, front - 7.5, [60.0, 14.0, 60.0], 2);
            put(WARDROBE, 474.0, 420.0, LOCKER, 3);
        }
        ARMOURY => {
            put(WARDROBE, 502.0, 430.0, LOCKER, 1);
            put(WARDROBE, 502.0, 470.0, LOCKER, 1);
            put(WARDROBE, 502.0, 510.0, LOCKER, 1);
            put(COUNTER, 584.0, 500.0, [80.0, 30.0, 27.0], 0);
            put(DRESSER, 584.0, front - 11.5, [70.0, 22.0, 40.0], 2);
        }
        PUMPS => put(WARDROBE, far - 10.5, 390.0, LOCKER, 3),
        _ => {}
    }
}

// What stands on the floor besides the furniture: each a box of the plan, its height and its storey.
fn standing() -> [([f64; 4], f64, usize); 12] {
    [
        ([60.0, 176.0, 500.0, 566.0], 54.0, 0),   // the generator
        ([20.0, 200.0, 600.0, 628.0], 50.0, 0),   // its accumulators
        ([24.0, 48.0, 560.0, 584.0], 34.0, 0),    // a drum of fuel
        ([532.0, 612.0, 12.0, 44.0], 92.0, 0),    // the radio's cabinets
        ([700.0, 776.0, 520.0, 612.0], 78.0, 0),  // the water tank
        ([690.0, 716.0, 480.0, 518.0], 30.0, 0),  // the pump
        ([330.0, 372.0, 440.0, 476.0], 34.0, 0),  // crates in the store
        ([330.0, 360.0, 480.0, 508.0], 24.0, 0),
        ([630.0, 672.0, 580.0, 622.0], 30.0, 0),  // and in the armoury
        ([638.0, 672.0, 372.0, 410.0], 24.0, 0),
        ([208.0, 246.0, 588.0, 622.0], 30.0, 1),  // by the ladder
        ([690.0, 712.0, 372.0, 394.0], 60.0, 1),  // the boiler of the washroom
    ]
}

fn blocks(s: &HouseSpec) -> Vec<Block> {
    let mut out = Vec::new();
    for (r, high, floor) in standing() {
        let z = s.level(floor as i32) + GROUND_UP;
        out.push(wharf::block(s, r[0], r[1], r[2], r[3], z, z + high));
    }
    out
}

// Where nothing lies about: in what stands there, on the trap door and at the foot of its ladder.
pub fn kept_clear(s: &HouseSpec) -> Vec<Block> {
    let mut out = if s.civic == BUNKER { blocks(s) } else { Vec::new() };
    let w = well(s);
    let z = if s.civic == BUNKER { s.level(1) + GROUND_UP } else { w.z1 };
    out.push(Block::new(w.a0, w.a1, w.f0, w.f1, z, z + 6.0));
    out
}

pub fn fit(h: &mut HouseWalk) {
    let s = h.spec;
    if s.civic == BUNKER {
        h.pieces.extend(blocks(&s));
    } else if let Some(w) = h.well {
        // the shaft's lining stops who looks and shoots; nobody walks there
        for (a0, a1, f0, f1) in [(w.a0 - SHAFT_T, w.a1 + SHAFT_T, w.f0 - SHAFT_T, w.f0), (w.a0 - SHAFT_T, w.a1 + SHAFT_T, w.f1, w.f1 + SHAFT_T), (w.a0 - SHAFT_T, w.a0, w.f0, w.f1), (w.a1, w.a1 + SHAFT_T, w.f0, w.f1)] {
            h.solid.push(Block::new(a0, a1, f0, f1, w.z0, w.z1));
        }
    }
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    let c = match room {
        HUT => 0x8d7a62,
        PASSAGE | ENTRY => 0x8b9085,
        BUNKS | OFFICER | GUARD => 0x8d9079,
        INFIRMARY | WASH => 0xa9b3ab,
        MESS => 0xa39d85,
        COMMAND | RADIO => 0x7f8a7c,
        POWER_ROOM | PUMPS => 0x85847b,
        STORES | ARMOURY => 0x82857b,
        _ => return None,
    };
    Some(pal.hex(c))
}

// Of its ceilings and floors: bare concrete.
pub fn concrete(pal: &Pal) -> (Color, Color) {
    (pal.hex(0x7b7b75), pal.hex(0x6c6b66))
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    Some(match room {
        HUT => (1, 2, &[item::TWINE, item::TAPE, item::NAILS, item::SCRAP, item::CLOTH]),
        BUNKS => (2, 2, &[item::CLOTH, item::SOAP, item::CHOCOLATE, item::BATTERIES, item::DIRTY_CLOTHES]),
        OFFICER => (2, 2, &[item::BATTERIES, item::MRE, item::CHOCOLATE, item::AMMO_9]),
        INFIRMARY => (3, 2, &[item::BANDAGE, item::BANDAGE, item::MEDKIT, item::MEDKIT, item::SOAP, item::CLOTH]),
        GUARD => (1, 2, &[item::AMMO_556, item::AMMO_9, item::BATTERIES, item::RATION_BAR]),
        ENTRY => (0, 2, &[item::BATTERIES, item::TAPE]),
        MESS => (3, 2, &[item::MRE, item::MRE, item::BEANS, item::SOUP, item::CRACKERS, item::WATER, item::WATER]),
        WASH => (0, 2, &[item::SOAP]),
        COMMAND => (1, 2, &[item::BATTERIES, item::TAPE, item::CHOCOLATE]),
        RADIO => (2, 2, &[item::BATTERIES, item::BATTERIES, item::TAPE, item::SCRAP]),
        POWER_ROOM => (2, 2, &[item::SCRAP, item::TAPE, item::BATTERIES]),
        STORES => (4, 2, &[item::MRE, item::MRE, item::RATION_BAR, item::BEANS, item::WATER, item::WATER, item::BATTERIES, item::TAPE]),
        ARMOURY => (3, 2, &[item::AMMO_762, item::AMMO_556, item::AMMO_556, item::AMMO_9, item::SHELLS, item::AMMO_308]),
        PUMPS => (0, 2, &[item::SCRAP, item::TAPE]),
        _ => return None,
    })
}

// ---- its light --------------------------------------------------------------------------------------------------------------

// The lamps that still burn, off the accumulators: over a storey's floor at a place of the plan. `red`: an emergency lamp, else a white one.
#[derive(Clone, Copy)]
pub struct Lamp {
    pub x: f64,
    pub y: f64,
    pub floor: usize,
    pub red: bool,
    pub entry: bool, // at the foot of the ladder
}

pub const LAMP_UP: f64 = 90.0;
const ENTRY_LAMP: f64 = 370.0;

pub fn lamps() -> [Lamp; 9] {
    let l = |x: f64, y: f64, floor: usize, red: bool| Lamp { x: x, y: y, floor: floor, red: red, entry: x == ENTRY_LAMP };
    [
        l(ENTRY_LAMP, 480.0, 1, false), // over who comes down
        l(200.0, 320.0, 1, true),
        l(560.0, 320.0, 1, true),
        l(690.0, 60.0, 1, true), // the stairs
        l(550.0, 540.0, 1, false),
        l(200.0, 150.0, 0, false), // the map table
        l(200.0, 320.0, 0, true),
        l(560.0, 320.0, 0, true),
        l(120.0, 470.0, 0, true),
    ]
}

impl Deep {
    // Where a lamp is in the world.
    pub fn lamp(&self, l: &Lamp) -> [f64; 3] {
        let q = wharf::block(&self.house, l.x, l.x, l.y, l.y, 0.0, 0.0);
        let (x, y) = to_world(&self.house, q.a0, q.f0);
        [x, y, self.house.level(l.floor as i32) + GROUND_UP + LAMP_UP - 6.0]
    }
}

// ---- the picture ------------------------------------------------------------------------------------------------------------

const P: u8 = MAT_PLAIN | MAT_INDOOR;
const M: u8 = MAT_ENAMEL | MAT_INDOOR;
const W: u8 = MAT_WOOD | MAT_INDOOR;

struct Draw<'a> {
    b: &'a mut Batch,
    fr: &'a Frame,
    pal: &'a Pal,
    s: &'a HouseSpec,
    floor: f64,
}

impl Draw<'_> {
    fn bx(&mut self, mat: u8, x: [f64; 2], y: [f64; 2], z: [f64; 2], col: u32) {
        let q = wharf::block(self.s, x[0], x[1], y[0], y[1], self.floor + z[0], self.floor + z[1]);
        self.b.mat = mat;
        let c = self.pal.hex(col);
        self.fr.cuboid(self.b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, c);
    }

    fn at(&self, p: [f64; 3]) -> Vec3 {
        let q = wharf::block(self.s, p[0], p[0], p[1], p[1], 0.0, 0.0);
        self.fr.at(q.a0, q.f0, self.floor + p[2])
    }

    fn rod(&mut self, mat: u8, from: [f64; 3], to: [f64; 3], r: f32, col: u32) {
        self.b.mat = mat;
        let (p, q) = (self.at(from), self.at(to));
        let c = self.pal.hex(col);
        link(self.b, p, q, r, r, c);
    }

    fn glass(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], c: Color) {
        let q = wharf::block(self.s, x[0], x[1], y[0], y[1], self.floor + z[0], self.floor + z[1]);
        self.b.mat = MAT_LAMP | MAT_LIT;
        self.fr.cuboid(self.b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, c);
    }

    fn crate_of(&mut self, x: [f64; 2], y: [f64; 2], high: f64, col: u32) {
        self.bx(W, x, y, [0.0, high], col);
        for z in [3.0, high - 7.0] {
            self.bx(W, [x[0] - 0.6, x[1] + 0.6], [y[0] - 0.6, y[1] + 0.6], [z, z + 4.0], 0x4d4a34);
        }
    }

    // Shelves along the wall behind a row, with tins or boxes on them.
    fn stock(&mut self, x: [f64; 2], y: f64, z: f64, cols: &[u32]) {
        let mut u = x[0] + 3.0;
        let mut k = 0;
        while u + 9.0 < x[1] {
            self.bx(M, [u, u + 8.0], [y - 4.0, y + 4.0], [z, z + 8.0 + (k % 3) as f64], cols[k % cols.len()]);
            u += 10.0 + (k % 2) as f64 * 3.0;
            k += 1;
        }
    }

    // Pipes and a cable tray under a passage's ceiling, and the lamps of a storey.
    fn overhead(&mut self, storey: usize) {
        self.bx(M, [14.0, 786.0], [287.0, 299.0], [84.0, 88.0], 0x4c524d);
        for (y, z, r, c) in [(345.0, 86.0, 3.6f32, 0x6d5a3c), (336.0, 88.0, 2.2, 0x59655c)] {
            self.rod(P, [14.0, y, z], [786.0, y, z], r, c);
        }
        for x in [120.0, 330.0, 540.0, 740.0] {
            self.bx(P, [x, x + 3.0], [330.0, 350.0], [81.5, 97.0], 0x3b3e3a);
        }
        for l in lamps() {
            if l.floor != storey {
                continue;
            }
            // (red glass and bluish white glass shine without the mains: night_scene.glsl)
            let c = if l.red { Color::rgb(255, 44, 26) } else { Color::rgb(236, 228, 238) };
            self.bx(P, [l.x - 5.0, l.x + 5.0], [l.y - 5.0, l.y + 5.0], [LAMP_UP + 2.0, 97.5], 0x2f3230);
            self.glass([l.x - 3.4, l.x + 3.4], [l.y - 3.4, l.y + 3.4], [LAMP_UP - 5.0, LAMP_UP + 2.0], c);
            for (u, v) in [(-4.4, -4.4), (3.6, -4.4), (-4.4, 3.6), (3.6, 3.6)] {
                self.bx(P, [l.x + u, l.x + u + 0.8], [l.y + v, l.y + v + 0.8], [LAMP_UP - 6.0, LAMP_UP + 2.0], 0x2f3230);
            }
        }
    }

    fn upper(&mut self) {
        // the bunks' second beds
        for x in [38.0, 112.0, 186.0] {
            for (u, v) in [(-23.5, 13.5), (21.5, 13.5), (-23.5, 109.0), (21.5, 109.0)] {
                self.bx(P, [x + u, x + u + 2.0], [v, v + 2.0], [0.0, 66.0], 0x4a5046);
            }
            self.bx(P, [x - 23.0, x + 23.0], [15.0, 110.0], [48.0, 50.5], 0x4a5046);
            self.bx(P, [x - 21.0, x + 21.0], [17.0, 108.0], [50.5, 57.0], 0x6d6f58);
            self.bx(P, [x - 15.0, x + 15.0], [19.0, 36.0], [57.0, 61.0], 0xb4ae9a);
        }
        // the guard's desk: a field telephone, and the rack that is empty now
        self.bx(P, [120.0, 138.0], [612.0, 624.0], [26.0, 32.0], 0x23261f);
        self.rod(P, [118.0, 618.0, 34.0], [140.0, 618.0, 34.0], 2.0, 0x1b1d19);
        self.bx(W, [12.5, 17.0], [366.0, 396.0], [40.0, 44.0], 0x5a4633);
        // by the ladder: boxes, a sign, chevrons on the floor
        self.crate_of([208.0, 246.0], [588.0, 622.0], 30.0, 0x5d6145);
        self.bx(P, [268.0, 340.0], [570.0, 574.0], [0.0, 0.5], 0xb59a35);
        for x in [268.0, 336.0] {
            self.bx(P, [x, x + 4.0], [574.0, 627.0], [0.0, 0.5], 0xb59a35);
        }
        // the mess: pans, tins
        self.stock([448.0, 552.0], 618.0, 27.0, &[0x8a8f8b, 0x6b7a4c, 0x9b5a3a]);
        self.rod(M, [580.0, 612.0, 28.0], [580.0, 612.0, 35.0], 7.0, 0x6b706c);
        // the infirmary: a stand for the drip, a red cross on the cabinet
        self.rod(P, [462.0, 24.0, 0.0], [462.0, 24.0, 66.0], 0.9, 0x9aa09c);
        self.bx(P, [457.0, 467.0], [21.0, 27.0], [54.0, 66.0], 0xc9d2cc);
        self.bx(P, [574.0, 590.0], [33.2, 33.9], [43.0, 48.0], 0xa62f25);
        self.bx(P, [579.5, 584.5], [33.2, 34.0], [37.5, 53.5], 0xa62f25);
        // the washroom's boiler
        self.rod(M, [701.0, 383.0, 0.0], [701.0, 383.0, 60.0], 11.0, 0x7d8078);
        self.rod(P, [701.0, 383.0, 60.0], [701.0, 383.0, 97.0], 2.4, 0x5b5f5a);
        self.overhead(1);
    }

    fn lower(&mut self) {
        // the command room: the island on the table and on the wall
        self.bx(P, [128.0, 264.0], [118.0, 182.0], [27.0, 27.5], 0xb9b08d);
        let coast = [(150.0, 146.0), (160.0, 130.0), (184.0, 134.0), (206.0, 125.0), (232.0, 134.0), (246.0, 150.0), (232.0, 168.0), (204.0, 175.0), (176.0, 166.0)];
        let mid = self.at([198.0, 150.0, 27.9]);
        let beneath = self.at([198.0, 150.0, 0.0]);
        let green = self.pal.hex(0x7f8b5e);
        for k in 0..coast.len() {
            let (u, v) = (coast[k], coast[(k + 1) % coast.len()]);
            let (p, q) = (self.at([u.0, u.1, 27.9]), self.at([v.0, v.1, 27.9]));
            self.b.mat = P;
            crate::shapes::tri_pts(self.b, mid, p, q, beneath, green);
        }
        for (x, y, c) in [(176.0, 146.0, 0xa62f25), (190.0, 156.0, 0xa62f25), (214.0, 142.0, 0x2f4d7a), (226.0, 158.0, 0x2f4d7a), (205.0, 163.0, 0xa62f25)] {
            self.rod(P, [x, y, 28.0], [x, y, 33.0], 1.5, c);
        }
        self.bx(P, [148.0, 248.0], [12.2, 13.2], [36.0, 90.0], 0x5c6b58);
        self.bx(P, [152.0, 244.0], [13.2, 13.8], [39.0, 87.0], 0xc2b78f);
        self.bx(P, [168.0, 230.0], [13.8, 14.2], [48.0, 78.0], 0x8a9566);
        for x in [70.0, 324.0] {
            self.bx(P, [x - 40.0, x - 22.0], [22.0, 34.0], [26.0, 32.0], 0x23261f);
            self.bx(P, [x - 8.0, x + 14.0], [30.0, 46.0], [26.0, 27.0], 0xc9c2a8);
        }
        // the radio room: three cabinets, one of them alive
        for k in 0..3 {
            let x = 532.0 + 27.0 * (k as f64);
            self.bx(M, [x, x + 26.0], [12.5, 42.0], [0.0, 92.0], 0x5b6459);
            self.bx(P, [x + 2.0, x + 24.0], [42.0, 42.8], [5.0, 88.0], 0x474f46);
            for i in 0..4 {
                let z = 14.0 + 9.0 * (i as f64);
                self.bx(P, [x + 5.0, x + 21.0], [42.8, 43.5], [z, z + 3.0], 0x23261f);
            }
            for (i, u) in [6.0, 12.0, 18.0].iter().enumerate() {
                if k == 1 && i != 1 {
                    self.glass([x + u, x + u + 2.5], [42.8, 43.8], [76.0, 78.5], if i == 0 { Color::rgb(80, 220, 120) } else { Color::rgb(255, 100, 30) });
                } else {
                    self.bx(P, [x + u, x + u + 2.5], [42.8, 43.8], [76.0, 78.5], 0x34231d);
                }
            }
            self.bx(P, [x + 5.0, x + 21.0], [42.8, 43.4], [60.0, 70.0], 0xb5ad8d);
        }
        self.bx(M, [430.0, 488.0], [16.0, 34.0], [26.0, 48.0], 0x4a5248);
        self.bx(P, [436.0, 470.0], [34.0, 34.8], [37.0, 44.0], 0xd8cfa8);
        for x in [474.0, 481.0] {
            self.bx(P, [x, x + 4.0], [34.0, 36.0], [29.0, 33.0], 0x1f201e);
        }
        // the generator on its bed, the exhaust up to the ceiling; the accumulators that feed the lamps
        self.bx(MAT_PLASTER | MAT_INDOOR, [56.0, 180.0], [496.0, 570.0], [0.0, 5.0], 0x8c877b);
        self.bx(M, [66.0, 140.0], [508.0, 558.0], [5.0, 42.0], 0x5b6b45);
        for k in 0..4 {
            let x = 70.0 + 17.0 * (k as f64);
            self.bx(P, [x, x + 13.0], [514.0, 552.0], [42.0, 54.0], 0x33362f);
        }
        self.bx(M, [142.0, 174.0], [514.0, 552.0], [8.0, 38.0], 0x6b4a33);
        self.rod(P, [80.0, 533.0, 54.0], [80.0, 533.0, 97.0], 4.0, 0x3b3a36);
        self.bx(W, [20.0, 200.0], [600.0, 627.0], [2.0, 6.0], 0x5d513d);
        self.bx(W, [20.0, 200.0], [600.0, 627.0], [27.0, 30.0], 0x5d513d);
        for level in [6.0, 30.0] {
            for k in 0..9 {
                let x = 23.0 + 19.5 * (k as f64);
                self.bx(P, [x, x + 16.0], [604.0, 624.0], [level, level + 17.0], 0x23282a);
                self.bx(P, [x + 2.0, x + 5.0], [606.0, 609.0], [level + 17.0, level + 19.5], 0xa23a2c);
            }
        }
        self.rod(M, [36.0, 572.0, 0.0], [36.0, 572.0, 34.0], 11.5, 0x7a3a28);
        // the store
        for y in [420.0, 486.0, 552.0] {
            self.bx(W, [235.5, 251.0], [y - 31.0, y + 31.0], [70.0, 72.0], 0x5f5240);
        }
        self.crate_of([330.0, 372.0], [440.0, 476.0], 34.0, 0x6a6a48);
        self.crate_of([330.0, 360.0], [480.0, 508.0], 24.0, 0x5d6145);
        self.stock([270.0, 396.0], 620.0, 61.0, &[0x6b7a4c, 0x8a8f8b, 0x6b7a4c, 0x9b5a3a]);
        // the armoury: racks on the wall, ammunition boxes
        self.bx(W, [668.0, 676.0], [430.0, 560.0], [44.0, 48.0], 0x5a4633);
        self.bx(W, [664.0, 676.0], [430.0, 560.0], [6.0, 10.0], 0x5a4633);
        for k in 0..3 {
            let y = 444.0 + 42.0 * (k as f64);
            self.rod(P, [667.0, y, 11.0], [670.0, y, 58.0], 1.5, 0x25272a);
            self.bx(W, [664.5, 669.5], [y - 2.0, y + 2.0], [10.0, 28.0], 0x5b3d26);
        }
        self.crate_of([630.0, 672.0], [580.0, 622.0], 30.0, 0x5d6145);
        self.crate_of([638.0, 672.0], [372.0, 410.0], 24.0, 0x6a6a48);
        for x in [556.0, 576.0, 598.0] {
            self.bx(M, [x, x + 14.0], [494.0, 506.0], [27.0, 36.0], 0x4f5a37);
        }
        // the water: tank, pump, pipes
        self.bx(M, [700.0, 776.0], [520.0, 612.0], [6.0, 78.0], 0x6f7d80);
        for x in [704.0, 766.0] {
            self.bx(P, [x, x + 6.0], [524.0, 608.0], [0.0, 6.0], 0x3b3e3a);
        }
        for z in [22.0, 48.0] {
            self.bx(P, [699.2, 776.8], [519.2, 612.8], [z, z + 3.0], 0x4e595c);
        }
        self.bx(M, [692.0, 714.0], [484.0, 514.0], [4.0, 24.0], 0x46607a);
        self.rod(P, [703.0, 498.0, 24.0], [703.0, 498.0, 97.0], 2.6, 0x59655c);
        self.rod(P, [703.0, 512.0, 14.0], [703.0, 522.0, 14.0], 2.6, 0x59655c);
        self.overhead(0);
    }

    // The shaft from above: its lining, the ladder down to the room, the frame of the trap door.
    fn shaft(&mut self) {
        let w = well(self.s);
        let foot = below(self.s).level(1) + GROUND_UP;
        let m = mount(self.s);
        let (b, fr) = (&mut *self.b, self.fr);
        b.mat = MAT_PLASTER | MAT_INDOOR;
        let grey = self.pal.hex(0x74746e);
        for (axis, p, u0, u1, dir) in [(0, w.a0, w.f0, w.f1, 1.0), (0, w.a1, w.f0, w.f1, -1.0), (1, w.f0, w.a0, w.a1, 1.0), (1, w.f1, w.a0, w.a1, -1.0)] {
            crate::interior::face(b, fr, axis, p, u0, u1, w.z0 + 1.0, w.z1 - LEAF, dir, grey); // (from the ceiling: under it are the room's walls)
        }
        b.mat = W;
        let timber = self.pal.hex(0x5b4a38);
        for (axis, p, u0, u1, dir) in [(0, w.a0, w.f0, w.f1, 1.0), (0, w.a1, w.f0, w.f1, -1.0), (1, w.f0, w.a0, w.a1, 1.0), (1, w.f1, w.a0, w.a1, -1.0)] {
            crate::interior::face(b, fr, axis, p, u0, u1, w.z1 - LEAF, w.z1, dir, timber);
        }
        b.mat = P;
        let (rail, rung) = (self.pal.hex(0x4f4a42), self.pal.hex(0x6a6257));
        let f = m.f + RUNGS;
        let half = crate::ladders::HALF;
        let top = m.deck - 6.0;
        for sg in [-1.0, 1.0] {
            let a = m.a + sg * half;
            fr.cuboid(b, a - 1.1, a + 1.1, f - 1.1, f + 1.1, foot, top, rail);
            let mut z = top - 20.0;
            while z > foot + 10.0 {
                fr.cuboid(b, a - 0.8, a + 0.8, f + 1.1, f + BEHIND, z, z + 1.6, rail);
                z -= 48.0;
            }
        }
        let mut z = m.deck - crate::ladders::RUNG;
        while z > foot + 4.0 {
            fr.cuboid(b, m.a - half + 1.1, m.a + half - 1.1, f - 0.8, f + 0.8, z - 0.8, z + 0.8, rung);
            z -= crate::ladders::RUNG;
        }
    }

    fn hut(&mut self) {
        self.shaft();
        let w = self.s.w - OUTER_T;
        // what a shepherd or a forester leaves: tools on the wall, a lantern and tins on the bench, wood, a coil of rope, sacks
        for (y, long, c) in [(150.0, 58.0, 0x8a744f), (162.0, 52.0, 0x7d6946)] {
            self.rod(W, [w - 2.5, y, 12.0], [w - 2.5, y, 12.0 + long], 1.3, c);
        }
        self.bx(P, [w - 3.5, w - 1.0], [143.0, 157.0], [66.0, 70.0], 0x5a5650);
        self.bx(P, [w - 3.6, w - 1.2], [157.0, 167.0], [6.0, 16.0], 0x5a5650);
        self.rod(M, [w - 16.0, 60.0, 27.0], [w - 16.0, 60.0, 37.0], 4.0, 0x6d5a3c);
        self.rod(M, [w - 9.0, 120.0, 27.0], [w - 9.0, 120.0, 34.0], 3.2, 0x8a8f8b);
        self.rod(M, [w - 18.0, 128.0, 27.0], [w - 18.0, 128.0, 33.0], 3.2, 0x8a3a2c);
        for k in 0..3 {
            for i in 0..(3 - k) {
                let y = 118.0 + 9.0 * (i as f64) + 4.5 * (k as f64);
                self.rod(W, [13.5, y, 4.5 + 8.0 * (k as f64)], [38.0, y, 4.5 + 8.0 * (k as f64)], 4.3, 0x6b5238);
            }
        }
    }
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let mut d = Draw { b: b, fr: fr, pal: pal, s: s, floor: s.base + GROUND_UP };
    if s.civic == BUNKER_SHED {
        d.hut();
    } else {
        d.lower();
        d.floor = s.level(1) + GROUND_UP;
        d.upper();
    }
    d.b.mat = MAT_PLAIN;
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    if s.civic == BUNKER_SHED {
        wharf::closed_as(b, fr, pal, s, &plan(s), 44.0, 38.0, near, ajar);
    }
}

// The hut's roof, and the firewood under its eaves.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    if s.civic != BUNKER_SHED {
        return;
    }
    crate::town::roof_on(b, fr, pal, s, MAT_SIDING);
    if !near {
        return;
    }
    b.mat = MAT_WOOD;
    let a = s.shift - s.w * 0.5;
    for k in 0..4 {
        for i in 0..7 {
            let f = s.front_b - s.d + 40.0 + 11.0 * (i as f64) + if k % 2 == 1 { 5.0 } else { 0.0 };
            let z = s.base + 5.0 + 9.0 * (k as f64);
            let c = pal.hex([0x6b5238, 0x74593c, 0x614a33][(i + k) % 3]);
            link(b, fr.at(a - 26.0, f, z), fr.at(a - 1.5, f, z), 5.0, 5.0, c);
        }
    }
    b.mat = MAT_PLAIN;
}
