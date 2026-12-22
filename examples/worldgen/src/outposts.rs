// A tile can hold one clearing. The entire site, including its bank and every
// building, stays within the tile. Both levels of detail ask the same question.
use crate::hash::Seed;
use crate::island::{coast_dist, on_land, BEACH};
use crate::organic::OLot;
use crate::relief::range_near;
use crate::rng::MixRng;
use crate::roads::{build_lattice, floor_div, lot_at, organic_radius, region_of, LAND_MIN_X, OMT_F};
use crate::terrain::{altitude_with, Cache};
use crate::zones::{candidate, forest_chunk, Lobes, CAND_LAKE, REGION};

pub const NUCLEAR: u8 = 5;
pub const LAB: u8 = 6;
pub const PRISON: u8 = 7;
pub const BASE: u8 = 8;
pub const WATCH: u8 = 9;
pub const WATER: u8 = 10;

const NUCLEAR_HALF: f64 = 1450.0;

#[derive(Clone, Copy)]
pub struct Site {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub half: f64,
}

impl Site {
    // Service buildings use the normal oriented lot and walk-in planner.
    fn block(&self, lots: &mut Vec<OLot>, dx: f64, dy: f64, w: f64, d: f64, face: f64) {
        let x = self.x + dx;
        let y = self.y + dy;
        lots.push(OLot { x: x, y: y, fx: 0.0, fy: face, w: w, d: d, front_b: d * 0.5, shift: 0.0, alt: self.z, idx: lots.len() as i32, tx: 0, ty: 0, px: x, py: y, phw: w * 0.5, phd: d * 0.5, civic: self.kind, through: false });
    }

