// worldgen::places - the places an island has one of (docs/design/landmarks.md): the radio tower on a hill, the park before the sword
// memorial, the port, the fishermen's jetties and the ferry's two landings. Only with roads of its own (Seed::laid) and Seed::civic.
//
// They are chosen once, by isleroads.rs: the park when the roads between the towns lie, for the memorial's road is to end at its gate; all
// others when the roads to the airfields and sites lie too. So of what was there only the memorial's road moves, and each place gets a road
// to its gate like a site's. What stands there is in the lots at the end of the list, after the ski lodge's.
//
// Every place has a frame of its own, a `Spot`: `a` runs along (ux, uy), `o` to its left, (-uy, ux). Everything about a place is in those
// numbers, here and in worldlib. The tower: `a` to the gate. The park: from the statue down to the gate. By the water: out to sea, a = 0 on
// the shore line.

use crate::airfield::Airfield;
use crate::basins::land;
use crate::hash::Seed;
use crate::island::{cliff_share, coast_dist, islet, main_dist, shore_on_ray, Islet, ISLETS, ISLET_AIR};
use crate::islerivers::IsleRivers;
use crate::isleroads::{Goal, FARM};
use crate::organic::{rpad_distance, OLot};
use crate::organic_streets::{COUNTRY, RURAL};
use crate::outposts::{Site, MEMORIAL};
use crate::roads::{organic_radius, Town, HAMLET, OMT_F};
use crate::terrain::{altitude_at, LOT_OFF_RIVER};
use crate::water::{cos64, sin64};

// What a place is; also `Site::kind` of the squares that keep others off, and of a landmark seen from afar. (A lot's `civic` code is another
// number, from civic::HARBOUR_OFFICE on; the two never meet.)
pub const TOWER: u8 = 40;
pub const PARK: u8 = 41;
pub const PORT: u8 = 42;
pub const FISHERS: u8 = 43;
pub const FERRY: u8 = 44; // the landing on the main island
pub const FERRY_ISLE: u8 = 45; // and the one across

const SHUT: u32 = 0xffff_ffff; // IsleRivers::lake_at where there is no lake

#[derive(Clone, Copy)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the level of its ground, or of its quay
    pub ux: f64,
    pub uy: f64,
}

impl Spot {
    pub fn at(&self, a: f64, o: f64) -> (f64, f64) {
        (self.x + self.ux * a - self.uy * o, self.y + self.uy * a + self.ux * o)
    }

    // Where a point is in the frame: (a, o).
    pub fn of(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        (dx * self.ux + dy * self.uy, dy * self.ux - dx * self.uy)
    }

    // The rectangle a0..a1 by o0..o1 as the terrain keeps a pad, level at `z`, with a bank of `bank`.
    pub fn pad(&self, a0: f64, a1: f64, o0: f64, o1: f64, z: f64, bank: f64) -> [f64; 9] {
        let (x, y) = self.at((a0 + a1) * 0.5, (o0 + o1) * 0.5);
        [x, y, self.ux, self.uy, (a1 - a0) * 0.5, (o1 - o0) * 0.5, z, bank, 0.0]
    }

    // A lot with its middle at (a, o), its front looking along (fa, fo) of the frame.
    fn lot(&self, civic: u8, a: f64, o: f64, fa: f64, fo: f64, w: f64, d: f64, z: f64) -> OLot {
        let (x, y) = self.at(a, o);
        let (fx, fy) = (self.ux * fa - self.uy * fo, self.uy * fa + self.ux * fo);
        OLot { civic: civic, through: false, x: x, y: y, fx: fx, fy: fy, w: w, d: d, front_b: d * 0.5, shift: 0.0, alt: z, idx: 0, tx: if civic == 0 { FARM } else { 0 }, ty: 0, px: x, py: y, phw: w * 0.5 + 50.0, phd: d * 0.5 + 50.0 }
    }

    fn goal(&self, a: f64, o: f64, side: f64, cls: i32, inn: f64) -> Goal {
        let (x, y) = self.at(a, o);
        Goal { x: x, y: y, dx: self.ux * side, dy: self.uy * side, cls: cls, inn: inn }
    }
}

// ---------------------------------------------------------------- the tower

pub const TOWER_FOOT: f64 = 600.0; // the lattice's radius at the ground
pub const TOWER_TOP: f64 = 5000.0; // and its height, 150 m
pub const TOWER_YARD: [f64; 4] = [-800.0, 1650.0, -800.0, 900.0]; // a0, a1, o0, o1 of its level ground
pub const HALL: [f64; 4] = [1150.0, 520.0, 640.0, 448.0]; // the transmitter hall: a, o, its width and depth; its front looks at the lane, o = 0
const TOWER_BANK: f64 = 460.0;

