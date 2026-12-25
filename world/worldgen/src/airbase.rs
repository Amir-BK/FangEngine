// airbase - what makes an airfield of an island with roads (Seed::laid) a compound: the fence round runway and apron, the gate where the
// road comes in, the buildings and the gear on the apron. It is laid out here once, as plain numbers; the meshes and the obstacles
// (worldlib's airbase.rs), the stand-ins (farhouses.rs), the trees (Airfield::clear_of) and the map all read them.
//
// The layout's own frame (a, b), game units: `a` along the runway from the apron's middle towards the runway's near end, `b` from the
// runway's edge outwards on the apron's side. So one layout serves every airfield, whichever side and end its apron is at.

use crate::airfield::{Airfield, HALF_LEN, HALF_WID};
use crate::edits::chunk_of;
use crate::hash::Seed;
use crate::isleroads::{field_goal, FENCE_OUT};
use crate::organic::OLot;
use crate::outposts::BASE;
use crate::terrain::{rect_distance, Cache, Ctx};

// The fence beyond the runway's ends: on flat ground far enough to stay under `headroom` with its full height (the road network keeps
// about 850 away). Where the ground rises there it stands nearer the runway (`fit_ends`).
pub const END_OUT: f64 = 600.0;
pub const FENCE_H: f64 = 91.0; // to the top strand of wire
pub const FENCE_LOW: f64 = 36.0; // the least it is lowered to where aeroplanes pass low over it
const END_LEAST: f64 = 200.0; // the nearest to the runway's end it comes
const WELL: f64 = 60.0; // room enough under the climb-out to stop looking
pub const PANEL: f64 = 200.0; // a post every 6 m, or a little nearer
pub const GATE_HALF: f64 = 175.0; // half the opening: the road's 130 and its band, and a little
const UNDER: f64 = 6.0; // how far the fence stays under `headroom`
const DRY: f64 = 10.0; // how far from the water a post stands at least
const OTHER_CLEAR: f64 = 130.0; // from the surfaces of another airfield
const FENCE_MEETS: f64 = 40.0; // the same for a panel of fence
const APRON_A: f64 = HALF_LEN - 3500.0; // the apron's middle along the runway
pub const PLANT_CLEAR: f64 = 150.0; // no tree or rock this close outside the fence

// How far beyond each end of airfield `k`'s runway the fence goes (the near end, the far end): the farthest place where the whole of
// that end's side can stand well under the climb-out with the ground as it lies, or else where it comes nearest to that.
pub fn fit_ends(seed: &Seed, cache: &mut Cache, k: usize) -> [f64; 2] {
    let af = cache.air.fixed[k];
    let mut lands: Vec<Ctx> = Vec::new();
    let mut outs = [END_OUT, END_OUT];
    for e in 0..2 {
        let towards = if e == 0 { af.end } else { -af.end };
        let mut best = -1.0e9;
        let mut d = END_OUT;
        while d >= END_LEAST && best < WELL {
            let mut room = 1.0e9;
            let mut v = -HALF_WID - FENCE_OUT;
            while v <= HALF_WID + FENCE_OUT {
                let (x, y) = af.world(towards * (HALF_LEN + d), v);
                let (cx, cy) = (chunk_of(x), chunk_of(y));
                let mut i = 0;
                while i < lands.len() && (lands[i].cx != cx || lands[i].cy != cy) {
                    i += 1;
                }
                if i == lands.len() {
                    lands.push(Ctx::new(seed, cache, cx, cy));
                }
                let ground = lands[i].ground(x, y) + lands[i].bed(x, y);
                room = (af.alt + af.headroom(x, y) - UNDER - ground).min(room);
                v += (HALF_WID + FENCE_OUT) / 6.0;
            }
            if room > best {
                best = room;
                outs[e] = d;
            }
            d -= 80.0;
        }
    }
    outs
}

// The point (a, b) in the world.
pub fn at(af: &Airfield, a: f64, b: f64) -> (f64, f64) {
    af.world(af.end * (APRON_A + a), af.side * (HALF_WID + b))
}

