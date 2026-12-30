// Civic services reuse town lots. Rank the whole settlement once, so that neither
// chunk boundaries nor the order in which a player visits them decide the sites.
use crate::hash::Seed;
use crate::organic::OLot;
use crate::outposts::NUCLEAR;
use crate::hash::mixed;
use crate::roads::{dir_x, dir_y, is_large, lattice_of, lot_at, organic_radius, region_of, Lot, Town, TownCache, HAMLET, OMT_F, TOWN, WN};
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
pub const FUEL: u8 = 22; // a petrol station: a kiosk at the back of its lot, and before it a canopy over two pumps
pub const FLATS: u8 = 23; // a block of flats of four storeys (worldlib::flats)
pub const BLOCK: u8 = 28; // one of a large town, three to five storeys
pub const TOWER: u8 = 29; // and one of seven
pub const LODGE: u8 = 25; // the ski lodge of an island (skilift.rs, worldlib::lodge)
// The buildings of the places an island has one of (places.rs). From 50 on: a room's kind is worldlib's SERVICE and the building's code, and
// SERVICE + 30 to 36 are rooms of the shops and the lodge.
pub const HARBOUR_OFFICE: u8 = 50;
pub const WAREHOUSE: u8 = 51;
pub const FISH_HALL: u8 = 52;
pub const LIGHT_KEEPER: u8 = 53;
pub const SMOKEHOUSE: u8 = 54;
pub const BOATSHED: u8 = 55;
pub const TERMINAL: u8 = 56; // the ferry's
pub const TRANSMITTER: u8 = 57; // the hall beside the radio tower
pub const FREIGHTER: u8 = 58; // the ship that ran ashore beside the port: her hold
pub const LIGHTHOUSE: u8 = 59; // on the port's mole
pub const BARN: u8 = 24; // beside a farmhouse of an island's roads (isleroads.rs, worldlib::barn)
pub const BUNKER_SHED: u8 = 26; // the hut in the mountains over the bunker (bunker.rs, worldlib::bunker): a lot like any,
pub const BUNKER: u8 = 27; // and what is under it, which is no lot of its own
// The church of the towns and the larger villages (worldlib::church, docs/design/church.md): one of wharf.rs's houses.
pub const CHURCH: u8 = 40;

// The order a town gives its kinds out in. The first OLDER stood before the shops, the diner and the station; those choose after them,
// and the blocks of flats after those, and the church last, so that no kind that stood before moves (civiccheck gives a town out both
// ways and compares).
pub const ORDER: [u8; 14] = [POLICE, SCHOOL, FIRE, POWER, SQUARE, PLAYGROUND, SHOP, DINER, SHOP, FUEL, FLATS, FLATS, FLATS, CHURCH];
pub const OLDER: usize = 6;
pub const UNFLATTED: usize = 10; // the entries before the blocks of flats

// What a block of flats likes: a lot this wide and deep, this far from the centre in town radii, and this far from another block.
pub const FLATS_WIDE: f64 = 600.0;
pub const FLATS_DEEP: f64 = 440.0;
pub const FLATS_OUT: f64 = 0.55;
pub const FLATS_APART: f64 = 2.0 * OMT_F;

// How many blocks of flats a town has: the smallest towns (size 7) one, the largest three.
pub fn blocks_of_flats(class: i32, size: i32) -> usize {
    if class == TOWN {
        (size - 6).max(1).min(3) as usize
    } else {
        0
    }
}

// A block of flats, of whatever kind?
pub fn flats(kind: u8) -> bool {
    kind == FLATS || kind == BLOCK || kind == TOWER
}

// Are a lot's rooms a home's: a house's, or a flat's?
pub fn homes(kind: u8) -> bool {
    planned(kind) || flats(kind) || kind == LODGE
}

// The rings of a large town (roads::LARGE), in shares of its radius: up to here the centre, where the blocks stand close along the streets, and up to here
// the estates, blocks of flats with houses between them.
pub const CENTRE: f64 = 0.3;
pub const ESTATES: f64 = 0.65;

