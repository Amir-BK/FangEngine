// A tile can hold one clearing. The entire site, including its bank and every
// building, stays within the tile. Both levels of detail ask the same question.
use crate::hash::Seed;
use crate::island::{coast_dist, islet, main_dist, on_land, BEACH, ISLETS, ISLET_AIR, ISLET_BASE};
use crate::organic::OLot;
use crate::relief::range_near;
use crate::rng::MixRng;
use crate::roads::{floor_div, lattice_of, lot_at, organic_radius, region_of, LAND_MIN_X, OMT_F};
use crate::terrain::{altitude_at, Cache};
use crate::zones::{candidate, forest_chunk, Lobes, CAND_LAKE, REGION};

pub const NUCLEAR: u8 = 5;
pub const LAB: u8 = 6;
pub const PRISON: u8 = 7;
pub const BASE: u8 = 8;
pub const WATCH: u8 = 9;
pub const WATER: u8 = 10;
pub const MEMORIAL: u8 = 16;

const NUCLEAR_HALF: f64 = 1450.0;
const BASE_HALF: f64 = 1250.0;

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
    if let Some(net) = cache.laid(seed) {
        return net.site(tx, ty);
    }
    for i in 0..cache.sites.len() {
        let e = cache.sites[i];
        if e.tx == tx && e.ty == ty && e.sh == seed.sh && e.relief == seed.relief && e.island == seed.island && e.organic == cache.towns.organic && e.air == cache.air.on {
            return e.value;
        }
    }
    let value = choose(seed, cache, tx, ty);
    if cache.sites.len() >= cache.sites_kept {
        cache.sites.remove(0);
    }
    cache.sites.push(Entry { tx: tx, ty: ty, sh: seed.sh, relief: seed.relief, island: seed.island, organic: cache.towns.organic, air: cache.air.on, value: value });
    value
}

// What an island has for certain: one nuclear station, on the first of its tiles, drawn by the seed, that has room for one (the squares
// below are nearly as large as the island, and some would leave it without), and a base on every islet that is made for one.
#[derive(Clone, Copy)]
pub struct Given {
    sh: u32,
    relief: bool,
    island: u32,
    organic: bool,
    air: bool,
    n: usize,
    tiles: [(i32, i32, u8, f64); ISLETS + 2],
}

fn given(seed: &Seed, cache: &mut Cache) -> Given {
    for i in 0..cache.given.len() {
        let e = cache.given[i];
        if e.sh == seed.sh && e.relief == seed.relief && e.island == seed.island && e.organic == cache.towns.organic && e.air == cache.air.on {
            return e;
        }
    }
    let mut g = Given { sh: seed.sh, relief: seed.relief, island: seed.island, organic: cache.towns.organic, air: cache.air.on, n: 0, tiles: [(0, 0, 0, 0.0); ISLETS + 2] };
    let mut rng = MixRng::region(seed, 0, 0, 0x8515);
    let reach = seed.island as f64 / REGION;
    for _k in 0..if seed.island > 0 { 200 } else { 0 } {
        let tx = ((rng.next() * 2.0 - 1.0) * reach).floor() as i32;
        let ty = ((rng.next() * 2.0 - 1.0) * reach).floor() as i32;
        if place(seed, cache, tx, ty, NUCLEAR, NUCLEAR_HALF).is_some() {
            g.tiles[g.n] = (tx, ty, NUCLEAR, NUCLEAR_HALF);
            g.n += 1;
            break;
        }
    }
    for i in 0..if seed.island > 0 { ISLETS } else { 0 } {
        let e = islet(seed.sh, seed.island, i);
        if e.kind != ISLET_BASE && e.kind != ISLET_AIR {
            continue;
        }
        let mx = (e.x / REGION).floor() as i32;
        let my = (e.y / REGION).floor() as i32;
        let mut done = false;
        for ring in 0i32..5 {
            for dy in -ring..ring + 1 {
                for dx in -ring..ring + 1 {
                    if done || dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    if place(seed, cache, mx + dx, my + dy, BASE, BASE_HALF).is_some() {
                        g.tiles[g.n] = (mx + dx, my + dy, BASE, BASE_HALF);
                        g.n += 1;
                        done = true;
                    }
                }
            }
        }
    }
    // One sword monument in the world, favouring high, temperate ground among a seed's clearings near
    // the starting district. A separate draw keeps the island guarantees stable.
    let mut scout = MixRng::region(seed, 0, 0, 0x8516);
    let mut best = -1.0e9;
    let mut found = false;
    let radius = if seed.island > 0 { reach.min(10.0) } else { 10.0 };
    // If every sample misses, try the remaining district in tile order.
    for k in 0..448 {
        let (tx, ty) = if k < 48 {
            (((scout.next() * 2.0 - 1.0) * radius).floor() as i32, ((scout.next() * 2.0 - 1.0) * radius).floor() as i32)
        } else if found {
            break;
        } else {
            ((k - 48) % 20 - 10, (k - 48) / 20 - 10)
        };
        if g.tiles[..g.n].iter().any(|t| t.0 == tx && t.1 == ty) || ordinary(seed, tx, ty).is_some() {
            continue;
        }
        if let Some(s) = place(seed, cache, tx, ty, MEMORIAL, 1150.0) {
            let score = s.z + 500.0 * crate::biome::biome_weights(seed, s.x, s.y).temperate;
            if score > best {
                g.tiles[g.n] = (tx, ty, MEMORIAL, s.half);
                best = score;
                found = true;
            }
        }
    }
    if found {
        g.n += 1;
    }
    if cache.given.len() >= 8 {
        cache.given.remove(0);
    }
    cache.given.push(g);
    g
}