    pub fn buildings(&self, out: &mut Vec<OLot>) {
        match self.kind {
            NUCLEAR => self.block(out, -520.0, 620.0, 760.0, 400.0, 1.0),
            LAB => self.block(out, 0.0, -240.0, 780.0, 540.0, 1.0),
            PRISON => {
                self.block(out, -465.0, -390.0, 700.0, 460.0, 1.0);
                self.block(out, 465.0, -390.0, 700.0, 460.0, 1.0);
                self.block(out, -460.0, 440.0, 600.0, 400.0, -1.0);
            }
            BASE => {
                self.block(out, -530.0, -550.0, 740.0, 400.0, 1.0);
                self.block(out, -530.0, 80.0, 740.0, 400.0, 1.0);
            }
            WATCH => self.block(out, 0.0, 0.0, 200.0, 264.0, 1.0),
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
pub struct Entry {
    tx: i32,
    ty: i32,
    sh: u32,
    relief: bool,
    island: u32,
    organic: bool,
    air: bool,
    value: Option<Site>,
}

pub fn site(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32) -> Option<Site> {
    if !seed.civic {
        return None;
    }
    for i in 0..cache.sites.len() {
        let e = cache.sites[i];
        if e.tx == tx && e.ty == ty && e.sh == seed.sh && e.relief == seed.relief && e.island == seed.island && e.organic == cache.towns.organic && e.air == cache.air.on {
            return e.value;
        }
    }
    let value = choose(seed, cache, tx, ty);
    if cache.sites.len() >= 256 {
        cache.sites.remove(0);
    }
    cache.sites.push(Entry { tx: tx, ty: ty, sh: seed.sh, relief: seed.relief, island: seed.island, organic: cache.towns.organic, air: cache.air.on, value: value });
    value
}

// An island has one nuclear station: the first of its tiles, drawn by the seed, that has room for one. The squares below are as large
// as the island, and most of them would leave it without.
fn island_plant(seed: &Seed, cache: &mut Cache) -> (i32, i32) {
    for i in 0..cache.plants.len() {
        let e = cache.plants[i];
        if e.sh == seed.sh && e.relief == seed.relief && e.island == seed.island && e.organic == cache.towns.organic && e.air == cache.air.on {
            return (e.tx, e.ty);
        }
    }
    let mut rng = MixRng::region(seed, 0, 0, 0x8515);
    let reach = seed.island as f64 / REGION;
    let mut tile = (i32::MAX, i32::MAX);
    for _k in 0..200 {
        let tx = ((rng.next() * 2.0 - 1.0) * reach).floor() as i32;
        let ty = ((rng.next() * 2.0 - 1.0) * reach).floor() as i32;
        if place(seed, cache, tx, ty, NUCLEAR, NUCLEAR_HALF).is_some() {
            tile = (tx, ty);
            break;
        }
    }
    if cache.plants.len() >= 8 {
        cache.plants.remove(0);
    }
    cache.plants.push(Entry { tx: tile.0, ty: tile.1, sh: seed.sh, relief: seed.relief, island: seed.island, organic: cache.towns.organic, air: cache.air.on, value: None });
    tile
}

fn choose(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32) -> Option<Site> {
    let mut rng = MixRng::region(seed, tx, ty, 0x8513);
    let p = rng.next();
    // A tile is 240 m wide and about half the candidates find room. Within 6 km of a start that leaves about one nuclear station, a few
    // laboratories, prisons and bases, some twenty lookouts and ten water towers (civiccheck density).
    // The nuclear station has one candidate tile in each square of 32 (7.7 km), so that two are rarely neighbours.
    let qx = floor_div(tx, 32);
    let qy = floor_div(ty, 32);
    let mut far = MixRng::region(seed, qx, qy, 0x8514);
    let mut nx = qx * 32 + (far.next() * 32.0) as i32;
    let mut ny = qy * 32 + (far.next() * 32.0) as i32;
    if seed.island > 0 {
        let t = island_plant(seed, cache);
        nx = t.0;
        ny = t.1;
    }
    let (kind, half) = if tx == nx && ty == ny {
        (NUCLEAR, NUCLEAR_HALF)
    } else if p < 0.0046 {
        (LAB, 800.0)
    } else if p < 0.0086 {
        (PRISON, 1100.0)
    } else if p < 0.0176 {
        (BASE, 1250.0)
    } else if p < 0.0461 {
        (WATCH, 260.0)
    } else if p < 0.206 {
        (WATER, 260.0)
    } else {
        return None;
    };
    place(seed, cache, tx, ty, kind, half)
}

// The clearing of a site of this kind in this tile, if there is room for it.
fn place(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32, kind: u8, half: f64) -> Option<Site> {
    let mut rng = MixRng::region(seed, tx, ty, 0x8513);
    rng.next(); // choose's
    let x = (tx as f64 + 0.5) * REGION + (rng.next() - 0.5) * 1600.0;
    let y = (ty as f64 + 0.5) * REGION + (rng.next() - 0.5) * 1600.0;
    // On an island the whole clearing and its bank stand inland of the beach; the continent has its sea in the west.
    let dry = if seed.island > 0 { on_land(seed, x, y, half * 1.5 + BEACH + 800.0) } else { x - half >= LAND_MIN_X };
    if !dry || candidate(seed, tx, ty).kind == CAND_LAKE || range_near(seed, x, y, half * 1.5 + 800.0) {
        return None;
    }
    if kind == WATCH && !forest_chunk(seed, &mut Lobes::new(), x, y) {
        return None;
    }
    let ix = (x / OMT_F).round() as i32;
    let iy = (y / OMT_F).round() as i32;
    let mut near = false;
    for j in region_of(iy) - 1..region_of(iy) + 2 {
        for i in region_of(ix) - 1..region_of(ix) + 2 {
            let t = cache.towns.town(seed, i, j);
            if t.ok {
                let dx = x - t.cx as f64 * OMT_F;
                let dy = y - t.cy as f64 * OMT_F;
                let d = (dx * dx + dy * dy).sqrt();
                near = near || d < (t.size as f64 + 6.0) * OMT_F;
                if d < organic_radius(&t) + half * 1.5 + 900.0 {
                    return None;
                }
            }
        }
    }
    if kind == WATER && !near {
        return None;
    }
    // Include the lot's eccentric footprint and a strip beyond the terrain bank.
    let lat = build_lattice(seed, &mut cache.towns, ix - 7, iy - 7);
    for j in iy - 3..iy + 4 {
        for i in ix - 3..ix + 4 {
            let edge = (x - i as f64 * OMT_F).abs().max((y - j as f64 * OMT_F).abs()) - half;
            if edge < 1150.0 && (lat.at(i, j) != 0 || lot_at(seed, &lat, i, j).ok) {
                return None;
            }
        }
    }
    let mut air = Vec::new();
    cache.air.near(seed, &mut cache.towns, &mut cache.lakes, x - half, y - half, x + half, y + half, &mut air);
    for k in 0..air.len() {
        if !air[k].clear_of(cache.towns.organic, x, y, half * 1.5 + 1400.0) {
            return None;
        }
    }
    Some(Site { kind: kind, x: x, y: y, z: altitude_with(seed.sh, x, y, coast_dist(seed, x, y).min(REGION)), half: half })
}