// And back.
pub fn ab(af: &Airfield, x: f64, y: f64) -> (f64, f64) {
    let (u, v) = af.local(x, y);
    (af.end * u - APRON_A, af.side * v - HALF_WID)
}

// The directions of +a and +b in the world.
pub fn dir_a(af: &Airfield) -> (f64, f64) {
    (af.end * af.dx, af.end * af.dy)
}
pub fn dir_b(af: &Airfield) -> (f64, f64) {
    (-af.side * af.dy, af.side * af.dx)
}

// The fence's corners, in turn. The gate is in the side from the fifth to the sixth.
pub fn corners(af: &Airfield) -> [[f64; 2]; 8] {
    let ap = af.apron();
    let a_end = HALF_LEN + af.fence_out[0] - APRON_A; // beyond the near end of the runway
    let a_far = -(HALF_LEN + af.fence_out[1]) - APRON_A;
    let b_over = -(2.0 * HALF_WID + FENCE_OUT); // the other long side
    let b_long = FENCE_OUT;
    let a_yard = ap[2] + FENCE_OUT;
    let b_yard = ap[1].abs() + ap[3] - HALF_WID + FENCE_OUT;
    [[a_far, b_over], [a_end, b_over], [a_end, b_long], [a_yard, b_long], [a_yard, b_yard], [-a_yard, b_yard], [-a_yard, b_long], [a_far, b_long]]
}

const GATE_SIDE: usize = 4;

// The gate's middle in (a, b): where isleroads.rs brings the road in.
pub fn gate(af: &Airfield) -> (f64, f64) {
    let g = field_goal(af);
    ab(af, g.x, g.y)
}

// A stretch of fence from (x0, y0) to (x1, y1), with the direction out of the compound.
#[derive(Clone, Copy)]
pub struct Panel {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub ox: f64,
    pub oy: f64,
}

// The fence's straight stretches, as (a, b) from and to: its sides, the gate's opening left out.
pub fn stretches(af: &Airfield, out: &mut Vec<[f64; 4]>) {
    let c = corners(af);
    let g = gate(af).0;
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1) % c.len()];
        if i == GATE_SIDE {
            // (this side runs towards -a)
            out.push([p[0], p[1], g + GATE_HALF, p[1]]);
            out.push([g - GATE_HALF, p[1], q[0], q[1]]);
        } else {
            out.push([p[0], p[1], q[0], q[1]]);
        }
    }
}

// The whole fence in panels.
pub fn panels(af: &Airfield, out: &mut Vec<Panel>) {
    let (da, db) = (dir_a(af), dir_b(af));
    let mut sides: Vec<[f64; 4]> = Vec::new();
    stretches(af, &mut sides);
    for s in 0..sides.len() {
        let r = sides[s];
        let (ex, ey) = (r[2] - r[0], r[3] - r[1]);
        let l = (ex * ex + ey * ey).sqrt();
        let (na, nb) = (ey / l, -ex / l); // out of the compound, in (a, b)
        let n = (l / PANEL).ceil().max(1.0) as i32;
        for k in 0..n {
            let t0 = (k as f64) / (n as f64);
            let t1 = ((k + 1) as f64) / (n as f64);
            let u = at(af, r[0] + ex * t0, r[1] + ey * t0);
            let v = at(af, r[0] + ex * t1, r[1] + ey * t1);
            out.push(Panel { x0: u.0, y0: u.1, x1: v.0, y1: v.1, ox: da.0 * na + db.0 * nb, oy: da.1 * na + db.1 * nb });
        }
    }
}

// Is (x, y) clear of the surfaces of the other airfields of `air` (a list from AirCache::near)?
pub fn clear_of_others(af: &Airfield, air: &Vec<Airfield>, x: f64, y: f64, r: f64) -> bool {
    for i in 0..air.len() {
        if (air[i].tx != af.tx || air[i].ty != af.ty) && air[i].footprint_distance(x, y) <= r + OTHER_CLEAR {
            return false;
        }
    }
    true
}

