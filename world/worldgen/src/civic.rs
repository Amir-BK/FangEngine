// Civic services reuse town lots. Rank the whole settlement once, so that neither
// chunk boundaries nor the order in which a player visits them decide the sites.
use crate::hash::Seed;
use crate::organic::OLot;
use crate::outposts::NUCLEAR;
use crate::roads::{dir_x, dir_y, lattice_of, lot_at, organic_radius, region_of, Lot, Town, TownCache, HAMLET, OMT_F, TOWN, WN};
use crate::rng::MixRng;

pub const POLICE: u8 = 1;
pub const SCHOOL: u8 = 2;
pub const FIRE: u8 = 3;
pub const POWER: u8 = 4;

// 5..13 are outposts and walk-in structures (worldlib::sites).
pub const SQUARE: u8 = 14;
pub const PLAYGROUND: u8 = 15;

// Town lots again (LOT_KINDS and on; worldlib::premises).
pub const SHOP: u8 = 20;
pub const DINER: u8 = 21;

pub fn park(kind: u8) -> bool {
    kind == SQUARE || kind == PLAYGROUND
}

// A lot's kind is a code: 0 a house, 1..4 the towns' services, 5..18 outposts, sites and public spaces. The codes from here on are
// town lots again, so that what holds of the outposts' and the sites' codes does not hold of them.
pub const LOT_KINDS: u8 = 20;

// Did the house planner make it? Every other code has a plan of its own.
pub fn planned(kind: u8) -> bool {
    kind == 0
}

// Part of an outpost, of an airfield's compound or of a public space: no line of an edit file takes it away.
pub fn fixed(kind: u8) -> bool {
    kind >= NUCLEAR && kind < LOT_KINDS
}

// The first two draws of town::grid_spec_of.
pub fn footprint(seed: &Seed, x: i32, y: i32) -> (MixRng, f64, f64) {
    let mut key = seed.key();
    key.word("bld");
    key.int(x as i64);
    key.int(y as i64);
    let mut r = MixRng::from_key(&key);
    let w = 520.0 + r.next() * 280.0;
    let d = 400.0 + r.next() * 220.0;
    (r, w, d)
}

struct Site {
    x: i32,
    y: i32,
    px: f64,
    py: f64,
    radius: f64, // from the centre, in town radii
    w: f64,
    d: f64,
    through: bool,
    kind: u8,
}

fn assign(t: &Town, sites: &mut Vec<Site>) {
    if t.class == HAMLET {
        return;
    }
    let mut school = (0.0, 0.0);
    let mut shop = false;
    // Only take spare plots after all essential services have chosen theirs. The shops and the diner choose last, so that no kind
    // that stood before them moves.
    for kind in [POLICE, SCHOOL, FIRE, POWER, SQUARE, PLAYGROUND, SHOP, DINER, SHOP] {
        // Small villages share a district police station and power plant with town, and have one shop and no diner.
        if t.class != TOWN && (kind == POWER || kind == DINER || (kind == SHOP && shop) || (kind == POLICE && t.size < 6)) {
            continue;
        }
        let mut best = sites.len();
        let mut high = -100.0;
        for i in 0..sites.len() {
            let s = &sites[i];
            if s.kind != 0 || s.d < 360.0 {
                continue;
            }
            let road = if s.through { 1.0 } else { 0.0 };
            let score = match kind {
                POLICE => road * 0.25 - s.radius,
                SCHOOL => s.w / 250.0 + s.d / 400.0 - (s.radius - 0.5).abs() - road * 0.3,
                SQUARE => 0.25 * road - s.radius + s.w / 1600.0,
                PLAYGROUND => {
                    let dx = school.0 - s.px;
                    let dy = school.1 - s.py;
                    -(dx * dx + dy * dy).sqrt() / OMT_F - road * 0.8
                }
                FIRE => road + s.w / 400.0 - (s.radius - 0.7).abs(),
                SHOP | DINER => road * 0.3 - s.radius,
                _ => {
                    if s.radius < 0.62 {
                        continue;
                    }
                    s.radius + (s.w + s.d) / 900.0
                }
            };
            if score > high {
                high = score;
                best = i;
            }
        }
        if best < sites.len() {
            sites[best].kind = kind;
            shop = shop || kind == SHOP;
            if kind == SCHOOL {
                school = (sites[best].px, sites[best].py);
            }
        }
    }
}

