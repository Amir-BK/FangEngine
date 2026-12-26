// parkedcars - the cars parked at the kerb of the town streets: a pure function of the seed and a chunk, after kerbPoses and
// parkedCarsForChunk of the ZombieGame JavaScript game (public/parked-cars.js). Only the kerb is here (this world has no driveways,
// parking lots or roller doors), on the streets of the lattice towns and on those of the organic towns. Every draw is a seeded hash
// of the piece of street, so the answer does not depend on which chunk asks, on the order the chunks come in, or on any clock.
//
// The rules: a car stands half on the pavement of a lattice street, 10 to either side of the asphalt's edge (of an organic one, hw - 48 to hw - 54, inside
// its asphalt), along the street, either way round; no two cars closer than CAR_GAP; none near a junction or the end of a street,
// across another street, on a house, at an airfield, in water or at the spawn point; at most MAX_PER_CHUNK in a chunk. (The one
// place off the streets: the car park of an airfield's compound, on an island with its own roads.)
//
// In a world with public buildings (Seed::civic) up to two police cars stand at the kerb before a police station, one to each side of
// its door. They come on top of the others and give way to them: where a kerb car could be too close there is none.

use worldgen::airbase;
use worldgen::civic;
use worldgen::edits::{self, chunk_of, Edits, Place};
use worldgen::hash::{hash2, js_round, Key, Seed};
use worldgen::organic::OPiece;
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::rng::MixRng;
use worldgen::roads::{organic_radius, Town, KIND_STREET, OMT_F, ROAD_HW};
use worldgen::terrain::{Cache, Ctx};

use crate::carbody;
use crate::cardrive::{hits_box, CarState};
use crate::carmodel::{AMBULANCE, PAINTS, PICKUP, POLICE, SEDAN, SPORTS, SUV, TRUCK};
use crate::farforest::towns_near;
use crate::town;

// The chance of a car in each slot (a slot is 480 units of street, two to a lattice segment). The original rolls 0.1 for a car at
// the kerb of a road segment and 0.25 for one in each house's driveway; there are no driveways here, so the kerb takes both, which
// comes to about this per slot.
pub const KERB_SHARE: f64 = 0.18;
pub const PICKUP_SHARE: f64 = 0.35;
pub const MAX_PER_CHUNK: usize = 3;
pub const CAR_GAP: f64 = 220.0;
pub const SPAWN_CLEAR: f64 = 450.0 + 90.0;
pub const STATION_N: i32 = 1_500_000_000; // the numbers of the police cars (Parked::n) start here, above those of an edit file's cars
const LANDING_N: i32 = STATION_N + 1000; // and of the cars that wait for the ferry

const SLOT: f64 = 480.0;
const MIN_HW: f64 = ROAD_HW - 5.0; // a narrower organic street (a close, a dirt track) has no room for a parked car and a passing one
const HOUSE_MARGIN: f64 = 20.0;
const AIRFIELD_CLEAR: f64 = 300.0;
const WATER_CLEAR: f64 = 40.0;
const STATION_SIDE: f64 = 185.0; // a police car's middle from the station's door, along the street: the way to the door stays open
const STATION_REACH: f64 = 1100.0; // from the middle of an organic town's station to the street it faces, at the most

#[derive(Clone, Copy)]
pub struct Parked {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub style: u8,
    pub paint: u8,
    pub look: u8,   // its shape and wear in the richer look (carbody::variant), from the same draws
    pub n: i32,     // which car of its chunk it is, however an edit file changes the list: its number among the generated ones, or
                    // for one the file places a number from MAX_PER_CHUNK up, of its place (placed_numbers); a police car: STATION_N
    rank: f64,      // of two cars too close, the one with the higher rank stays
    across: bool,   // on an organic street: the other streets have to be checked
}