#[derive(Clone)]
pub struct Tower {
    pub at: Spot,
}

// ---------------------------------------------------------------- the park

pub const PARK_HALF: f64 = 1500.0; // half its width
pub const PARK_BANK: f64 = 460.0; // the stairs between two terraces, along `a`; and the slope at the sides
pub const PARK_FROM: f64 = 1150.0; // the statue's own square ends here (Site::half), its stairs begin
pub const PARK_LONG: [f64; 5] = [1400.0, 2000.0, 500.0, 900.0, 800.0]; // the terraces, from the statue down to the gate
pub const MOUND: f64 = 240.0; // the statue's square stands so far above its own ground (outposts.rs)
const PARK_STEP: f64 = 250.0; // the most from one terrace to the next: a walker's climb over PARK_BANK

#[derive(Clone, Copy)]
pub struct Terrace {
    pub a0: f64,
    pub a1: f64,
    pub z: f64,
}

#[derive(Clone)]
pub struct Park {
    pub at: Spot, // the statue; z its square's level
    pub terraces: [Terrace; 5],
}

// ---------------------------------------------------------------- by the water

// A floor over the water (or the beach) to walk on: a0..a1 by o0..o1. `solid`: a wall or a bank of stones down to the bed; else on piles.
#[derive(Clone, Copy)]
pub struct Deck {
    pub a0: f64,
    pub a1: f64,
    pub o0: f64,
    pub o1: f64,
    pub solid: bool,
}

#[derive(Clone)]
pub struct Quay {
    pub kind: u8,
    pub at: Spot, // on the shore; u out to sea; z the level of yard and decks alike
    pub half: f64, // half the yard's width
    pub back: f64, // the yard reaches so far inland; the gate is there, at o = 0
    pub gate: f64, // the road's own end is so far inland: no road is laid nearer the sea than isleroads' SHORE
    pub inn: f64, // from there it goes straight on so far, into the yard
    pub decks: Vec<Deck>,
}

const YARD_EDGE: f64 = -600.0; // the level yard ends there, under the decks' ends
const YARD_BANK: f64 = 400.0; // and the ground is as it was well before the shore line, which far.frag draws from the same numbers

// The port. Its mole goes out on the left of the basin and turns before it, with the light at its end; the pier is on the right.
pub const PORT_HALF: f64 = 2600.0;
pub const PORT_BACK: f64 = 2500.0;
pub const PORT_DECKS: [Deck; 5] = [
    Deck { a0: -700.0, a1: 900.0, o0: -1900.0, o1: 1900.0, solid: true },
    Deck { a0: 900.0, a1: 3500.0, o0: 1450.0, o1: 1800.0, solid: false },
    Deck { a0: -700.0, a1: 3600.0, o0: -2500.0, o1: -2200.0, solid: true },
    Deck { a0: 3300.0, a1: 3600.0, o0: -2200.0, o1: 0.0, solid: true },
    Deck { a0: 3200.0, a1: 3700.0, o0: 0.0, o1: 500.0, solid: true }, // under the light
];
pub const PORT_LIGHT: [f64; 2] = [3450.0, 250.0]; // the lighthouse at the mole's end; its door looks along the mole
pub const PORT_SHIP: [f64; 2] = [-520.0, 2270.0]; // the freighter, her bow to the sea, on the beach beside the quay

pub const FISHERS_HALF: f64 = 1300.0;
pub const FISHERS_BACK: f64 = 1700.0;
pub const FISHERS_DECKS: [Deck; 2] = [
    Deck { a0: -700.0, a1: 1700.0, o0: -75.0, o1: 75.0, solid: false },
    Deck { a0: 1700.0, a1: 1850.0, o0: -450.0, o1: 450.0, solid: false },
];

pub const FERRY_HALF: f64 = 1200.0;
pub const FERRY_BACK: f64 = 2000.0;
pub const FERRY_DECKS: [Deck; 2] = [
    Deck { a0: -700.0, a1: 1300.0, o0: -260.0, o1: 260.0, solid: true }, // the way down to the ferry
    Deck { a0: -700.0, a1: 1900.0, o0: 420.0, o1: 560.0, solid: false }, // for those on foot, and what the ferry lies against
];