// Is there room there for a thing `h` high: clear by r of the other airfields' surfaces, and under every climb-out?
pub fn room_for(af: &Airfield, air: &Vec<Airfield>, x: f64, y: f64, r: f64, h: f64) -> bool {
    for i in 0..air.len() {
        if af.alt + h > air[i].alt + air[i].headroom(x, y) {
            return false;
        }
    }
    clear_of_others(af, air, x, y, r)
}

// Does a post stand at (x, y)? Not in the water, and not on another airfield.
pub fn stands(ctx: &Ctx, af: &Airfield, x: f64, y: f64) -> bool {
    ctx.depth(x, y) < -DRY && clear_of_others(af, &ctx.air, x, y, 0.0)
}

pub fn panel_stands(ctx: &Ctx, af: &Airfield, p: &Panel) -> bool {
    let (mx, my) = ((p.x0 + p.x1) * 0.5, (p.y0 + p.y1) * 0.5);
    // (nearer to another airfield's surfaces than the gear may stand: its own fence, FENCE_OUT from them, has to be met)
    let post = |x: f64, y: f64| ctx.depth(x, y) < -DRY && clear_of_others(af, &ctx.air, x, y, FENCE_MEETS - OTHER_CLEAR);
    post(p.x0, p.y0) && post(p.x1, p.y1) && post(mx, my) && !enclosed(&ctx.air, af, p, mx, my)
}

// Where the grounds of two compounds run into each other (two airfields on one islet), the fence goes round both of them: what
// would stand inside the other one is left out.
fn enclosed(air: &Vec<Airfield>, af: &Airfield, p: &Panel, mx: f64, my: f64) -> bool {
    for i in 0..air.len() {
        let o = &air[i];
        if o.fenced && (o.tx != af.tx || o.ty != af.ty) && area_distance(o, p.x0, p.y0) == 0.0 && area_distance(o, mx, my) == 0.0 && area_distance(o, p.x1, p.y1) == 0.0 {
            return true;
        }
    }
    false
}

// How high the fence is at (x, y), whose ground stands at `g`: its full height, less where that would reach up into the way of an
// aeroplane (near the runway's thresholds, and on a rise beyond its ends).
pub fn fence_height(air: &Vec<Airfield>, x: f64, y: f64, g: f64) -> f64 {
    let mut h = FENCE_H;
    for i in 0..air.len() {
        let mut room = air[i].headroom(x, y);
        // (lowered already a panel short of a threshold, so that the panel across it does not stick up)
        let (u, v) = air[i].local(x, y);
        if u.abs() <= HALF_LEN && u.abs() > HALF_LEN - PANEL && v.abs() <= HALF_WID + 500.0 {
            room = air[i].headroom(air[i].world((HALF_LEN + 0.1) * if u < 0.0 { -1.0 } else { 1.0 }, v).0, air[i].world((HALF_LEN + 0.1) * if u < 0.0 { -1.0 } else { 1.0 }, v).1);
        }
        h = h.min(air[i].alt + room - UNDER - g);
    }
    h.max(FENCE_LOW)
}

// ---------------------------------------------------------------- where nothing grows

// How far (x, y) is from the fenced ground (0 inside).
pub fn area_distance(af: &Airfield, x: f64, y: f64) -> f64 {
    let c = corners(af);
    let (a, b) = ab(af, x, y);
    let strip = rect_distance(a, b, c[0][0], c[0][1], c[2][0], c[2][1]);
    let yard = rect_distance(a, b, c[5][0], 0.0, c[4][0], c[4][1]);
    strip.min(yard)
}

// How far (x, y) is from the fence's line.
pub fn fence_distance(af: &Airfield, x: f64, y: f64) -> f64 {
    let c = corners(af);
    let (a, b) = ab(af, x, y);
    let mut best: f64 = 1.0e12;
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1) % c.len()];
        best = best.min(rect_distance(a, b, p[0].min(q[0]), p[1].min(q[1]), p[0].max(q[0]), p[1].max(q[1])));
    }
    best
}