// The draws of one slot, always all of them: the car it would hold, and whether it holds one.
fn draw(r: &mut MixRng) -> (bool, f64, f64, f64, u8, u8, u8, f64) {
    let keep = r.next();
    let along = r.next();
    let side = if r.next() < 0.5 { 1.0 } else { -1.0 };
    let off = r.next();
    let kind = r.next();
    let (style, norm, share) = if kind < 0.44 {
        (SEDAN, kind / 0.44, 1.0)
    } else if kind < 0.54 {
        (SPORTS, 0.0, 1.0)
    } else if kind < 0.70 {
        (PICKUP, (kind - 0.54) / 0.16, 0.0)
    } else if kind < 0.81 {
        (SUV, 0.0, 1.0)
    } else if kind < 0.89 {
        (TRUCK, 0.0, 1.0)
    } else if kind < 0.95 {
        (AMBULANCE, 0.0, 1.0)
    } else {
        (POLICE, 0.0, 1.0)
    };
    let tone = r.next();
    let paint = ((tone * (PAINTS as f64)) as usize).min(PAINTS - 1) as u8;
    let look = carbody::variant(style, norm, share, tone);
    let rank = r.next();
    (keep < KERB_SHARE, along, side, off, style, paint, look, rank)
}

// The candidates of the lattice's town streets near the chunk: two slots a segment, well clear of the nodes at both ends.
fn lattice_candidates(ctx: &Ctx, x0: f64, y0: f64, out: &mut Vec<Parked>) {
    let m = CAR_GAP + 110.0;
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        if ctx.lat.at(s[0], s[1]) != KIND_STREET || ctx.lat.at(s[2], s[3]) != KIND_STREET {
            continue;
        }
        let ax = (s[0] as f64) * OMT_F;
        let ay = (s[1] as f64) * OMT_F;
        let bx = (s[2] as f64) * OMT_F;
        let by = (s[3] as f64) * OMT_F;
        if ax.max(bx) + m < x0 || ax.min(bx) - m > x0 + 1000.0 || ay.max(by) + m < y0 || ay.min(by) - m > y0 + 1000.0 {
            continue;
        }
        let horizontal = s[1] == s[3];
        let dx = if horizontal { 1.0 } else { 0.0 };
        let dy = if horizontal { 0.0 } else { 1.0 };
        let mut key = ctx.seed.key();
        key.word("car");
        key.int(s[0] as i64);
        key.int(s[1] as i64);
        key.int(s[2] as i64);
        key.int(s[3] as i64);
        let mut r = MixRng::from_key(&key);
        let flip = if r.next() < 0.5 { 3.141592653589793 } else { 0.0 };
        for slot in 0..2 {
            let (keep, along, side, off, style, paint, look, rank) = draw(&mut r);
            if !keep {
                continue;
            }
            // 270 to 375 along the segment, or 600 to 705: a car length clear of the junction squares, CAR_GAP apart from each other
            let t = (if slot == 0 { 270.0 } else { 600.0 }) + 105.0 * along;
            let o = ROAD_HW - 10.0 + 20.0 * off;
            let angle = (if horizontal { 0.0 } else { 1.5707963267948966 }) + flip;
            out.push(Parked { x: ax + dx * t - dy * side * o, y: ay + dy * t + dx * side * o, angle: angle, style: style, paint: paint, look: look, rank: rank, n: 0, across: false });
        }
    }
}

// The piece's length, or 0 when it takes no parked cars.
fn parking_length(p: &OPiece) -> f64 {
    if p.hw < MIN_HW {
        return 0.0;
    }
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    (dx * dx + dy * dy).sqrt()
}

// Is a point inside one of the organic towns (where its streets are)?
fn in_town(ctx: &Ctx, x: f64, y: f64) -> bool {
    for i in 0..ctx.otowns.len() {
        let t = ctx.otowns[i];
        let dx = x - t[0];
        let dy = y - t[1];
        if dx * dx + dy * dy < t[2] * t[2] {
            return true;
        }
    }
    false
}