// What it has, in the order it is given out: a kind, how many, and from which to which share of the radius they stand. What the centre has left are blocks of
// flats, and of the estates' lots those of every other part of them.
const LARGE_HAS: [(u8, usize, f64, f64); 18] = [
    (SQUARE, 1, 0.0, 0.2),
    (CHURCH, 1, 0.0, 0.45), // as near the middle as a lot is deep enough
    (POLICE, 1, 0.0, 0.3),
    (TOWER, 8, 0.05, 0.46),
    (SCHOOL, 2, 0.32, 0.62),
    (FIRE, 1, 0.3, 0.5),
    (FIRE, 1, 0.65, 0.95),
    (POLICE, 1, 0.5, 0.85),
    (POWER, 1, 0.7, 1.0),
    (CHURCH, 1, 0.45, 0.95),
    (SQUARE, 2, 0.35, 0.65),
    (PLAYGROUND, 5, 0.3, 0.68),
    (FUEL, 3, 0.6, 1.0),
    (SHOP, 9, 0.0, 0.3),
    (DINER, 3, 0.0, 0.3),
    (SHOP, 6, 0.34, 0.65),
    (DINER, 1, 0.34, 0.65),
    (SHOP, 4, 0.65, 1.0),
];
const LARGE_APART: f64 = 0.35; // of the radius: two of a kind stand no nearer to each other than this if it can be had
const ESTATE: f64 = 2600.0; // units: an estate is about so wide,
const ESTATES_FLATS: f64 = 0.5; // and this share of them has blocks of flats
const BLOCK_WIDE: f64 = 512.0; // no block stands on a lot that is narrower
const BLOCK_DEEP: f64 = 360.0; // or less deep

// What the station asks of a lot: this deep, and this far from the centre in town radii.
pub const FUEL_DEEP: f64 = 480.0;
pub const FUEL_OUT: f64 = 0.6;

// What a church asks of a lot (worldlib::church is 352 wide and at least 480 deep), how near the centre it would be, in town radii, and
// the smallest village that has one.
pub const CHURCH_WIDE: f64 = 400.0;
pub const CHURCH_DEEP: f64 = 480.0;
pub const CHURCH_IN: f64 = 0.6;
pub const CHURCH_SIZE: i32 = 5;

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

#[derive(Clone, Copy)]
pub struct Site {
    pub x: i32, // of a grid lot (an organic one is its number in the list)
    pub y: i32,
    pub px: f64,
    pub py: f64,
    pub radius: f64, // from the centre, in town radii
    pub w: f64,
    pub d: f64,
    pub through: bool,
    pub kind: u8,
}

fn assign(t: &Town, sites: &mut Vec<Site>, kinds: &[u8]) {
    if t.class == HAMLET {
        return;
    }
    if is_large(t) {
        assign_large(sites, kinds);
        return;
    }
    let mut school = (0.0, 0.0);
    let mut shop = false;
    let mut blocks: Vec<(f64, f64)> = Vec::new(); // where the blocks of flats given out so far are
    // Only take spare plots after all essential services have chosen theirs. The shops, the diner and the station choose last, so that
    // no kind that stood before them moves.
    for k in 0..kinds.len() {
        let kind = kinds[k];
        // Small villages share a district police station and power plant with town, and have one shop and no diner; the smallest
        // have no petrol station either.
        if t.class != TOWN && (kind == POWER || kind == DINER || (kind == SHOP && shop) || ((kind == POLICE || kind == FUEL) && t.size < 6)) {
            continue;
        }
        if kind == CHURCH && t.class != TOWN && t.size < CHURCH_SIZE {
            continue;
        }
        if kind == FLATS && blocks.len() >= blocks_of_flats(t.class, t.size) {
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
                FUEL => {
                    // on the way out of town: a street that goes on wins outright, then the farther the better
                    if s.d < FUEL_DEEP || s.radius < FUEL_OUT {
                        continue;
                    }
                    road * 10.0 + s.radius
                }
                FLATS => {
                    // a large lot in the middle ring, away from the other blocks
                    let large = if s.w >= FLATS_WIDE && s.d >= FLATS_DEEP { 4.0 } else { 0.0 };
                    let near = blocks.iter().any(|b| (b.0 - s.px) * (b.0 - s.px) + (b.1 - s.py) * (b.1 - s.py) < FLATS_APART * FLATS_APART);
                    large - (s.radius - FLATS_OUT).abs() * 3.0 - road * 0.1 - if near { 6.0 } else { 0.0 }
                }
                CHURCH => {
                    // near the middle first, then on a street that goes on; only a lot the building fits on
                    if s.d < CHURCH_DEEP || s.w < CHURCH_WIDE {
                        continue;
                    }
                    (if s.radius <= CHURCH_IN { 4.0 } else { 0.0 }) + road - s.radius
                }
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
            if kind == FLATS {
                blocks.push((sites[best].px, sites[best].py));
            }
            if kind == SCHOOL {
                school = (sites[best].px, sites[best].py);
            }
        }
    }
}