impl Quay {
    // The ground levelled for its yard.
    pub fn yard(&self) -> [f64; 9] {
        self.at.pad(-self.back, YARD_EDGE, -self.half, self.half, self.at.z, YARD_BANK)
    }

    pub fn deck(&self, k: usize) -> [f64; 9] {
        let d = self.decks[k];
        self.at.pad(d.a0, d.a1, d.o0, d.o1, self.at.z, 1.0)
    }

    // How far out to sea anything of it stands.
    pub fn out(&self) -> f64 {
        let mut far: f64 = 0.0;
        for d in self.decks.iter() {
            far = far.max(d.a1);
        }
        far
    }

    pub fn goal(&self) -> Goal {
        self.at.goal(-self.gate, 0.0, -1.0, if self.kind == FISHERS { RURAL } else { COUNTRY }, self.inn)
    }

    fn lots(&self, out: &mut Vec<OLot>) {
        let s = &self.at;
        let z = s.z;
        if self.kind == PORT {
            out.push(s.lot(crate::civic::HARBOUR_OFFICE, -950.0, 560.0, 1.0, 0.0, 448.0, 384.0, z));
            out.push(s.lot(crate::civic::WAREHOUSE, -1000.0, -1000.0, 1.0, 0.0, 800.0, 544.0, z));
            out.push(s.lot(crate::civic::FISH_HALL, -1000.0, 1500.0, 1.0, 0.0, 704.0, 448.0, z));
            out.push(s.lot(crate::civic::LIGHT_KEEPER, -860.0, -2150.0, 1.0, 0.0, 352.0, 352.0, z));
            out.push(s.lot(crate::civic::FREIGHTER, PORT_SHIP[0], PORT_SHIP[1], 0.0, -1.0, 800.0, 320.0, z));
            let mut light = s.lot(crate::civic::LIGHTHOUSE, PORT_LIGHT[0], PORT_LIGHT[1], 0.0, -1.0, 240.0, 240.0, z);
            light.phw = 130.0; // (the bed beside the mole stays as it is)
            light.phd = 130.0;
            out.push(light);
            // where those who work there live: a row behind the sheds, looking at the harbour
            for k in 0..4 {
                let o = [-1900.0, -850.0, 850.0, 1900.0][k];
                out.push(s.lot(0, -2100.0, o, 1.0, 0.0, 544.0, 416.0, z));
            }
        } else if self.kind == FISHERS {
            out.push(s.lot(crate::civic::SMOKEHOUSE, -1300.0, -850.0, 0.0, 1.0, 320.0, 320.0, z));
            out.push(s.lot(crate::civic::BOATSHED, -890.0, 520.0, 1.0, 0.0, 320.0, 448.0, z));
            out.push(s.lot(crate::civic::BOATSHED, -890.0, 980.0, 1.0, 0.0, 320.0, 448.0, z));
        } else {
            out.push(s.lot(crate::civic::TERMINAL, -900.0, 760.0, 0.0, -1.0, 512.0, 352.0, z));
        }
    }
}

// ---------------------------------------------------------------- all of them

#[derive(Clone)]
pub struct Places {
    pub tower: Option<Tower>,
    pub park: Option<Park>,
    pub quays: Vec<Quay>, // the port, the ferry's landings (the main island's first), the fishermen's
    pub crossing: f64, // from landing to landing, or 0
}

impl Tower {
    pub fn pad(&self) -> [f64; 9] {
        self.at.pad(TOWER_YARD[0], TOWER_YARD[1], TOWER_YARD[2], TOWER_YARD[3], self.at.z, TOWER_BANK)
    }

    pub fn goal(&self) -> Goal {
        self.at.goal(TOWER_YARD[1], 0.0, 1.0, RURAL, 300.0)
    }
}

impl Park {
    pub fn pads(&self) -> [[f64; 9]; 5] {
        let of = |t: Terrace| self.at.pad(t.a0, t.a1, -PARK_HALF, PARK_HALF, t.z, PARK_BANK);
        let t = &self.terraces;
        [of(t[0]), of(t[1]), of(t[2]), of(t[3]), of(t[4])]
    }

    pub fn goal(&self) -> Goal {
        self.at.goal(self.terraces[4].a1, 0.0, 1.0, COUNTRY, 60.0)
    }
}

impl Places {
    pub fn none() -> Places {
        Places { tower: None, park: None, quays: Vec::new(), crossing: 0.0 }
    }

    pub fn quay(&self, kind: u8) -> Option<&Quay> {
        self.quays.iter().find(|q| q.kind == kind)
    }