// The candidates of the organic streets: a slot every 480 units or less of a piece, with the chance of a car scaled to its length.
fn organic_candidates(ctx: &Ctx, x0: f64, y0: f64, out: &mut Vec<Parked>) {
    let m = CAR_GAP + 200.0;
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        if p.x1.max(p.x2) + m < x0 || p.x1.min(p.x2) - m > x0 + 1000.0 || p.y1.max(p.y2) + m < y0 || p.y1.min(p.y2) - m > y0 + 1000.0 {
            continue;
        }
        let len = parking_length(&p);
        if len < 1.0 || !in_town(ctx, (p.x1 + p.x2) * 0.5, (p.y1 + p.y2) * 0.5) {
            continue;
        }
        let ux = (p.x2 - p.x1) / len;
        let uy = (p.y2 - p.y1) / len;
        let mut key: Key = ctx.seed.key();
        key.word("ocar");
        key.int(p.x1.floor() as i64);
        key.int(p.y1.floor() as i64);
        key.int(p.x2.floor() as i64);
        key.int(p.y2.floor() as i64);
        let mut r = MixRng::from_key(&key);
        let flip = r.next() < 0.5;
        let slots = ((len / SLOT) as i32) + 1;
        let sl = len / (slots as f64);
        let heading = atan2_fine(uy, ux);
        for slot in 0..slots {
            // the chance of a car is per 480 units: a short slot has one that much less often
            let gate = r.next() * SLOT;
            let (keep, along, side, off, style, paint, look, rank) = draw(&mut r);
            if !keep || gate >= sl {
                continue;
            }
            let t = ((slot as f64) + along) * sl;
            let o = p.hw - 48.0 - 6.0 * off;
            let angle = if flip { heading + 3.141592653589793 } else { heading };
            out.push(Parked { x: p.x1 + ux * t - uy * side * o, y: p.y1 + uy * t + ux * side * o, angle: angle, style: style, paint: paint, look: look, rank: rank, n: 0, across: true });
        }
    }
}

// The angle of the unit vector (x, y), to full precision: fang's atan2 and two steps of Newton's method on the sine of the error.
pub fn atan2_fine(y: f64, x: f64) -> f64 {
    let mut a = fang::math::atan2(y as f32, x as f32) as f64;
    for _i in 0..2 {
        a += y * js_cos(a) - x * js_sin(a);
    }
    a
}

fn point_seg(px: f64, py: f64, p: &OPiece) -> f64 {
    let vx = p.x2 - p.x1;
    let vy = p.y2 - p.y1;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 > 0.0 {
        t = (((px - p.x1) * vx + (py - p.y1) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = px - (p.x1 + t * vx);
    let dy = py - (p.y1 + t * vy);
    (dx * dx + dy * dy).sqrt()
}

// Is a car of an organic street in the way of a junction, of the end of a street or of another street?
fn in_the_way(ctx: &Ctx, c: &Parked) -> bool {
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if n.kind != 2 {
            continue;
        }
        let dx = c.x - n.x;
        let dy = c.y - n.y;
        let need = n.hw + 110.0;
        if dx * dx + dy * dy < need * need {
            return true;
        }
    }
    let ux = js_cos(c.angle);
    let uy = js_sin(c.angle);
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        let dx = p.x2 - p.x1;
        let dy = p.y2 - p.y1;
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1.0 {
            continue;
        }
        // a piece running another way (the car's own street bends a little from piece to piece)
        if ((ux * dy - uy * dx) / l).abs() > 0.35 && point_seg(c.x, c.y, &p) < p.hw + 100.0 {
            return true;
        }
    }
    false
}

// Would the car stand on a house (the footprint the house's collision volume has, and a margin)?
fn on_house(car: &CarState, s: &town::HouseSpec) -> bool {
    // and a petrol station's forecourt with the way into it
    if s.civic == worldgen::civic::FUEL {
        let b = crate::premises::approach(s);
        if hits_box(car, b.0, b.1, -s.fy, s.fx, b.2, b.3) {
            return true;
        }
    }
    let c = town::house_centre(s);
    hits_box(car, c.0, c.1, -s.fy, s.fx, s.w * 0.5 + HOUSE_MARGIN, s.d * 0.5 + HOUSE_MARGIN)
}

// May a car stand where the candidate is?
fn pose_is_free(ctx: &Ctx, c: &Parked) -> bool {
    if (c.x * c.x + c.y * c.y).sqrt() < SPAWN_CLEAR {
        return false;
    }
    if c.across && in_the_way(ctx, c) {
        return false;
    }
    for k in 0..ctx.air.len() {
        if ctx.air[k].footprint_distance(c.x, c.y) < AIRFIELD_CLEAR {
            return false;
        }
    }
    let car = CarState::at(c.x, c.y, c.angle);
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        let dx = (lot.x as f64) * OMT_F - c.x;
        let dy = (lot.y as f64) * OMT_F - c.y;
        if dx.abs() < 1200.0 && dy.abs() < 1200.0 && on_house(&car, &town::grid_spec_of(&ctx.seed, &lot, 0.0)) {
            return false;
        }
    }
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        if (lot.px - c.x).abs() < 1200.0 && (lot.py - c.y).abs() < 1200.0 && on_house(&car, &town::organic_spec_of(&ctx.seed, &lot)) {
            return false;
        }
    }
    for k in 0..5 {
        let dx = if k == 1 || k == 2 { 100.0 } else if k == 3 || k == 4 { -100.0 } else { 0.0 };
        let dy = if k == 1 || k == 3 { 100.0 } else if k == 2 || k == 4 { -100.0 } else { 0.0 };
        if ctx.depth(c.x + dx, c.y + dy) > -WATER_CLEAR {
            return false;
        }
    }
    true
}