pub fn organic(t: &Town, lots: &mut Vec<OLot>) {
    let mut sites = Vec::new();
    for i in 0..lots.len() {
        let l = lots[i];
        let dx = l.px - t.cx as f64 * OMT_F;
        let dy = l.py - t.cy as f64 * OMT_F;
        sites.push(Site { x: 0, y: 0, px: dx, py: dy, radius: (dx * dx + dy * dy).sqrt() / organic_radius(t), w: l.w, d: l.d, through: l.through, kind: 0 });
    }
    assign(t, &mut sites);
    for i in 0..sites.len() {
        lots[i].civic = sites[i].kind;
    }
}

pub struct District {
    sh: u32,
    relief: bool,
    island: u32,
    tx: i32,
    ty: i32,
    sites: Vec<Site>,
}

fn district(seed: &Seed, towns: &mut TownCache, tx: i32, ty: i32) -> District {
    let t = towns.town(seed, tx, ty);
    let mut sites = Vec::new();
    if t.ok && t.class != HAMLET {
        // Four lattice windows, each with its one-cell road border.
        let n = WN - 2;
        for by in 0..2 {
            for bx in 0..2 {
                let x0 = t.cx + (bx - 1) * n;
                let y0 = t.cy + (by - 1) * n;
                let lat = lattice_of(seed, towns, false, x0 - 1, y0 - 1);
                for y in y0..y0 + n {
                    for x in x0..x0 + n {
                        if region_of(x) != tx || region_of(y) != ty {
                            continue;
                        }
                        let dx = x - t.cx;
                        let dy = y - t.cy;
                        let radius = ((dx * dx + dy * dy) as f64).sqrt() / t.size as f64;
                        if radius > 1.35 {
                            continue;
                        }
                        let l = lot_at(seed, &lat, x, y);
                        if !l.ok || !l.town {
                            continue;
                        }
                        let ax = dir_x(l.front);
                        let ay = dir_y(l.front);
                        let through = lat.at(x + ax - ay, y + ay + ax) != 0 && lat.at(x + ax + ay, y + ay - ax) != 0;
                        let (_, w, d) = footprint(seed, x, y);
                        sites.push(Site { x: x, y: y, px: dx as f64 * OMT_F, py: dy as f64 * OMT_F, radius: radius, w: w, d: d, through: through, kind: 0 });
                    }
                }
            }
        }
        assign(&t, &mut sites);
        sites.retain(|s| s.kind != 0);
    }
    District { sh: seed.sh, relief: seed.relief, island: seed.island, tx: tx, ty: ty, sites: sites }
}

pub fn grid(seed: &Seed, towns: &mut TownCache, cache: &mut Vec<District>, lot: &Lot) -> u8 {
    if !seed.civic || !lot.town || towns.organic {
        return 0;
    }
    let tx = region_of(lot.x);
    let ty = region_of(lot.y);
    let mut k = 0;
    while k < cache.len() {
        let d = &cache[k];
        if d.tx == tx && d.ty == ty && d.sh == seed.sh && d.relief == seed.relief && d.island == seed.island {
            break;
        }
        k += 1;
    }
    if k == cache.len() {
        if k >= 128 {
            cache.remove(0);
            k -= 1;
        }
        cache.push(district(seed, towns, tx, ty));
    }
    let sites = &cache[k].sites;
    for i in 0..sites.len() {
        if sites[i].x == lot.x && sites[i].y == lot.y {
            return sites[i].kind;
        }
    }
    0
}
