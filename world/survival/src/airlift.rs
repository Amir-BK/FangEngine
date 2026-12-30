// airlift - the rules of Airlift (docs/design/airlift.md): what the tank holds and what drinks from it, what a colony has and how fast it goes, which jobs are offered, and what a
// crate stands. Pure: it knows places as metres on a plan and nothing of the world. The run in the world is worldlib's airlift.rs.

use fang::rng::Rng;

// ---- fuel, in tanks

pub const LASTS: f64 = 600.0; // seconds one tank lasts in level flight without a load: some 23 km
const CRUISE: f64 = 38.0; // metres a second: what the helicopter keeps up without sinking
pub const FILLS: f64 = 18.0; // seconds to fill an empty one
pub const LOW: f64 = 0.2; // the screen warns

// How much goes in `dt` seconds with this much of the engine's power asked for (0 to 1) and so many kilograms on the hook.
pub fn burns(dt: f64, power: f64, load: f64) -> f64 {
    dt / LASTS * (0.6 + 0.8 * power.max(0.0).min(1.0)) * (1.0 + load / 900.0)
}

// How far one gets with it, metres, at a cruise with that load.
pub fn reach(fuel: f64, load: f64) -> f64 {
    fuel * LASTS / (1.0 + load / 900.0) * CRUISE
}

// ---- goods

pub const FOOD: usize = 0;
pub const MEDICINE: usize = 1;
pub const FUEL: usize = 2;
pub const PARTS: usize = 3;
pub const GOODS: usize = 4;
pub const NAMES: [&str; GOODS] = ["food", "medicine", "fuel", "tools"];
pub const WEIGHS: [f64; GOODS] = [350.0, 150.0, 450.0, 400.0]; // kilograms, with the crate
const WORTH: [f64; GOODS] = [0.45, 0.4, 0.3, 0.4]; // of a colony's stores
const TANKS: f64 = 1.5; // in a crate of fuel, for the colony's own tank
pub const BREAKS: f64 = 7.0; // metres a second at which a crate comes apart
pub const HELD_BY: usize = 5; // so many of the dead round a crate hold it

// ---- colonies

const DRAIN: f64 = 1.0 / 3000.0; // of the stores in a second, at the beginning,
const HARDER: f64 = 1200.0; // and as much more after each so many seconds
const KEEPS: f64 = 3.0; // tanks a colony has room for
pub const WALLS_LAST: f64 = 480.0; // seconds under a full siege: time to come from the other end of the island
pub const PRESSED: usize = 60; // so many at the walls are a full siege,
pub const QUIET: usize = 12; // and so few none
pub const QUIET_FOR: f64 = 8.0; // seconds of that and it is over

#[derive(Clone)]
pub struct Colony {
    pub name: String,
    pub at: [f64; 2], // metres
    pub home: bool,   // its fuel does not run out
    pub walled: bool,
    pub stores: f64, // 0 to 1; at 0 it is lost
    pub fuel: f64,   // tanks
    pub walls: f64,  // 1 whole, 0 down: lost
    pub siege: bool,
    pub lost: bool,
}

impl Colony {
    pub fn new(name: String, at: [f64; 2], home: bool, walled: bool, dice: &mut Rng) -> Colony {
        Colony { name: name, at: at, home: home, walled: walled, stores: if home { 1.0 } else { 0.4 + 0.45 * dice.next_f32() as f64 }, fuel: 0.6 + 1.2 * dice.next_f32() as f64, walls: 1.0, siege: false, lost: false }
    }

    // A second or less of the run at time `t`; `pressing`: how many of the dead are at the walls. True: it is lost with this step.
    pub fn step(&mut self, dt: f64, t: f64, pressing: usize) -> bool {
        if self.lost || self.home {
            return false;
        }
        self.stores = (self.stores - DRAIN * (1.0 + t / HARDER) * dt).max(0.0);
        if self.siege {
            self.walls = (self.walls - dt / WALLS_LAST * (pressing as f64 / PRESSED as f64).min(1.0)).max(0.0);
        }
        self.lost = self.stores <= 0.0 || self.walls <= 0.0;
        self.lost
    }

    pub fn takes(&mut self, goods: usize) {
        self.stores = (self.stores + WORTH[goods]).min(1.0);
        if goods == FUEL {
            self.fuel = (self.fuel + TANKS).min(KEEPS);
        }
    }