// A police car at (x, y) heading along (ux, uy).
fn police_car(x: f64, y: f64, ux: f64, uy: f64, across: bool) -> Parked {
    Parked { x: x, y: y, angle: atan2_fine(uy, ux), style: POLICE, paint: 0, look: carbody::BODY_POLICE, rank: 0.0, n: 0, across: across }
}

// The two places before every police station near the chunk. Each car heads away from the door, so neither stands in the other's way.
fn station_candidates(ctx: &Ctx, out: &mut Vec<Parked>) {
    if !ctx.seed.civic {
        return;
    }
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        if lot.civic != civic::POLICE {
            continue;
        }
        let s = town::grid_spec_of(&ctx.seed, &lot, 0.0);
        let (lx, ly) = (-s.fy, s.fx);
        for side in [-1.0, 1.0] {
            // half on the pavement, as the other cars of a lattice street
            let a = s.shift + side * STATION_SIDE;
            let b = OMT_F - ROAD_HW;
            out.push(police_car(s.lcx + lx * a + s.fx * b, s.lcy + ly * a + s.fy * b, side * lx, side * ly, false));
        }
    }
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        if lot.civic != civic::POLICE {
            continue;
        }
        let s = town::organic_spec_of(&ctx.seed, &lot);
        let (lx, ly) = (-s.fy, s.fx);
        let c = town::house_centre(&s);
        for side in [-1.0, 1.0] {
            // the first street met going straight out from there, if it runs along the front
            let px = c.0 + lx * side * STATION_SIDE;
            let py = c.1 + ly * side * STATION_SIDE;
            let mut best = STATION_REACH;
            let mut found: Option<OPiece> = None;
            for i in 0..ctx.opieces.len() {
                let p = ctx.opieces[i];
                let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
                let cross = s.fx * dy - s.fy * dx;
                if cross.abs() < 1.0e-9 {
                    continue;
                }
                let t = ((p.x1 - px) * dy - (p.y1 - py) * dx) / cross; // out from the house
                let v = ((p.x1 - px) * s.fy - (p.y1 - py) * s.fx) / cross; // along the piece
                if t > 0.0 && t < best && v >= 0.0 && v <= 1.0 {
                    best = t;
                    found = Some(p);
                }
            }
            if let Some(p) = found {
                let len = parking_length(&p);
                if len < 1.0 {
                    continue;
                }
                let mut ux = (p.x2 - p.x1) / len;
                let mut uy = (p.y2 - p.y1) / len;
                let same = (ux * lx + uy * ly) * side;
                if same.abs() < 0.9 {
                    continue;
                }
                if same < 0.0 {
                    ux = -ux;
                    uy = -uy;
                }
                // inside the asphalt, as the other cars of an organic street, on the station's side of it
                let (mut nx, mut ny) = (-uy, ux);
                if nx * s.fx + ny * s.fy > 0.0 {
                    nx = -nx;
                    ny = -ny;
                }
                let o = p.hw - 51.0;
                out.push(police_car(px + s.fx * best + nx * o, py + s.fy * best + ny * o, ux, uy, true));
            }
        }
    }
}