// May something that wants `clear` of an airfield's surfaces stand at (x, y), as far as the compound goes? Trees, rocks and lots
// (a wide `clear`) keep out of it altogether; grass grows along the runway, but not on the fence's line or in the yard.
pub fn keeps_off(af: &Airfield, x: f64, y: f64, clear: f64) -> bool {
    if clear > 100.0 {
        return area_distance(af, x, y) > PLANT_CLEAR;
    }
    let c = corners(af);
    let (a, b) = ab(af, x, y);
    fence_distance(af, x, y) > clear.max(12.0) && rect_distance(a, b, c[5][0], -60.0, c[4][0], c[4][1]) > 0.0
}

// ---------------------------------------------------------------- the buildings

// A building: the middle of its footprint, the direction its front faces, how wide and how deep.
#[derive(Clone, Copy)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub fx: f64,
    pub fy: f64,
    pub w: f64,
    pub d: f64,
}

fn place(af: &Airfield, a: f64, b: f64, face: (f64, f64), w: f64, d: f64) -> Place {
    let (x, y) = at(af, a, b);
    Place { x: x, y: y, fx: face.0, fy: face.1, w: w, d: d }
}

// The guards' hut beside the gate, its door to the road.
pub fn gatehouse(af: &Airfield) -> Place {
    let (g, b) = gate(af);
    let d = dir_a(af);
    place(af, g + 390.0, b - 240.0, (-d.0, -d.1), 240.0, 240.0)
}

// The arched store, its gable and door to the runway.
pub fn store(af: &Airfield) -> Place {
    let d = dir_b(af);
    place(af, 2130.0, 1550.0, (-d.0, -d.1), 460.0, 640.0)
}

// The barracks behind the apron, one of the walled blocks of the compounds (civic BASE).
pub fn barracks(af: &Airfield) -> Place {
    let d = dir_b(af);
    place(af, 1010.0, 2390.0, (-d.0, -d.1), 740.0, 400.0)
}

// The barracks as a lot, wherever it falls.
pub fn barracks_at(af: &Airfield) -> OLot {
    let p = barracks(af);
    OLot { civic: BASE, through: false, x: p.x, y: p.y, fx: p.fx, fy: p.fy, w: p.w, d: p.d, front_b: p.d * 0.5, shift: 0.0, alt: af.alt, idx: 900, tx: af.tx, ty: af.ty, px: p.x, py: p.y, phw: p.w * 0.5, phd: p.d * 0.5 }
}

// The barracks as a lot, so that the towns' path draws and opens it. None where another airfield's strip crosses the place.
pub fn barracks_lot(af: &Airfield, air: &Vec<Airfield>) -> Option<OLot> {
    let p = barracks(af);
    if !room_for(af, air, p.x, p.y, 400.0, 140.0) {
        return None;
    }
    Some(barracks_at(af))
}

// ---------------------------------------------------------------- the gear

pub const GATE_POST: u8 = 0;
pub const GATE_LEAF: u8 = 1; // swung open, inwards
pub const BARRIER: u8 = 2; // the post of the arm, which is raised
pub const STOP_SIGN: u8 = 3;
pub const WARN_SIGN: u8 = 4;
pub const BLOCK: u8 = 5; // of the chicane
pub const BUND: u8 = 6; // the low wall round the tanks
pub const TANK: u8 = 7;
pub const PUMP: u8 = 8;
pub const MAST: u8 = 9; // a floodlight's
pub const CRATE: u8 = 10;
pub const BAGS: u8 = 11; // sandbags

// Something that stands and stops a walker: its middle, the unit axis it lies along, half extents along and across that, and its height
// above the ground there.
#[derive(Clone, Copy)]
pub struct Solid {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub hu: f64,
    pub hv: f64,
    pub h: f64,
}