    // The levelled ground, each with a bank of its own in [7].
    pub fn pads(&self) -> Vec<[f64; 9]> {
        let mut out = Vec::new();
        if let Some(t) = &self.tower {
            out.push(t.pad());
        }
        if let Some(p) = &self.park {
            out.extend(p.pads().iter());
        }
        for q in self.quays.iter() {
            out.push(q.yard());
        }
        out
    }

    // Where nothing wild grows although the ground is as it was, or a bank: all of the park, the mound and the slopes between its terraces.
    pub fn cleared(&self) -> Option<[f64; 9]> {
        self.park.as_ref().map(|p| p.at.pad(-PARK_FROM, p.terraces[4].a1 + 120.0, -PARK_HALF - 60.0, PARK_HALF + 60.0, p.at.z, 1.0))
    }

    // The decks, as pads.
    pub fn decks(&self) -> Vec<[f64; 9]> {
        let mut out = Vec::new();
        for q in self.quays.iter() {
            for k in 0..q.decks.len() {
                out.push(q.deck(k));
            }
        }
        out
    }

    // Their gates, but for the park's: that is the memorial's (`gate_of`).
    pub fn goals(&self) -> Vec<Goal> {
        let mut out = Vec::new();
        for q in self.quays.iter() {
            out.push(q.goal());
        }
        if let Some(t) = &self.tower {
            out.push(t.goal());
        }
        out
    }

    // Which place's gate a road ends at that ends in (x, y).
    pub fn ends_at(&self, x: f64, y: f64) -> u8 {
        let near = |g: Goal| (g.x - g.dx * g.inn - x).abs() + (g.y - g.dy * g.inn - y).abs() < 2.0;
        for q in self.quays.iter() {
            if near(q.goal()) {
                return q.kind;
            }
        }
        if let Some(t) = &self.tower {
            if near(t.goal()) {
                return TOWER;
            }
        }
        0
    }

    // Where a site's road ends: the memorial's at the park's gate, if it has one.
    pub fn gate_of(&self, s: &Site) -> Goal {
        if s.kind == MEMORIAL {
            if let Some(p) = &self.park {
                return p.goal();
            }
        }
        crate::isleroads::site_goal(s)
    }

    // The level a site stands at: the statue on its mound.
    pub fn level_of(&self, s: &Site) -> f64 {
        match &self.park {
            Some(p) if s.kind == MEMORIAL => p.at.z,
            _ => s.z,
        }
    }

    // Squares over all of it, as sites: what keeps off a site keeps off these.
    pub fn squares(&self) -> Vec<Site> {
        let mut out: Vec<Site> = Vec::new();
        for p in self.pads().iter() {
            // a long pad has several
            let (long, short) = (p[4].max(p[5]), p[4].min(p[5]));
            let (dx, dy) = if p[4] >= p[5] { (p[2], p[3]) } else { (-p[3], p[2]) };
            let n = (long / short).ceil().max(1.0) as i32;
            for k in 0..n {
                let t = (((k as f64) + 0.5) / (n as f64) * 2.0 - 1.0) * long;
                out.push(Site { kind: PARK, x: p[0] + dx * t, y: p[1] + dy * t, z: p[6], half: short * (dx.abs() + dy.abs()) });
            }
        }
        out
    }

    pub fn lots(&self) -> Vec<OLot> {
        let mut out = Vec::new();
        for q in self.quays.iter() {
            q.lots(&mut out);
        }
        if let Some(t) = &self.tower {
            out.push(t.at.lot(crate::civic::TRANSMITTER, HALL[0], HALL[1], 0.0, -1.0, HALL[2], HALL[3], t.at.z));
        }
        out
    }
}

// ---------------------------------------------------------------- choosing

struct Look<'a> {
    seed: &'a Seed,
    water: &'a IsleRivers,
    towns: &'a Vec<Town>,
    fields: &'a Vec<Airfield>,
    sites: &'a Vec<Site>,
    roads: &'a Vec<[f64; 2]>, // the cells the roads between the towns go through
    taken: Vec<[f64; 9]>,
    shut: &'a Vec<[f64; 2]>, // gates no road could come to
}

const CELL_OFF: f64 = 1000.0; // a road is drawn up to a cell's width and its own beside its cells