// Which of the 8 x 8 chunks from (cx, cy) on could have a car parked in them: bit j * 8 + i for (cx + i, cy + j). It asks the towns' plans and the
// roads, once for all of them, and makes no context, which most chunks then never need. Not set only where parked_cars finds none; all are
// set in a world that is not an island with roads of its own, or is edited. (The plans of the towns round there should be made: farforest's tile_ready.)
pub fn may_park(seed: &Seed, cache: &mut Cache, edited: bool, cx: i32, cy: i32) -> u64 {
    let net = match cache.laid(seed) {
        Some(n) if !edited => n,
        _ => return u64::MAX,
    };
    let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let (x1, y1) = (x0 + 8000.0, y0 + 8000.0);
    let mut out = 0u64;
    let mut mark = |ax: f64, ay: f64, bx: f64, by: f64, m: f64| {
        let (i0, i1) = (chunk_of(ax.min(bx) - m).max(cx), chunk_of(ax.max(bx) + m).min(cx + 7));
        let (j0, j1) = (chunk_of(ay.min(by) - m).max(cy), chunk_of(ay.max(by) + m).min(cy + 7));
        for j in j0..(j1 + 1) {
            for i in i0..(i1 + 1) {
                out |= 1u64 << ((j - cy) * 8 + i - cx);
            }
        }
    };
    let station = STATION_SIDE + STATION_REACH + 1500.0;
    // (a car stands beside a street's middle line, and only the streets inside a town's circle have any)
    let mut laid: Vec<OPiece> = Vec::new();
    net.pieces_near(x0, y0, x1, y1, CAR_GAP, &mut laid);
    for l in net.lots.iter().filter(|l| l.civic == civic::POLICE || l.civic == civic::TERMINAL) {
        mark(l.x, l.y, l.x, l.y, station);
    }
    for s in net.sites.iter() {
        mark(s.2.x, s.2.y, s.2.x, s.2.y, s.2.half + 500.0);
    }
    let mut towns: Vec<Town> = Vec::new();
    towns_near(seed, x0, y0, x1, y1, &mut towns);
    for t in towns.iter() {
        let (tx, ty, r) = ((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F, organic_radius(t));
        let si = cache.org.slot(seed, &mut cache.lakes, t);
        let plan = &cache.org.slots[si];
        for p in plan.pieces.iter().chain(laid.iter()) {
            let (dx, dy) = ((p.x1 + p.x2) * 0.5 - tx, (p.y1 + p.y2) * 0.5 - ty);
            if parking_length(p) >= 1.0 && dx * dx + dy * dy < r * r {
                mark(p.x1, p.y1, p.x2, p.y2, CAR_GAP);
            }
        }
        for l in plan.lots.iter().filter(|l| l.civic == civic::POLICE) {
            mark(l.x, l.y, l.x, l.y, station);
        }
    }
    let mut fields = Vec::new();
    cache.air.near(seed, &mut cache.towns, &mut cache.lakes, x0, y0, x1, y1, &mut fields);
    for af in fields.iter().filter(|a| a.fenced) {
        for b in airbase::park_bays(af).iter() {
            mark(b.0, b.1, b.0, b.1, 0.0);
        }
    }
    out
}

// The cars parked in the chunk of `ctx` (those whose middle is in it), into `out`, which is emptied first.
pub fn parked_cars(ctx: &Ctx, out: &mut Vec<Parked>) {
    out.clear();
    let x0 = (ctx.cx as f64) * 1000.0;
    let y0 = (ctx.cy as f64) * 1000.0;
    let mut all: Vec<Parked> = Vec::new();
    lattice_candidates(ctx, x0, y0, &mut all);
    organic_candidates(ctx, x0, y0, &mut all);
    for i in 0..all.len() {
        let c = all[i];
        if !(c.x >= x0 && c.x < x0 + 1000.0 && c.y >= y0 && c.y < y0 + 1000.0) {
            continue;
        }
        if out.len() >= MAX_PER_CHUNK {
            break;
        }
        // of two candidates too close the higher rank stays: decided on the candidates alone, so that neighbouring chunks agree
        let mut beaten = false;
        for j in 0..all.len() {
            let o = all[j];
            let dx = o.x - c.x;
            let dy = o.y - c.y;
            if j != i && dx * dx + dy * dy < CAR_GAP * CAR_GAP && (o.rank > c.rank || (o.rank == c.rank && j < i)) {
                beaten = true;
                break;
            }
        }
        if !beaten && pose_is_free(ctx, &c) {
            let mut c = c;
            c.n = out.len() as i32;
            out.push(c);
        }
    }
    compound_cars(ctx, out);
    // the police cars keep off every place another car could have, kept or not, so that neighbouring chunks agree
    let mut police: Vec<Parked> = Vec::new();
    station_candidates(ctx, &mut police);
    let mut number = STATION_N;
    for i in 0..police.len() {
        let mut c = police[i];
        if !(c.x >= x0 && c.x < x0 + 1000.0 && c.y >= y0 && c.y < y0 + 1000.0) {
            continue;
        }
        let mut near = false;
        for j in 0..all.len() {
            let dx = all[j].x - c.x;
            let dy = all[j].y - c.y;
            near = near || dx * dx + dy * dy < CAR_GAP * CAR_GAP;
        }
        if !near && pose_is_free(ctx, &c) {
            c.n = number;
            number += 1;
            out.push(c);
        }
    }
    landing_cars(ctx, out);
    if !ctx.edits.is_empty() {
        edit_cars(ctx, out);
    }
}

// The two cars still waiting at each of the ferry's landings (landing.rs), in the lane to the left, their noses to the sea. The landing's
// frame is read off its terminal's lot (worldgen::places).
fn landing_cars(ctx: &Ctx, out: &mut Vec<Parked>) {
    if !ctx.seed.civic {
        return;
    }
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        if lot.civic != civic::TERMINAL {
            continue;
        }
        // the lot is at a = -900, o = 760, its front looking to -o
        let (ux, uy) = (-lot.fy, lot.fx);
        for (i, a, o, style, paint) in [(0, -520.0, -118.0, SEDAN, 2), (1, -250.0, -112.0, PICKUP, 4)] {
            let (da, dn) = (a + 900.0, o - 760.0);
            let (x, y) = (lot.x + ux * da - uy * dn, lot.y + uy * da + ux * dn);
            if chunk_of(x) != ctx.cx || chunk_of(y) != ctx.cy {
                continue;
            }
            let tone = hash2(js_round(x) as i32, js_round(y) as i32, 368);
            let norm = if style == SEDAN { 0.55 } else { 0.4 };
            let share = if style == PICKUP { 0.0 } else { 1.0 };
            out.push(Parked { x: x, y: y, angle: atan2_fine(uy, ux), style: style, paint: paint, look: carbody::variant(style, norm, share, tone), n: LANDING_N + i, rank: 0.0, across: false });
        }
    }
}