// `along_b`: it lies along +b, else along +a.
fn put(af: &Airfield, out: &mut Vec<Solid>, kind: u8, a: f64, b: f64, along_b: bool, hu: f64, hv: f64, h: f64) {
    let (x, y) = at(af, a, b);
    let d = if along_b { dir_b(af) } else { dir_a(af) };
    out.push(Solid { kind: kind, x: x, y: y, ux: d.0, uy: d.1, hu: hu, hv: hv, h: h });
}

pub const FUEL: [f64; 2] = [-2100.0, 1450.0]; // the middle of the fuel depot, in (a, b)
pub const FUEL_HALF: [f64; 2] = [280.0, 320.0];
pub const PARK: [f64; 2] = [-900.0, 1880.0]; // the middle of the car park
pub const BAY: f64 = 160.0;

pub fn solids(af: &Airfield, out: &mut Vec<Solid>) {
    let (g, b) = gate(af);
    for s in [-1.0, 1.0] {
        put(af, out, GATE_POST, g + s * (GATE_HALF + 10.0), b, false, 10.0, 10.0, 125.0);
        put(af, out, GATE_LEAF, g + s * (GATE_HALF + 10.0), b - 95.0, true, 85.0, 5.0, 80.0);
    }
    put(af, out, BARRIER, g - 180.0, b - 215.0, false, 12.0, 12.0, 55.0);
    put(af, out, STOP_SIGN, g + 245.0, b + 90.0, false, 4.0, 4.0, 130.0);
    put(af, out, WARN_SIGN, g - 330.0, b + 9.0, false, 45.0, 3.0, 85.0);
    // the chicane: one before the gate and one behind it, each over one side of the road, a car's width left between
    put(af, out, BLOCK, g - 125.0, b + 200.0, false, 48.0, 16.0, 36.0);
    put(af, out, BLOCK, g + 125.0, b - 130.0, false, 48.0, 16.0, 36.0);
    put(af, out, BAGS, g - 320.0, b - 100.0, false, 80.0, 18.0, 42.0);
    put(af, out, BAGS, g - 385.0, b - 170.0, true, 52.0, 18.0, 42.0);
    // the fuel depot, open towards the aircraft
    let (ca, cb, ha, hb) = (FUEL[0], FUEL[1], FUEL_HALF[0], FUEL_HALF[1]);
    put(af, out, BUND, ca - ha, cb, true, hb, 8.0, 18.0);
    put(af, out, BUND, ca, cb - hb, false, ha, 8.0, 18.0);
    put(af, out, BUND, ca, cb + hb, false, ha, 8.0, 18.0);
    let stub = (hb - 90.0) * 0.5;
    put(af, out, BUND, ca + ha, cb - hb + stub, true, stub, 8.0, 18.0);
    put(af, out, BUND, ca + ha, cb + hb - stub, true, stub, 8.0, 18.0);
    put(af, out, TANK, ca - 100.0, cb, true, 220.0, 65.0, 165.0);
    put(af, out, TANK, ca + 70.0, cb, true, 220.0, 65.0, 165.0);
    put(af, out, PUMP, ca + 220.0, cb + 160.0, true, 24.0, 16.0, 62.0);
    for a in [-2545.0, 2545.0] {
        for bb in [1000.0, 2640.0] {
            put(af, out, MAST, a, bb, false, 9.0, 9.0, 380.0);
        }
    }
    put(af, out, CRATE, 1780.0, 1330.0, false, 36.0, 36.0, 52.0);
    put(af, out, CRATE, 1780.0, 1412.0, false, 36.0, 36.0, 92.0);
    put(af, out, CRATE, 1782.0, 1494.0, false, 36.0, 36.0, 52.0);
}

// The cars of the car park: (x, y) and the direction they point.
pub fn park_bays(af: &Airfield) -> [(f64, f64); 3] {
    [at(af, PARK[0] - BAY, PARK[1]), at(af, PARK[0], PARK[1]), at(af, PARK[0] + BAY, PARK[1])]
}