// The kinds of a large town's lots.
fn assign_large(sites: &mut Vec<Site>, kinds: &[u8]) {
    let mut given: Vec<(u8, usize)> = Vec::new(); // each kind and the site that has it
    for (kind, count, from, to) in LARGE_HAS {
        if kind != TOWER && !kinds.contains(&kind) {
            continue;
        }
        for _ in 0..count {
            let mut best = None;
            let mut high = f64::NEG_INFINITY;
            for i in 0..sites.len() {
                let s = &sites[i];
                if s.kind != 0 || s.d < BLOCK_DEEP || s.radius < from || s.radius >= to || (kind == FUEL && s.d < FUEL_DEEP) || (kind == TOWER && s.w < BLOCK_WIDE) || (kind == CHURCH && (s.w < CHURCH_WIDE || s.d < CHURCH_DEEP)) {
                    continue;
                }
                let road = if s.through { 1.0 } else { 0.0 };
                let likes = match kind {
                    SQUARE => s.w / 800.0 + s.d / 800.0 - s.radius * 3.0,
                    SCHOOL => s.w / 250.0 + s.d / 400.0 - road * 0.5,
                    PLAYGROUND => -road,
                    TOWER => -(s.w - 600.0).abs() / 200.0,
                    CHURCH => road - s.radius * if from == 0.0 { 12.0 } else { 0.0 },
                    POWER => (s.w + s.d) / 900.0 - road,
                    FUEL => road * 6.0,
                    _ => road * 1.5,
                };
                // (far from the others of its kind, in shares of the radius)
                let mut apart = 1.0f64;
                for (other, at) in given.iter() {
                    if *other == kind {
                        let o = &sites[*at];
                        let far = ((o.px - s.px) * (o.px - s.px) + (o.py - s.py) * (o.py - s.py)).sqrt();
                        let radius = (s.px * s.px + s.py * s.py).sqrt() / s.radius.max(1.0e-6);
                        apart = apart.min(far / (radius * LARGE_APART));
                    }
                }
                let score = likes + 5.0 * apart + 0.6 * mixed(s.px, s.py, 7100 + kind as i32);
                if score > high {
                    high = score;
                    best = Some(i);
                }
            }
            if let Some(i) = best {
                sites[i].kind = kind;
                given.push((kind, i));
            }
        }
    }
    for s in sites.iter_mut() {
        let estate = mixed((s.px / ESTATE).floor(), (s.py / ESTATE).floor(), 7140) < ESTATES_FLATS;
        if s.kind == 0 && s.w >= BLOCK_WIDE && s.d >= BLOCK_DEEP && (s.radius < CENTRE || (s.radius < ESTATES && estate)) {
            s.kind = BLOCK;
        }
    }
}

pub fn organic(t: &Town, lots: &mut Vec<OLot>) {
    let sites = organic_sites(t, lots, &ORDER);
    for i in 0..sites.len() {
        lots[i].civic = sites[i].kind;
    }
}

// The lots of an organic town's plan with the kinds of `kinds` given out among them, in their order.
pub fn organic_sites(t: &Town, lots: &Vec<OLot>, kinds: &[u8]) -> Vec<Site> {
    let mut sites = Vec::new();
    for i in 0..lots.len() {
        let l = lots[i];
        let dx = l.px - t.cx as f64 * OMT_F;
        let dy = l.py - t.cy as f64 * OMT_F;
        sites.push(Site { x: 0, y: 0, px: dx, py: dy, radius: (dx * dx + dy * dy).sqrt() / organic_radius(t), w: l.w, d: l.d, through: l.through, kind: 0 });
    }
    assign(t, &mut sites, kinds);
    sites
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
    let mut sites = grid_sites(seed, towns, tx, ty, &ORDER);
    sites.retain(|s| s.kind != 0);
    District { sh: seed.sh, relief: seed.relief, island: seed.island, tx: tx, ty: ty, sites: sites }
}

// The town lots of grid town (tx, ty) with the kinds of `kinds` given out among them, in their order. None for a hamlet.
pub fn grid_sites(seed: &Seed, towns: &mut TownCache, tx: i32, ty: i32, kinds: &[u8]) -> Vec<Site> {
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
        assign(&t, &mut sites, kinds);
    }
    sites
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