// The cars in the car park of an airfield's compound (worldgen::airbase), which the kerb's rules would keep off an airfield.
fn compound_cars(ctx: &Ctx, out: &mut Vec<Parked>) {
    for k in 0..ctx.air.len() {
        let af = ctx.air[k];
        if !af.fenced {
            continue;
        }
        let bays = airbase::park_bays(&af);
        let d = airbase::dir_b(&af);
        for i in 0..bays.len() {
            let (x, y) = bays[i];
            if chunk_of(x) != ctx.cx || chunk_of(y) != ctx.cy || out.len() >= MAX_PER_CHUNK || !airbase::stands(ctx, &af, x, y) {
                continue;
            }
            let hx = js_round(x) as i32;
            let hy = js_round(y) as i32;
            let kind = hash2(hx, hy, 365);
            let (style, norm, share) = if i == 0 {
                (SUV, 0.0, 1.0)
            } else if i == 1 {
                (PICKUP, kind, 0.0)
            } else {
                (SEDAN, kind, 1.0)
            };
            let tone = hash2(hx, hy, 366);
            let paint = ((tone * (PAINTS as f64)) as usize).min(PAINTS - 1) as u8;
            let way = if hash2(hx, hy, 367) < 0.7 { 1.0 } else { -1.0 }; // most are backed in
            let angle = atan2_fine(d.1 * way, d.0 * way);
            let n = out.len() as i32;
            out.push(Parked { x: x, y: y, angle: angle, style: style, paint: paint, look: carbody::variant(style, norm, share, tone), n: n, rank: 0.0, across: false });
        }
    }
}