fn choose(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32) -> Option<Site> {
    if seed.island > 0 || (tx >= -10 && tx < 10 && ty >= -10 && ty < 10) {
        let g = given(seed, cache);
        for i in 0..g.n {
            let t = g.tiles[i];
            if t.0 == tx && t.1 == ty {
                return place(seed, cache, tx, ty, t.2, t.3);
            }
        }
    }
    match ordinary(seed, tx, ty) {
        Some((kind, half)) => place(seed, cache, tx, ty, kind, half),
        None => None,
    }
}

fn ordinary(seed: &Seed, tx: i32, ty: i32) -> Option<(u8, f64)> {
    let mut rng = MixRng::region(seed, tx, ty, 0x8513);
    let p = rng.next();
    // A tile is 240 m wide and about half the candidates find room. Within 6 km of a start that leaves about one nuclear station, a few
    // laboratories, prisons and bases, some twenty lookouts and ten water towers (civiccheck density).
    // The nuclear station has one candidate tile in each square of 32 (7.7 km), so that two are rarely neighbours.
    let qx = floor_div(tx, 32);
    let qy = floor_div(ty, 32);
    let mut far = MixRng::region(seed, qx, qy, 0x8514);
    let nx = qx * 32 + (far.next() * 32.0) as i32;
    let ny = qy * 32 + (far.next() * 32.0) as i32;
    let (kind, half) = if seed.island == 0 && tx == nx && ty == ny {
        (NUCLEAR, NUCLEAR_HALF)
    } else if p < 0.0046 {
        (LAB, 800.0)
    } else if p < 0.0086 {
        (PRISON, 1100.0)
    } else if p < 0.0176 {
        (BASE, BASE_HALF)
    } else if p < 0.0461 {
        (WATCH, 260.0)
    } else if p < 0.206 {
        (WATER, 260.0)
    } else {
        return None;
    };
    Some((kind, half))
}

// The clearing of a site of this kind in this tile, if there is room for it.
fn place(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32, kind: u8, half: f64) -> Option<Site> {
    let mut rng = MixRng::region(seed, tx, ty, 0x8513);
    rng.next(); // choose's
    let x = (tx as f64 + 0.5) * REGION + (rng.next() - 0.5) * 1600.0;
    let y = (ty as f64 + 0.5) * REGION + (rng.next() - 0.5) * 1600.0;
    // On an island the whole clearing and its bank stand inland of the beach; the continent has its sea in the west.
    let dry = if seed.island > 0 { on_land(seed, x, y, half * 1.5 + BEACH + 800.0) } else { x - half >= LAND_MIN_X };
    let islet = seed.island > 0 && main_dist(seed.sh, seed.island, x, y) < 0.0; // no lakes there
    if !dry || (!islet && candidate(seed, tx, ty).kind == CAND_LAKE) || range_near(seed, x, y, half * 1.5 + 800.0) || !crate::upland::gentle(seed, x, y, half, 0.07) {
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
    let organic = cache.towns.organic;
    let lat = lattice_of(seed, &mut cache.towns, organic, ix - 7, iy - 7);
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
    Some(Site { kind: kind, x: x, y: y, z: altitude_at(seed, x, y, coast_dist(seed, x, y).min(REGION)), half: half })
}