fn hyp(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

impl Look<'_> {
    // Is a rectangle clear of everything that stands? (`land`: that of rivers and lakes too, and on dry land.)
    fn clear(&self, p: &[f64; 9], room: f64) -> bool {
        let far = |x: f64, y: f64| rpad_distance(p, x, y, 1.0);
        for t in self.towns.iter() {
            if far((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F) < organic_radius(t) + room {
                return false;
            }
        }
        for s in self.sites.iter() {
            if far(s.x, s.y) < s.half * 1.42 + 460.0 + room {
                return false;
            }
        }
        for q in self.taken.iter() {
            if far(q[0], q[1]) < hyp(q[4], q[5]) + 600.0 + room {
                return false;
            }
        }
        let reach = hyp(p[4], p[5]);
        for c in self.roads.iter() {
            if (c[0] - p[0]).abs().max((c[1] - p[1]).abs()) < reach + CELL_OFF && far(c[0], c[1]) < CELL_OFF {
                return false;
            }
        }
        let (nu, nv) = ((p[4] / 400.0).ceil() as i32, (p[5] / 400.0).ceil() as i32);
        for j in -nv..nv + 1 {
            for i in -nu..nu + 1 {
                let (u, v) = (p[4] * (i as f64) / (nu as f64), p[5] * (j as f64) / (nv as f64));
                let (x, y) = (p[0] + p[2] * u - p[3] * v, p[1] + p[3] * u + p[2] * v);
                if self.water.lake_at(x, y) != SHUT || self.water.edge(x, y) < LOT_OFF_RIVER {
                    return false;
                }
                for f in self.fields.iter() {
                    if f.footprint_distance(x, y) < 1500.0 + room {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn refused(&self, g: &Goal) -> bool {
        self.shut.iter().any(|s| hyp(s[0] - g.x, s[1] - g.y) < 1500.0)
    }

    // The most and the least the ground stands over `z` in a rectangle.
    fn lie(&self, p: &[f64; 9], z: f64, ground: &dyn Fn(f64, f64) -> f64) -> (f64, f64) {
        let mut out = (1.0e9f64, -1.0e9f64);
        for j in 0..7 {
            for i in 0..7 {
                let (u, v) = (p[4] * ((i as f64) / 3.0 - 1.0), p[5] * ((j as f64) / 3.0 - 1.0));
                let h = ground(p[0] + p[2] * u - p[3] * v, p[1] + p[3] * u + p[2] * v) - z;
                out = (out.0.min(h), out.1.max(h));
            }
        }
        out
    }

    // A hill near the start with room for the tower: the highest of the level ones, seen from the first town.
    fn tower(&self) -> Option<Tower> {
        let step = 1500.0;
        let mut hills: Vec<[f64; 3]> = Vec::new();
        // within 4 km of the start over 100 m up; else farther out, or lower
        for (reach, least) in [(133_000.0f64, 3334.0f64), (260_000.0, 3334.0), (260_000.0, 2000.0)] {
            let n = (reach / step) as i32;
            for j in -n..n + 1 {
                for i in -n..n + 1 {
                    let (x, y) = ((i as f64) * step, (j as f64) * step);
                    let r = hyp(x, y);
                    if r > reach || r < 45_000.0 || main_dist(self.seed.sh, self.seed.island, x, y) < 9000.0 {
                        continue;
                    }
                    let z = land(self.seed, x, y);
                    if z > least && crate::relief::height(self.seed, x, y) <= 0.0 {
                        hills.push([z, x, y]);
                    }
                }
            }
            hills.sort_by(|a, b| b[0].partial_cmp(&a[0]).unwrap());
            for h in hills.iter() {
                let (z, x, y) = (h[0], h[1], h[2]);
                if self.fields.iter().any(|f| f.footprint_distance(x, y) < 40_000.0 || f.headroom(x, y) < 1.0e6) || crate::relief::range_near(self.seed, x, y, 3000.0) {
                    continue;
                }
                // its gate looks at the first town, or as near to that as there is room
                for k in 0..12 {
                    let turn = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0, 5.0, -5.0, 6.0][k] * 0.5235987755982988;
                    let r = hyp(x, y);
                    let (vx, vy) = (-x / r, -y / r);
                    let (c, s) = (cos64(turn), sin64(turn));
                    let at = Spot { x: x, y: y, z: z, ux: vx * c - vy * s, uy: vx * s + vy * c };
                    let t = Tower { at: at };
                    let pad = t.pad();
                    let (low, high) = self.lie(&pad, z, &|x, y| land(self.seed, x, y));
                    if low < -200.0 || high > 120.0 || self.refused(&t.goal()) || !self.clear(&pad, 700.0) {
                        continue;
                    }
                    return Some(t);
                }
            }
            hills.clear();
        }
        None
    }

    // The way up to the statue: the one of 72 on which the ground climbs most evenly, clear of all else.
    fn park(&self, s: &Site) -> Option<Park> {
        let mut best: Option<(f64, Park)> = None;
        for k in 0..72 {
            let turn = (k as f64) * 0.08726646259971647;
            let at = Spot { x: s.x, y: s.y, z: s.z + MOUND, ux: cos64(turn), uy: sin64(turn) };
            let mut t = [Terrace { a0: 0.0, a1: 0.0, z: 0.0 }; 5];
            let mut a = PARK_FROM;
            let (mut z, mut off) = (at.z, 0.0f64);
            for q in 0..5 {
                let (a0, a1) = (a + PARK_BANK, a + PARK_BANK + PARK_LONG[q]);
                let mut sum = 0.0;
                for i in 0..9 {
                    let (x, y) = at.at(a0 + (a1 - a0) * ((i / 3) as f64) * 0.5, PARK_HALF * 0.7 * ((i % 3) as f64 - 1.0));
                    sum += land(self.seed, x, y);
                }
                // as the ground lies, but down all the way
                let low = z - PARK_STEP;
                z = (sum / 9.0).max(low).min(z - if q == 0 { 120.0 } else { 0.0 });
                let (under, over) = self.lie(&at.pad(a0, a1, -PARK_HALF, PARK_HALF, z, 1.0), z, &|x, y| land(self.seed, x, y));
                off = off.max(-under).max(over);
                t[q] = Terrace { a0: a0, a1: a1, z: z };
                a = a1;
            }
            let gate = at.at(a + 300.0, 0.0);
            let bump = (land(self.seed, gate.0, gate.1) - z).abs();
            if off > 420.0 || bump > 130.0 || main_dist(self.seed.sh, self.seed.island, gate.0, gate.1) < 4000.0 {
                continue;
            }
            let score = (at.z - z) - 1.5 * off - bump;
            if let Some(b) = &best {
                if score <= b.0 {
                    continue;
                }
            }
            let all = at.pad(PARK_FROM + 700.0, a + 200.0, -PARK_HALF, PARK_HALF, z, 1.0);
            if !self.clear_but(&all, s) {
                continue;
            }
            best = Some((score, Park { at: at, terraces: t }));
        }
        best.map(|b| b.1)
    }

    // `clear` for a place that belongs to the site `s`.
    fn clear_but(&self, p: &[f64; 9], s: &Site) -> bool {
        let mut rest: Vec<Site> = Vec::new();
        for o in self.sites.iter() {
            if !(o.kind == s.kind && o.x == s.x && o.y == s.y) {
                rest.push(*o);
            }
        }
        let look = Look { seed: self.seed, water: self.water, towns: self.towns, fields: self.fields, sites: &rest, roads: self.roads, taken: self.taken.clone(), shut: self.shut };
        look.clear(p, 250.0)
    }

    // A quay of this kind whose shore is about (x, y), if there is room: the water before it deep, the shore straight, the yard level.
    fn quay(&self, kind: u8, x: f64, y: f64) -> Option<Quay> {
        let (half, back, gate, inn, z, front) = if kind == PORT {
            (PORT_HALF, PORT_BACK, PORT_BACK, 950.0, 40.0, 900.0)
        } else if kind == FISHERS {
            (FISHERS_HALF, FISHERS_BACK, 2400.0, 1500.0, 34.0, 900.0)
        } else {
            (FERRY_HALF, FERRY_BACK, 2400.0, 1600.0, 38.0, 1300.0)
        };
        let decks: Vec<Deck> = if kind == PORT { PORT_DECKS.to_vec() } else if kind == FISHERS { FISHERS_DECKS.to_vec() } else { FERRY_DECKS.to_vec() };
        let shore = |x: f64, y: f64| coast_dist(self.seed, x, y);
        // the way out to sea, by the lie of the shore over the whole front
        let (mut gx, mut gy) = (0.0, 0.0);
        for k in 0..16 {
            let (c, s) = (cos64((k as f64) * 0.39269908169872414), sin64((k as f64) * 0.39269908169872414));
            let d = shore(x + c * half, y + s * half).max(-half).min(half);
            gx -= c * d;
            gy -= s * d;
        }
        let l = hyp(gx, gy);
        if l < half * 2.0 {
            return None; // a spit, or the head of a cove
        }
        let mut at = Spot { x: x, y: y, z: z, ux: gx / l, uy: gy / l };
        // a = 0 is where the shore lies on the average
        let mut sum = 0.0;
        for k in 0..9 {
            let o = half * 0.75 * ((k as f64) / 4.0 - 1.0);
            let mut a = 3000.0;
            while a > -3000.0 {
                let p = at.at(a, o);
                if shore(p.0, p.1) >= 0.0 {
                    break;
                }
                a -= 100.0;
            }
            sum += a;
        }
        let p = at.at(sum / 9.0, 0.0);
        at.x = p.0;
        at.y = p.1;
        let q = Quay { kind: kind, at: at, half: half, back: back, gate: gate, inn: inn, decks: decks };
        if self.refused(&q.goal()) {
            return None;
        }
        // the front in the water all along, its foot on land; the sea before it open and deep
        for k in 0..13 {
            let o = half * 0.72 * ((k as f64) / 6.0 - 1.0);
            let e = at.at(front, o);
            if shore(e.0, e.1) > -350.0 {
                return None;
            }
            for a in [q.out() + 300.0, q.out() + 2500.0, q.out() + 6000.0] {
                let w = at.at(a, o);
                if shore(w.0, w.1) > -(q.out() * 0.55).min(2200.0) {
                    return None;
                }
            }
        }
        for d in q.decks.iter() {
            for k in 0..5 {
                let e = at.at(d.a1, d.o0 + (d.o1 - d.o0) * (k as f64) * 0.25);
                if shore(e.0, e.1) > -350.0 {
                    return None;
                }
            }
        }
        // the shore line stays as it is, but for where a quay's wall covers it
        for k in 0..17 {
            let o = (half + 200.0) * ((k as f64) / 8.0 - 1.0);
            let wall = q.decks.iter().any(|d| d.solid && d.a0 < -600.0 && d.o0 < o && d.o1 > o);
            let e = at.at(if wall { YARD_EDGE - 50.0 } else { YARD_EDGE + YARD_BANK }, o);
            if shore(e.0, e.1) < 0.0 {
                return None;
            }
        }
        // the yard, and room for a road before its gate
        let yard = q.yard();
        let way = at.at(-gate - 600.0, 0.0);
        if shore(way.0, way.1) < 2200.0 {
            return None;
        }
        for k in 0..9 {
            let o = half * ((k as f64) / 4.0 - 1.0);
            for a in [-back * 0.6, -back - 500.0] {
                let e = at.at(a, o);
                if shore(e.0, e.1) < 0.3 * -a || cliff_share(self.seed, e.0, e.1) > 0.0 {
                    return None;
                }
            }
        }
        let isle = main_dist(self.seed.sh, self.seed.island, at.at(-back, 0.0).0, at.at(-back, 0.0).1) <= 0.0;
        let ground = |x: f64, y: f64| if isle { altitude_at(self.seed, x, y, coast_dist(self.seed, x, y).max(0.0)) } else { land(self.seed, x, y).max(0.0) };
        let (low, high) = self.lie(&yard, z, &ground);
        let g = at.at(-back - 300.0, 0.0);
        if low < -260.0 || high > 230.0 || (ground(g.0, g.1) - z).abs() > 170.0 {
            return None;
        }
        if !self.clear(&yard, 200.0) {
            return None;
        }
        Some(q)
    }

    // The shore of the main island every so often, from cliffs and the other places away: the points a quay may be tried at.
    fn shores(&self) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for k in 0..900 {
            let turn = (k as f64) * 0.006981317007977318;
            let (ux, uy) = (cos64(turn), sin64(turn));
            let r = shore_on_ray(self.seed, ux, uy);
            let (x, y) = (ux * r, uy * r);
            if r > 0.0 && cliff_share(self.seed, x, y) <= 0.0 {
                out.push([x, y]);
            }
        }
        out
    }

    // The quay nearest to the last streets of a hamlet (`small`), or of a village or town.
    fn by_town(&self, kind: u8, shores: &Vec<[f64; 2]>, small: bool) -> Option<Quay> {
        let mut near: Vec<(f64, usize)> = Vec::new();
        for i in 0..shores.len() {
            let mut best = 1.0e9f64;
            for t in self.towns.iter() {
                if (t.class == HAMLET) == small {
                    best = best.min(hyp((t.cx as f64) * OMT_F - shores[i][0], (t.cy as f64) * OMT_F - shores[i][1]) - organic_radius(t));
                }
            }
            near.push((best, i));
        }
        near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
        for k in 0..near.len() {
            let p = shores[near[k].1];
            if let Some(q) = self.quay(kind, p[0], p[1]) {
                return Some(q);
            }
        }
        None
    }

    // Is there open water all the way?
    fn sails(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        let n = (hyp(b.0 - a.0, b.1 - a.1) / 600.0).ceil().max(1.0) as i32;
        for k in 0..n + 1 {
            let t = (k as f64) / (n as f64);
            if coast_dist(self.seed, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t) > -600.0 {
                return false;
            }
        }
        true
    }

    // The ferry's landings: the shortest way over to the large islet that every island has.
    fn ferry(&self, shores: &Vec<[f64; 2]>) -> Option<(Quay, Quay)> {
        let mut isles: Vec<Islet> = Vec::new();
        for i in 0..ISLETS {
            let e = islet(self.seed.sh, self.seed.island, i);
            if e.kind == ISLET_AIR {
                isles.push(e);
            }
        }
        let mut best: Option<(f64, Quay, Quay)> = None;
        for e in isles.iter() {
            let mut over: Vec<[f64; 2]> = Vec::new();
            for k in 0..180 {
                let turn = (k as f64) * 0.03490658503988659;
                let (ux, uy) = (cos64(turn), sin64(turn));
                let mut r = e.r + 14000.0;
                while r > 0.0 && coast_dist(self.seed, e.x + ux * r, e.y + uy * r) < 0.0 {
                    r -= 100.0;
                }
                over.push([e.x + ux * r, e.y + uy * r]);
            }
            let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
            for i in 0..shores.len() {
                if hyp(shores[i][0] - e.x, shores[i][1] - e.y) > 400_000.0 {
                    continue;
                }
                for j in 0..over.len() {
                    let d = hyp(shores[i][0] - over[j][0], shores[i][1] - over[j][1]);
                    if d < 260_000.0 {
                        pairs.push((d, i, j));
                    }
                }
            }
            pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let mut here: Vec<Option<Option<Quay>>> = vec![None; shores.len()];
            let mut there: Vec<Option<Option<Quay>>> = vec![None; over.len()];
            for p in pairs.iter() {
                if let Some(b) = &best {
                    if p.0 >= b.0 {
                        break;
                    }
                }
                if here[p.1].is_none() {
                    here[p.1] = Some(self.quay(FERRY, shores[p.1][0], shores[p.1][1]));
                }
                let a = match &here[p.1] {
                    Some(Some(a)) => a.clone(),
                    _ => continue,
                };
                if there[p.2].is_none() {
                    there[p.2] = Some(self.quay(FERRY_ISLE, over[p.2][0], over[p.2][1]));
                }
                let b = match &there[p.2] {
                    Some(Some(b)) => b.clone(),
                    _ => continue,
                };
                if self.sails(a.at.at(a.out() + 1500.0, 0.0), b.at.at(b.out() + 1500.0, 0.0)) {
                    best = Some((p.0, a, b));
                    break;
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }
}

// The park, when the roads between the towns lie: `roads` are the cells they go through.
pub fn choose_park(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, roads: &Vec<[f64; 2]>) -> Option<Park> {
    let none = Vec::new();
    let look = Look { seed: seed, water: water, towns: towns, fields: fields, sites: sites, roads: roads, taken: Vec::new(), shut: &none };
    for s in sites.iter() {
        if s.kind == MEMORIAL {
            return look.park(s);
        }
    }
    None
}

// All the others, when every road lies that was there without them.
pub fn choose(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, roads: &Vec<[f64; 2]>, park: &Option<Park>, shut: &Vec<[f64; 2]>) -> Places {
    let mut out = Places::none();
    let mut look = Look { seed: seed, water: water, towns: towns, fields: fields, sites: sites, roads: roads, taken: Vec::new(), shut: shut };
    if let Some(p) = park {
        look.taken.extend(p.pads().iter());
        out.park = Some(p.clone());
    }
    let shores = look.shores();
    // by the village or town that has room for it nearest its last streets
    if let Some(q) = look.by_town(PORT, &shores, false) {
        look.taken.push(q.yard());
        out.quays.push(q);
    }
    if let Some((a, b)) = look.ferry(&shores) {
        look.taken.push(a.yard());
        look.taken.push(b.yard());
        out.crossing = hyp(a.at.x - b.at.x, a.at.y - b.at.y);
        out.quays.push(a);
        out.quays.push(b);
    }
    if let Some(q) = look.by_town(FISHERS, &shores, true) {
        look.taken.push(q.yard());
        out.quays.push(q);
    }
    out.tower = look.tower();
    out
}