// The numbers of the cars `e` places in chunk (cx, cy), in the order of its lines: a hash of the place, so that another edit does not
// make one into another, and no two alike.
pub fn placed_numbers(e: &Edits, cx: i32, cy: i32) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for i in 0..e.places.len() {
        let p = e.places[i];
        if p.kind != edits::CAR || chunk_of(p.x) != cx || chunk_of(p.y) != cy {
            continue;
        }
        let mut n = (MAX_PER_CHUNK as i32) + (hash2(js_round(p.x) as i32, js_round(p.y) as i32, 364) * 1.0e9) as i32;
        while out.contains(&n) {
            n += 1;
        }
        out.push(n);
    }
    out
}

// The car a line of an edit file places, with the number `n` (placed_numbers).
pub fn placed_car(p: &Place, n: i32) -> Parked {
    let hx = js_round(p.x) as i32;
    let hy = js_round(p.y) as i32;
    let style = p.variant;
    // the draws a generated car's shape and wear come from: its kind, and its paint with where in the paint's share it fell
    let share = 1.0 - PICKUP_SHARE;
    let kind = if style == PICKUP { share + PICKUP_SHARE * hash2(hx, hy, 362) } else { share * hash2(hx, hy, 362) };
    let tone = ((p.paint as f64) + hash2(hx, hy, 363)) / (PAINTS as f64);
    let look = carbody::variant(style, kind, share, tone);
    Parked { x: p.x, y: p.y, angle: p.turn * (3.141592653589793 / 180.0), style: style, paint: p.paint as u8, look: look, rank: 0.0, n: n, across: false }
}

// An edit file's removals, on the finished list so that the limit of a chunk does not let another in; then the cars it places, which
// no rule keeps off anything and which the limit does not count.
fn edit_cars(ctx: &Ctx, out: &mut Vec<Parked>) {
    let mut kept = 0;
    for i in 0..out.len() {
        if !ctx.edits.gone(edits::CAR, out[i].x, out[i].y) {
            out[kept] = out[i];
            kept += 1;
        }
    }
    out.truncate(kept);
    let numbers = placed_numbers(&ctx.edits, ctx.cx, ctx.cy);
    let mut k = 0;
    for i in 0..ctx.edits.places.len() {
        let p = ctx.edits.places[i];
        if p.kind != edits::CAR || chunk_of(p.x) != ctx.cx || chunk_of(p.y) != ctx.cy {
            continue;
        }
        out.push(placed_car(&p, numbers[k]));
        k += 1;
    }
}