    // Fills a tank that holds `have`, for `dt` seconds: what flows.
    pub fn pours(&mut self, have: f64, dt: f64) -> f64 {
        let n = (dt / FILLS).min(1.0 - have).max(0.0);
        if self.home {
            return n;
        }
        let n = n.min(self.fuel);
        self.fuel -= n;
        n
    }
}

// ---- jobs

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Deliver, // the crate stands here, and is wanted there
    Fetch,   // it lies in a town, and is wanted here
    Relieve, // the dead are at that colony's walls
}

#[derive(Clone, Copy, PartialEq)]
pub struct Job {
    pub kind: Kind,
    pub goods: usize,
    pub from: usize, // the colony that asks,
    pub to: usize,   // and the one the crate is for, or that is besieged
    pub town: usize, // Fetch: which of the towns
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

// How many kilometres the job is, there and (for one that ends here) back.
pub fn long(job: &Job, all: &[Colony], towns: &[[f64; 2]]) -> f64 {
    let here = all[job.from].at;
    match job.kind {
        Kind::Fetch => 2.0 * apart(here, towns[job.town]),
        _ => apart(here, all[job.to].at),
    }
}

const SPARE: f64 = 0.56; // no job needs more of a full tank than this on the way with the crate: hooking it, climbing and setting it down take a good tenth more

// Up to three jobs of colony `here`, no two alike: who is worst off is asked for first, and one job of each kind if there is one.
pub fn offers(here: usize, all: &[Colony], towns: &[[f64; 2]], dice: &mut Rng) -> Vec<Job> {
    let mut out: Vec<Job> = Vec::new();
    let at = all[here].at;
    // a siege is told everywhere
    let mut near = 1.0e12;
    let mut besieged = None;
    for (i, c) in all.iter().enumerate() {
        if c.siege && !c.lost && apart(at, c.at) < near {
            near = apart(at, c.at);
            besieged = Some(i);
        }
    }
    if let Some(i) = besieged {
        out.push(Job { kind: Kind::Relieve, goods: FOOD, from: here, to: i, town: 0 });
    }
    // what the others lack
    let mut poor: Vec<(f64, usize)> = Vec::new();
    for (i, c) in all.iter().enumerate() {
        let d = apart(at, c.at);
        if i != here && !c.lost && !c.home && d < SPARE * reach(1.0, WEIGHS[FUEL]) {
            poor.push((c.stores + 0.06 * d / 1000.0 + 0.15 * dice.next_f32() as f64, i));
        }
    }
    poor.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, i) in poor.iter().take(2) {
        let goods = if all[*i].fuel < 0.6 { FUEL } else { [FOOD, MEDICINE, PARTS][dice.next_u32() as usize % 3] };
        out.push(Job { kind: Kind::Deliver, goods: goods, from: here, to: *i, town: 0 });
    }
    // and something from a town, for this one itself
    let mut near: Vec<(f64, usize)> = Vec::new();
    for (i, t) in towns.iter().enumerate() {
        let d = apart(at, *t);
        if d < 0.25 * reach(1.0, WEIGHS[PARTS]) {
            near.push((d, i));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(4);
    if !near.is_empty() {
        let town = near[dice.next_u32() as usize % near.len()].1;
        let job = Job { kind: Kind::Fetch, goods: [FOOD, MEDICINE, PARTS][dice.next_u32() as usize % 3], from: here, to: here, town: town };
        if out.len() >= 3 {
            out.truncate(2);
        }
        out.push(job);
    }
    out
}

// ---- the run

pub const SPARES: u32 = 2; // helicopters beside the first
pub const SIRENS: u32 = 2; // with each,
pub const SIRENS_MOST: u32 = 4;
pub const SIREN_LASTS: f64 = 60.0;
pub const SIEGE_EVERY: [f64; 2] = [240.0, 420.0]; // seconds between two sieges

// Is it over? With half of the colonies (home does not count) lost.
pub fn fallen(all: &[Colony]) -> bool {
    let others = all.iter().filter(|c| !c.home).count();
    let lost = all.iter().filter(|c| c.lost).count();
    others > 0 && lost * 2 >= others
}
