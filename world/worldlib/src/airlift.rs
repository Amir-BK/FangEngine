// airlift - a run of Airlift (docs/design/airlift.md): one flies supplies between walled colonies, with little fuel, and the dead are only seen from above. The rules and the
// numbers are survival's airlift.rs, the line and the crate hook.rs, the dead swarm.rs; here is where the colonies are in this world, and what happens in a frame:
// airlift_keys (in Game::update, before all else) keeps what one presses and lets only flying through; airlift_step (in Game::update_horde, after the helicopter has flown) does the rest.

use fang::host::{Input, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_C, KEY_COMMA, KEY_F, KEY_FIRE, KEY_G, KEY_I, KEY_O, KEY_PERIOD, KEY_R, KEY_T, KEY_TAB, KEY_Z};
use fang::rng::Rng;
use flightlib::helicopter::MASS;
use survival::airlift::{self as rules, Colony, Job, Kind};
use survival::breaking;
use survival::mode;
use worldgen::isleroads::towns_of;
use worldgen::outposts::{BASE, LAB, PRISON};
use worldgen::townname::town_name;

use crate::airpilot::Pilot;
use crate::digest::Mix;
use crate::flight::{spot, GU};
use crate::game::Game;
use crate::hook::{Crate, Hook};
use crate::obstacle::Obstacle;
use crate::survive::EventKind;
use crate::swarm::{Home, Noise, Swarm, Wall};
use crate::world::World;

const HELD_BACK: u64 = KEY_1 | KEY_2 | KEY_3 | KEY_4 | KEY_5 | KEY_6 | KEY_7 | KEY_8 | KEY_9 | KEY_C | KEY_COMMA | KEY_F | KEY_FIRE | KEY_G | KEY_I | KEY_O | KEY_PERIOD | KEY_R | KEY_T | KEY_TAB | KEY_Z;
const COLONIES: usize = 8;
const APART: [f64; 2] = [1600.0, 700.0]; // metres between two of them; the second where the island is small
const SETTLES: i32 = 2; // chunks round a place that are there before it is looked over
const PAD: f64 = 7.0; // metres that are clear round a helicopter
const DOCK: f64 = 2.2; // and round a crate
const HERE: f64 = 45.0; // metres from the pad: one is at the colony
const LOW: f64 = 25.0; // metres over the ground, and
const SLOW: f64 = 15.0; // km/h: who hovers so is spoken to as if landed
const WALL_IN: f64 = 110.0; // game units: a site's wall stands so far inside its edge (outposts.rs)
const LINE_AT: f64 = 1.2; // metres under the middle of the helicopter
const FELT: f64 = 0.55; // of the crate's pull is felt by the helicopter: with all of it there is hardly any lift left to fly with
const DRY_FOR: f64 = 6.0; // seconds that it stands without fuel before the next helicopter flies
const HEARD: f64 = 420.0; // metres: the rotor, low down,
const HEARD_UP: f64 = 250.0; // and not at all from this height on
const LURE_HEARD: f64 = 700.0;
const LURE_EVERY: f64 = 2.35; // seconds from wail to wail
const WRECK_FOR: f64 = 5.0; // seconds one looks at it
const DOORS: f64 = 5.0; // metres: so near they pull at the doors,
const MANY: usize = 10; // when there are so many
const DOORS_HOLD: f64 = 8.0; // seconds
const SEES_WALLS: f64 = 450.0; // metres: nearer than this the swarm itself says how many are at a wall
const SIEGE: u32 = 300; // how many come
const TOLD: f64 = 6.0;
const DAY: f64 = 80.0; // minutes: a run is by daylight

// A place that is looked over when the world is there (`known`): game units.
#[derive(Clone, Copy)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32, // the helicopter's heading on it, radians
    pub known: bool,
}

pub struct Town {
    pub name: String,
    pub at: [f64; 2], // metres
    pub street: Place, // where a crate lies in it
}

#[derive(Clone, Copy)]
pub struct Lure {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vz: f64,
    pub left: f64,
    next: f64,
}

pub struct Airlift {
    pub colonies: Vec<Colony>,
    pub pads: Vec<Place>,
    pub docks: Vec<Place>, // where a colony puts a crate down
    pub halves: Vec<f64>,  // of a colony's wall, game units; 0 without one
    pub towns: Vec<Town>,
    towns_at: Vec<[f64; 2]>,
    pub t: f64,
    pub fuel: f64,
    pub spares: u32,
    pub sirens: u32,
    pub offers: Vec<Job>,
    pub asked: usize, // whose they are
    pub job: Option<Job>,
    pub load: Option<Crate>,
    loose: bool, // the crate has been put where it stands in the world
    dropped: bool, // and has been let go, and does not lie yet
    pub hook: Hook,
    pub lures: Vec<Lure>,
    pub here: Option<usize>,
    pub landed: bool,
    pub last: usize, // the colony one was at last: a new helicopter stands there
    pub done: u32,
    pub said: String,
    pub said_for: f64,
    pub bad: bool, // and it is bad news
    pub doors: f64, // seconds that they have been at the doors
    dry: f64,       // and that it has stood somewhere with an empty tank
    pub over: bool,
    pub best: u32,
    pub speed: f64, // km/h
    pub pilot: Option<Pilot>, // he plays instead of whoever sits there
    runs: u32,
    pub siege: Option<(usize, usize, f64, bool)>, // the colony, its home in the swarm, and for how long it has been quiet
    siege_in: f64,
    wreck: f64,
    pressed: u64,
    held: u64,
    dt: f64,
    dice: Rng,
    scratch: Vec<Obstacle>,
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

impl Airlift {
    fn say(&mut self, bad: bool, text: String) {
        self.said = text;
        self.said_for = TOLD;
        self.bad = bad;
    }

    // Where the job wants one next, game units, and what that is: the crate, the colony, or the walls.
    pub fn goal(&self) -> Option<(Place, Goal)> {
        let j = self.job?;
        if j.kind == Kind::Relieve {
            return Some((self.pads[j.to], Goal::Siege(j.to)));
        }
        match &self.load {
            Some(c) if c.hung => Some((self.pads[j.to], Goal::Colony(j.to))),
            Some(c) if self.loose => Some((Place { x: c.at[0] * GU, y: c.at[1] * GU, z: c.at[2] * GU, yaw: 0.0, known: true }, Goal::Crate)),
            _ => Some((if j.kind == Kind::Fetch { self.towns[j.town].street } else { self.docks[j.from] }, Goal::Crate)),
        }
    }

    pub fn weight(&self) -> f64 {
        self.load.as_ref().map_or(0.0, |c| if c.hung { c.kg } else { 0.0 })
    }

    pub fn long(&self, j: &Job) -> f64 {
        rules::long(j, &self.colonies, &self.towns_at)
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.long(self.t);
        m.long(self.fuel);
        m.int(self.done as i64);
        for c in self.colonies.iter() {
            m.long(c.stores);
            m.long(c.walls);
        }
        for k in 0..3 {
            m.long(self.hook.at[k]);
        }
        if let Some(c) = &self.load {
            m.long(c.at[0]);
            m.long(c.at[1]);
            m.long(c.at[2]);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Goal {
    Crate,
    Colony(usize),
    Siege(usize),
}

// Is it level and empty for `r` metres round there? Its height then.
fn clear(world: &World, x: f64, y: f64, r: f64, near: &mut Vec<Obstacle>) -> Option<f64> {
    let r = r * GU;
    let z = world.footing(x, y);
    if z <= world.water(x, y) {
        return None;
    }
    for (dx, dy) in [(0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)] {
        if (world.footing(x + dx * r, y + dy * r) - z).abs() > 0.12 * r {
            return None;
        }
    }
    world.obstacles_near(x, y, r, near);
    for o in near.iter() {
        let (mut px, mut py) = (x, y);
        if o.push_out(&mut px, &mut py, r) {
            return None;
        }
    }
    Some(z)
}

// The nearest such place to (x, y), no farther than `far` metres and (with `within`) inside a square.
fn looked_over(world: &World, at: Place, r: f64, far: f64, within: Option<(f64, f64, f64)>, near: &mut Vec<Obstacle>) -> Option<Place> {
    let step = 1.5 * GU;
    for ring in 0..(far / 1.5) as i32 + 1 {
        for j in -ring..ring + 1 {
            for i in -ring..ring + 1 {
                if i.abs() != ring && j.abs() != ring {
                    continue;
                }
                let (x, y) = (at.x + i as f64 * step, at.y + j as f64 * step);
                if within.map_or(false, |w| (x - w.0).abs() > w.2 - r * GU || (y - w.1).abs() > w.2 - r * GU) {
                    continue;
                }
                if let Some(z) = clear(world, x, y, r, near) {
                    return Some(Place { x: x, y: y, z: z, yaw: at.yaw, known: true });
                }
            }
        }
    }
    None
}

fn there(world: &World, x: f64, y: f64) -> bool {
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for j in -1..2 {
        for i in -1..2 {
            if !world.has(cx + i, cy + j) {
                return false;
            }
        }
    }
    true
}

impl Game {
    // Airlift from the beginning, in this world: call it last, as enable_survival, which it does itself. False without an aircraft or enough places.
    pub fn enable_airlift(&mut self) -> bool {
        if self.flight.is_none() {
            return false;
        }
        self.mode = mode::AIRLIFT;
        self.npcs_on = false;
        self.newcomers = false;
        self.onslaught.stop();
        self.enable_survival();
        self.start_airlift()
    }

    // The places for a run: colonies, their pads and docks, and the towns.
    fn airlift_places(&mut self, dice: &mut Rng) -> Option<Airlift> {
        // (a run may begin before the first chunk is asked for, and it is the island's roads that say where everything is)
        let seed = self.world.seed;
        self.world.cache.ready_isle(&seed);
        let start = self.start_place();
        let home = self.world.airfield_near(start.0, start.1)?;
        let island = seed.island as f64 / GU;
        let metres = |x: f64, y: f64| [x / GU, y / GU];
        let mut towns: Vec<(String, [f64; 2], f64, i32, (i32, i32))> = Vec::new();
        for t in towns_of(&seed) {
            let at = metres(t.cx as f64 * 960.0, t.cy as f64 * 960.0);
            towns.push((town_name(&seed, t.tx, t.ty).to_english(), at, t.r as f64 / GU, t.size, (t.tx, t.ty)));
        }
        // whatever could be one: its middle, the half of its wall, its pad and the way to the crate
        struct May {
            at: [f64; 2],
            what: &'static str,
            half: f64,
            pad: Place,
            dock: Place,
        }
        let mut may: Vec<May> = Vec::new();
        let rough = |x: f64, y: f64, yaw: f32| Place { x: x, y: y, z: 0.0, yaw: yaw, known: false };
        if let Some(r) = self.world.cache.laid(&seed) {
            for f in r.fields.iter().filter(|f| f.ok) {
                let p = spot(f, true);
                let d = f.park_dir();
                let yaw = fang::math::atan2(d.0 as f32, -(d.1 as f32));
                let own = f.cx == home.cx && f.cy == home.cy;
                let m = May { at: metres(p.0, p.1), what: "airfield", half: 0.0, pad: rough(p.0, p.1, yaw), dock: rough(p.0 - d.1 * 16.0 * GU, p.1 + d.0 * 16.0 * GU, 0.0) };
                if own {
                    may.insert(0, m);
                } else {
                    may.push(m);
                }
            }
            for s in r.sites.iter() {
                let s = s.2;
                // (the open part of its yard: a base's firing range, a prison's exercise yard, the ground south of a laboratory)
                let (what, px, py, dx, dy) = match s.kind {
                    BASE => ("base", 440.0, 220.0, 860.0, 220.0),
                    LAB => ("laboratory", 0.0, 330.0, 330.0, 330.0),
                    PRISON => ("prison", 440.0, 300.0, 440.0, 640.0),
                    _ => continue,
                };
                may.push(May { at: metres(s.x, s.y), what: what, half: s.half - WALL_IN, pad: rough(s.x + px, s.y + py, 0.0), dock: rough(s.x + dx, s.y + dy, 0.0) });
            }
        }
        if may.is_empty() || may[0].what != "airfield" {
            return None;
        }
        // Home, then again and again the nearest to any of those there are that keeps its distance; the last is an airfield across the water, if there is one.
        let mut picked: Vec<usize> = vec![0];
        for keep in APART {
            while picked.len() < COLONIES - 1 {
                let mut best = (1.0e12, 0);
                for (i, m) in may.iter().enumerate() {
                    let d = picked.iter().map(|p| apart(may[*p].at, m.at)).fold(1.0e12, f64::min);
                    if d >= keep && d < best.0 && m.at[0].hypot(m.at[1]) < island {
                        best = (d, i);
                    }
                }
                if best.0 > 9000.0 {
                    break;
                }
                picked.push(best.1);
            }
            if picked.len() >= 5 {
                break;
            }
        }
        let mut over = (1.0e12, 0);
        for (i, m) in may.iter().enumerate() {
            let d = picked.iter().map(|p| apart(may[*p].at, m.at)).fold(1.0e12, f64::min);
            if m.what == "airfield" && m.at[0].hypot(m.at[1]) >= island && d < over.0 {
                over = (d, i);
            }
        }
        if over.0 < 9000.0 {
            picked.push(over.1);
        }
        if picked.len() < 3 {
            return None;
        }
        // each is called after the nearest town that has given none its name yet
        let mut used: Vec<usize> = Vec::new();
        let (mut colonies, mut pads, mut docks, mut halves) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (n, i) in picked.iter().enumerate() {
            let m = &may[*i];
            let mut best = (1.0e12, 0);
            for (k, t) in towns.iter().enumerate() {
                let d = apart(m.at, t.1);
                if d < best.0 && !used.iter().any(|u| towns[*u].0 == t.0) {
                    best = (d, k);
                }
            }
            used.push(best.1);
            let name = format!("{} {}", towns[best.1].0, m.what);
            colonies.push(Colony::new(name, m.at, n == 0, m.half > 0.0, dice));
            pads.push(m.pad);
            docks.push(m.dock);
            halves.push(m.half);
        }
        // the towns near any of them; a crate lies on the widest street near the middle
        let mut out: Vec<Town> = Vec::new();
        let mut homes: Vec<Home> = Vec::new();
        for t in towns.iter() {
            let d = colonies.iter().map(|c| apart(c.at, t.1)).fold(1.0e12, f64::min);
            if d > 5000.0 || d < 250.0 {
                continue;
            }
            let plan = worldgen::roads::town_at(&seed, (t.4).0, (t.4).1);
            let i = self.world.cache.org.slot(&seed, &mut self.world.cache.lakes, &plan);
            let mut best = (-1.0e12, t.1[0] * GU, t.1[1] * GU);
            for p in self.world.cache.org.slots[i].pieces.iter() {
                let (x, y) = (0.5 * (p.x1 + p.x2), 0.5 * (p.y1 + p.y2));
                let good = 4.0 * p.hw - apart([x / GU, y / GU], t.1) * 2.0;
                if good > best.0 {
                    best = (good, x, y);
                }
            }
            // one town in three swarms
            let many = (80 + 90 * t.3.max(1) as u32) * if dice.next_u32() % 3 == 0 { 8 } else { 1 };
            homes.push(Home { x: t.1[0] * GU, y: t.1[1] * GU, r: t.2.max(60.0).min(260.0) * GU, many: many.min(8000) });
            out.push(Town { name: t.0.clone(), at: t.1, street: rough(best.1, best.2, 0.0) });
        }
        let walls = (0..colonies.len()).filter(|i| halves[*i] > 0.0).map(|i| Wall { x: colonies[i].at[0] * GU, y: colonies[i].at[1] * GU, half: halves[i] }).collect();
        self.swarm = Some(Swarm::new(dice.next_u32(), homes, walls));
        Some(Airlift {
            towns_at: out.iter().map(|t| t.at).collect(),
            colonies: colonies,
            pads: pads,
            docks: docks,
            halves: halves,
            towns: out,
            t: 0.0,
            fuel: 1.0,
            spares: rules::SPARES,
            sirens: rules::SIRENS,
            offers: Vec::new(),
            asked: 0,
            job: None,
            load: None,
            loose: false,
            dropped: false,
            hook: Hook::new([0.0; 3]),
            lures: Vec::new(),
            here: None,
            landed: false,
            last: 0,
            done: 0,
            said: String::new(),
            said_for: 0.0,
            bad: false,
            doors: 0.0,
            dry: 0.0,
            over: false,
            best: 0,
            speed: 0.0,
            pilot: None,
            runs: 0,
            siege: None,
            siege_in: rules::SIEGE_EVERY[0],
            wreck: 0.0,
            pressed: 0,
            held: !0,
            dt: 0.0,
            dice: Rng::new(dice.next_u32() | 1),
            scratch: Vec::new(),
        })
    }

    // The next run.
    pub(crate) fn start_airlift(&mut self) -> bool {
        let (runs, best, auto) = self.airlift.as_ref().map_or((0, 0, false), |a| (a.runs, a.best, a.pilot.is_some()));
        let mut dice = Rng::new(self.world.seed.sh ^ runs.wrapping_mul(7919).wrapping_add(0xA1F7) | 1);
        self.swarm = None;
        self.noises.clear();
        let mut a = match self.airlift_places(&mut dice) {
            Some(a) => a,
            None => return false,
        };
        a.runs = runs.wrapping_add(1);
        a.best = best;
        a.pilot = if auto { Some(Pilot::new()) } else { None };
        self.airlift = Some(a);
        if let Some(af) = { let s = self.start_place(); self.world.airfield_near(s.0, s.1) } {
            if let Some(f) = self.flight.as_mut() {
                f.aboard = false;
            }
            self.arrive_at(af, true);
        }
        self.airlift_helicopter(0);
        if let Some(a) = self.airlift.as_mut() {
            a.say(false, String::from("Take a job. The colonies live from what you bring."));
        }
        true
    }

    // A new life in a new helicopter on that colony's pad, with a full tank.
    fn airlift_helicopter(&mut self, at: usize) {
        self.new_life();
        if let Some(s) = self.survival.as_mut() {
            s.foes.nobody = true;
            s.foes.list.clear();
            s.loot.started = true;
            s.director.on = false;
            s.clock.set_day_minutes(DAY);
        }
        let a = match self.airlift.as_mut() {
            Some(a) => a,
            None => return,
        };
        let p = a.pads[at];
        self.world.stream((p.x / 1000.0).floor() as i32, (p.y / 1000.0).floor() as i32, SETTLES, 0);
        a.settle(&self.world);
        let p = a.pads[at];
        if let Some(f) = self.flight.as_mut() {
            f.stand_at((p.x, p.y), p.yaw, (self.world.footing(p.x, p.y) / GU) as f32);
        }
        self.char_mode = true;
        self.ch.x = p.x;
        self.ch.y = p.y;
        self.ch.z = p.z;
        self.snap = true;
        a.fuel = 1.0;
        a.sirens = a.sirens.max(rules::SIRENS);
        a.hook = Hook::new([p.x / GU, p.y / GU, p.z / GU + 1.0]);
        a.wreck = 0.0;
        a.doors = 0.0;
        a.dry = 0.0;
        a.last = at;
        a.job = None;
        a.load = None;
        a.offers.clear();
    }

    // Enter: over the wreck at once to the next helicopter, or the next run.
    pub(crate) fn airlift_again(&mut self) {
        let (over, spare) = self.airlift.as_ref().map_or((true, 0), |a| (a.over, a.spares));
        if over || spare == 0 {
            let _ = self.start_airlift();
        } else {
            self.airlift_next();
        }
    }

    // The next helicopter, if there is one.
    fn airlift_next(&mut self) {
        let last = match self.airlift.as_mut() {
            Some(a) if a.spares > 0 => {
                a.spares -= 1;
                if a.colonies[a.last].lost { 0 } else { a.last }
            }
            Some(a) => {
                a.over = true;
                a.best = a.best.max(a.done);
                return;
            }
            None => return,
        };
        self.airlift_helicopter(last);
        if let Some(a) = self.airlift.as_mut() {
            let left = a.spares;
            a.say(true, format!("A new helicopter. {} left after it.", if left == 0 { String::from("None") } else { left.to_string() }));
        }
    }

    // The keys of this frame, first of all: what is done with the load is kept for airlift_step, and what means nothing here goes no further.
    pub(crate) fn airlift_keys(&mut self, input: &Input) -> Input {
        let a = match self.airlift.as_mut() {
            Some(a) => a,
            None => return *input,
        };
        a.dt = (input.dt as f64).max(0.0).min(0.1);
        let mut now = *input;
        if let (Some(mut p), Some(f)) = (a.pilot.take(), self.flight.as_ref()) {
            let held = match (&a.load, &self.swarm) {
                (Some(c), Some(w)) => w.count(c.at[0] * GU, c.at[1] * GU, 3.0 * GU),
                _ => 0,
            };
            now = Input::idle(input.dt);
            now.keys = p.plays(&mut self.world, a, f, held, a.dt) | input.keys & fang::host::KEY_RESTART;
            a.pilot = Some(p);
        }
        a.pressed = now.keys & !a.held;
        a.held = now.keys;
        now.keys &= !HELD_BACK;
        if a.over {
            now.keys &= fang::host::KEY_RESTART;
        }
        now.buttons = 0;
        if let Some(f) = self.flight.as_mut() {
            f.dry = a.fuel <= 0.0 || a.over;
            f.hangs = a.hook.out();
        }
        now
    }

    // After the helicopter has flown.
    pub(crate) fn airlift_step(&mut self) {
        let (a, f, s) = match (self.airlift.as_mut(), self.flight.as_mut(), self.survival.as_mut()) {
            (Some(a), Some(f), Some(s)) => (a, f, s),
            _ => return,
        };
        let world = &self.world;
        let dt = a.dt;
        if dt <= 0.0 {
            return;
        }
        a.said_for = (a.said_for - dt).max(0.0);
        self.noises.clear();
        if a.over {
            return;
        }
        // (nobody goes hungry up there)
        s.needs.food = 100.0;
        s.needs.water = 100.0;
        a.settle(world);
        let (x, y, z) = f.pos_game();
        let at = [x / GU, y / GU, z / GU];
        if f.plane.crashed() || s.dead {
            if a.wreck == 0.0 {
                a.job = None;
                a.load = None;
                a.offers.clear();
                a.here = None;
                a.landed = false;
                a.hook = Hook::new(at);
            }
            a.wreck += dt;
            if a.wreck > WRECK_FOR {
                self.airlift_next();
            }
            return;
        }
        let rd = f.plane.readouts();
        let high = rd.altitude_agl as f64;
        let vel = [f.plane.vel.x as f64, f.plane.vel.z as f64, f.plane.vel.y as f64];
        a.speed = rd.ground_speed_kmh as f64;
        let was = a.here;
        a.landed = rd.on_ground && a.speed < 5.0;
        a.here = None;
        for (i, c) in a.colonies.iter().enumerate() {
            let p = a.pads[i];
            let inside = a.halves[i] > 0.0 && (x - c.at[0] * GU).abs() < a.halves[i] && (y - c.at[1] * GU).abs() < a.halves[i];
            if !c.lost && (inside || apart([p.x / GU, p.y / GU], [at[0], at[1]]) < HERE) && (a.landed || (high < LOW && a.speed < SLOW)) {
                a.here = Some(i);
            }
        }

        // fuel
        if f.plane.running && a.fuel > 0.0 {
            let had = a.fuel;
            let power = if a.landed { 0.0 } else { (0.5 + 0.12 * vel[2]).max(0.2).min(1.0) };
            a.fuel = (a.fuel - rules::burns(dt, power, a.weight())).max(0.0);
            if had >= rules::LOW && a.fuel < rules::LOW {
                a.say(true, String::from("Fuel is low."));
            } else if a.fuel <= 0.0 {
                a.say(true, String::from("The tank is empty. Put it down."));
            }
        }
        if let (Some(i), true) = (a.here, a.landed) {
            let got = a.colonies[i].pours(a.fuel, dt);
            a.fuel += got;
            a.last = i;
        }
        // down with an empty tank where there is none to be had: that helicopter stays there
        a.dry = if a.landed && a.fuel <= 0.0 { a.dry + dt } else { 0.0 };
        if a.dry > DRY_FOR {
            self.airlift_next();
            return;
        }

        // the line, the hook and the crate
        if a.pressed & KEY_R != 0 {
            a.hook.down = !a.hook.down;
            // (nobody can aim with it but in a hover)
            if a.hook.down && !a.landed && a.speed < 60.0 {
                f.ctl.assist = true;
            }
        }
        a.crate_there(world);
        let from = [at[0], at[1], at[2] - LINE_AT];
        let mut near = std::mem::replace(&mut a.scratch, Vec::new());
        // (what stands about the end of the line, or about a crate that falls)
        let load_at = a.load.as_ref().filter(|c| !c.hung).map_or(a.hook.at, |c| c.at);
        let hook_at = a.hook.at;
        let reach = (4.0 + 0.1 * a.speed) * GU;
        world.obstacles_near(hook_at[0] * GU, hook_at[1] * GU, reach, &mut near);
        if load_at != hook_at {
            let mut more: Vec<Obstacle> = Vec::new();
            world.obstacles_near(load_at[0] * GU, load_at[1] * GU, reach, &mut more);
            near.extend(more);
        }
        {
            let floor = |px: f64, py: f64, pz: f64| -> f64 {
                let (gx, gy) = (px * GU, py * GU);
                let mut h = world.footing(gx, gy).max(world.water(gx, gy));
                for o in near.iter() {
                    let (mut ox, mut oy) = (gx, gy);
                    // (onto a roof only from above)
                    let top = if o.is_box() { o.roof_at(gx, gy) } else { o.top };
                    if top > h && pz * GU > top - 40.0 && o.push_out(&mut ox, &mut oy, 1.0) {
                        h = top;
                    }
                }
                h / GU
            };
            let pulls = a.hook.step(from, vel, a.load.as_mut(), dt, &floor);
            if !rd.on_ground {
                let k = FELT / MASS as f64;
                f.plane.vel.x += (pulls[0] * k) as f32;
                f.plane.vel.z += (pulls[1] * k) as f32;
                f.plane.vel.y += (pulls[2] * k) as f32;
            }
        }
        // (and nothing goes through a wall)
        a.hook.keeps_out(a.load.as_mut(), &near);
        near.clear();
        a.scratch = near;
        a.loads(world, self.swarm.as_ref(), s);

        // sirens
        if a.pressed & KEY_T != 0 && a.sirens > 0 && !a.landed {
            a.sirens -= 1;
            a.lures.push(Lure { x: x, y: y, z: z, vz: 0.0, left: rules::SIREN_LASTS, next: 0.5 });
        }
        for l in a.lures.iter_mut() {
            l.left -= dt;
            l.next -= dt;
            let floor = world.footing(l.x, l.y).max(world.water(l.x, l.y));
            // (on a little parachute of its own: 8 m/s)
            l.vz = 8.0 * GU;
            l.z = (l.z - l.vz * dt).max(floor);
            if l.next <= 0.0 && l.z <= floor {
                l.next += LURE_EVERY;
                s.event(EventKind::Siren, l.x, l.y, l.z, 1.0);
            }
            l.next = l.next.max(-0.01);
            self.noises.push(Noise { x: l.x, y: l.y, reach: LURE_HEARD * GU, loud: 3.0 });
        }
        a.lures.retain(|l| l.left > 0.0);
        if f.plane.running {
            let reach = HEARD * (1.0 - high / HEARD_UP).max(0.0);
            if reach > 1.0 {
                self.noises.push(Noise { x: x, y: y, reach: reach * GU, loud: 1.0 });
            }
        }

        // who stands on the ground among them is pulled out
        let round = self.swarm.as_ref().map_or(0, |w| if high < 2.0 { w.count(x, y, DOORS * GU) } else { 0 });
        if round >= MANY {
            if a.doors == 0.0 {
                a.say(true, String::from("They are at the doors. Take off!"));
            }
            a.doors += dt;
            if a.doors > DOORS_HOLD {
                f.plane.crash_into(flightlib::model::Crash::Obstacle);
                return;
            }
        } else {
            a.doors = 0.0;
        }

        a.sieges(self.swarm.as_mut(), [at[0], at[1]], dt);

        // the colonies
        a.t += dt;
        for i in 0..a.colonies.len() {
            let far = apart(a.colonies[i].at, [at[0], at[1]]) > SEES_WALLS;
            let wall = (0..i).filter(|k| a.halves[*k] > 0.0).count();
            let pressing = if far { rules::PRESSED } else { self.swarm.as_ref().map_or(0, |w| w.pressing(wall)) };
            let t = a.t;
            if a.colonies[i].step(dt, t, pressing) {
                let name = a.colonies[i].name.clone();
                a.say(true, format!("{} is lost.", name));
                if a.job.map_or(false, |j| j.to == i || j.from == i) {
                    a.job = None;
                    a.load = None;
                }
                a.offers.retain(|j| j.to != i);
            }
        }
        if rules::fallen(&a.colonies) {
            a.over = true;
            a.best = a.best.max(a.done);
            return;
        }

        // jobs
        if let Some(i) = a.here {
            if a.job.is_none() {
                if a.asked != i || a.offers.is_empty() || was != Some(i) {
                    a.asked = i;
                    a.offers = rules::offers(i, &a.colonies, &a.towns_at, &mut a.dice);
                }
                for (k, key) in [KEY_1, KEY_2, KEY_3].iter().enumerate() {
                    if a.pressed & key != 0 && k < a.offers.len() {
                        a.takes(a.offers[k]);
                        break;
                    }
                }
            }
        } else {
            a.offers.clear();
        }
        if a.pressed & KEY_4 != 0 && a.job.is_some() {
            a.job = None;
            a.load = None;
            a.say(false, String::from("Job given up."));
        }
    }

    // For checks and pictures: the run's first offer of this kind is taken, wherever one is.
    pub fn airlift_take(&mut self, kind: Kind) -> bool {
        let a = match self.airlift.as_mut() {
            Some(a) => a,
            None => return false,
        };
        let from = a.here.unwrap_or(a.last);
        let mut job = rules::offers(from, &a.colonies, &a.towns_at, &mut a.dice).into_iter().find(|j| j.kind == kind);
        if job.is_none() && kind == Kind::Relieve {
            if let Some(i) = (0..a.colonies.len()).find(|i| a.halves[*i] > 0.0) {
                a.besiege(self.swarm.as_mut(), i);
                job = Some(Job { kind: Kind::Relieve, goods: 0, from: from, to: i, town: 0 });
            }
        }
        match job {
            Some(j) => {
                a.takes(j);
                true
            }
            None => false,
        }
    }
}

impl Airlift {
    fn takes(&mut self, j: Job) {
        self.job = Some(j);
        self.offers.clear();
        self.load = None;
        self.loose = false;
        let text = match j.kind {
            Kind::Deliver => format!("The crate of {} stands by the pad. Hover over it and let the line out with R.", rules::NAMES[j.goods]),
            Kind::Fetch => format!("The crate of {} lies in {}. The dead come to the noise.", rules::NAMES[j.goods], self.towns[j.town].name),
            Kind::Relieve => format!("Lead them away from {}. A siren is louder than you.", self.colonies[j.to].name),
        };
        self.say(false, text);
    }

    // The pads, docks and streets whose ground has come: the nearest clear place to where they were thought to be.
    pub fn settle(&mut self, world: &World) {
        let mut near = std::mem::replace(&mut self.scratch, Vec::new());
        for i in 0..self.pads.len() {
            let c = [self.colonies[i].at[0] * GU, self.colonies[i].at[1] * GU];
            let within = if self.halves[i] > 0.0 { Some((c[0], c[1], self.halves[i])) } else { None };
            let p = self.pads[i];
            if !p.known && there(world, p.x, p.y) {
                self.pads[i] = looked_over(world, p, PAD, 30.0, within, &mut near).unwrap_or(Place { z: world.footing(p.x, p.y), known: true, ..p });
            }
            let d = self.docks[i];
            if self.pads[i].known && !d.known && there(world, d.x, d.y) {
                self.docks[i] = looked_over(world, d, DOCK, 25.0, within, &mut near).unwrap_or(Place { z: world.footing(d.x, d.y), known: true, ..d });
            }
        }
        for t in self.towns.iter_mut() {
            let p = t.street;
            if !p.known && there(world, p.x, p.y) {
                t.street = looked_over(world, p, DOCK, 40.0, None, &mut near).unwrap_or(Place { z: world.footing(p.x, p.y), known: true, ..p });
            }
        }
        near.clear();
        self.scratch = near;
    }

    // The job's crate, as soon as the place where it stands is there.
    fn crate_there(&mut self, world: &World) {
        let j = match self.job {
            Some(j) if j.kind != Kind::Relieve && !self.loose => j,
            _ => return,
        };
        let p = if j.kind == Kind::Fetch { self.towns[j.town].street } else { self.docks[j.from] };
        if p.known && there(world, p.x, p.y) {
            self.load = Some(Crate::new([p.x / GU, p.y / GU, p.z / GU], rules::WEIGHS[j.goods]));
            self.loose = true;
            self.dropped = false;
        }
    }

    // What becomes of the crate in this frame: taken, let go, broken, sunk or brought.
    fn loads(&mut self, world: &World, swarm: Option<&Swarm>, s: &mut crate::survive::Survival) {
        let j = match self.job {
            Some(j) => j,
            None => return,
        };
        let mut c = match self.load {
            Some(c) => c,
            None => return,
        };
        let (gx, gy) = (c.at[0] * GU, c.at[1] * GU);
        if c.hung && self.pressed & KEY_FIRE != 0 {
            self.hook.lets_go(&mut c);
            self.dropped = true;
            s.event(EventKind::Bounces, gx, gy, c.at[2] * GU, 100.0);
        } else if self.hook.reaches(&c) && self.hook.down {
            let held = swarm.map_or(0, |w| w.count(gx, gy, 3.0 * GU));
            if held >= rules::HELD_BY {
                if self.said_for <= 0.0 {
                    self.say(true, String::from("The dead are all over it. Lead them away."));
                }
            } else {
                self.hook.takes(&mut c);
                self.dropped = false;
                s.event(EventKind::Bounces, gx, gy, c.at[2] * GU, 200.0);
                let to = self.colonies[j.to].name.clone();
                self.say(false, format!("It hangs. Bring it to {}. B ends the hover.", to));
            }
        }
        self.load = Some(c);
        if c.struck > rules::BREAKS {
            s.event(EventKind::Breaks, gx, gy, c.at[2] * GU, breaking::PLANKS as f64);
            self.job = None;
            self.load = None;
            self.say(true, String::from("The crate broke."));
            return;
        }
        if c.lies && world.water(gx, gy) >= world.footing(gx, gy) && c.at[2] * GU <= world.water(gx, gy) + 1.0 {
            self.job = None;
            self.load = None;
            self.say(true, String::from("The crate is in the water."));
            return;
        }
        let to = &self.colonies[j.to];
        let half = self.halves[j.to];
        let inside = half > 0.0 && (gx - to.at[0] * GU).abs() < half && (gy - to.at[1] * GU).abs() < half;
        let off = apart([self.pads[j.to].x / GU, self.pads[j.to].y / GU], [c.at[0], c.at[1]]);
        let near = off < HERE;
        if c.lies && !c.hung && (inside || near) && (j.kind == Kind::Fetch || j.from != j.to) {
            self.colonies[j.to].takes(j.goods);
            let name = self.colonies[j.to].name.clone();
            self.finished(format!("{} has its {}.", name, rules::NAMES[j.goods]));
            s.event(EventKind::CrateLanded, gx, gy, c.at[2] * GU, 0.0);
        } else if c.lies && !c.hung && self.dropped {
            // it lies where nobody fetches it: said once each time
            self.dropped = false;
            let way = if off < 1000.0 { format!("{:.0} m", off) } else { format!("{:.1} km", off / 1000.0) };
            let walls = if half > 0.0 { " or inside the walls" } else { "" };
            let text = format!("Too far off. The crate lies {} from the pad of {}; it counts within {:.0} m{}.", way, to.name, HERE, walls);
            self.say(true, text);
        }
    }

    fn finished(&mut self, text: String) {
        self.done += 1;
        self.job = None;
        self.load = None;
        if self.sirens < rules::SIRENS_MOST {
            self.sirens += 1;
        }
        self.say(false, text);
    }

    // The dead come to a colony's walls.
    fn besiege(&mut self, swarm: Option<&mut Swarm>, i: usize) {
        if let (Some(w), None) = (swarm, self.siege) {
            let c = &mut self.colonies[i];
            c.siege = true;
            w.homes.push(Home { x: c.at[0] * GU, y: c.at[1] * GU, r: self.halves[i] + 40.0 * GU, many: SIEGE });
            self.siege = Some((i, w.homes.len() - 1, 0.0, false));
            let name = c.name.clone();
            self.say(true, format!("The dead are at the walls of {}.", name));
        }
    }

    fn sieges(&mut self, swarm: Option<&mut Swarm>, me: [f64; 2], dt: f64) {
        let swarm = match swarm {
            Some(w) => w,
            None => return,
        };
        if let Some((i, home, quiet, met)) = self.siege {
            let wall = (0..i).filter(|k| self.halves[*k] > 0.0).count();
            // (who is far away cannot see whether they are gone)
            let c = self.colonies[i].at;
            // (nor whether they are there: at the first sight of the place they have not come up to the wall yet)
            let pressing = swarm.pressing(wall);
            let met = met || pressing >= rules::QUIET || (!self.lures.is_empty() && swarm.count(c[0] * GU, c[1] * GU, self.halves[i] * 1.5 + 60.0 * GU) >= rules::QUIET);
            let quiet = if met && apart(c, me) < SEES_WALLS && pressing < rules::QUIET { quiet + dt } else { 0.0 };
            self.siege = Some((i, home, quiet, met));
            if quiet > rules::QUIET_FOR || self.colonies[i].lost {
                swarm.homes[home].many = 0;
                self.siege = None;
                self.siege_in = rules::SIEGE_EVERY[0] + (rules::SIEGE_EVERY[1] - rules::SIEGE_EVERY[0]) * self.dice.next_f32() as f64;
                if !self.colonies[i].lost {
                    self.colonies[i].siege = false;
                    let name = self.colonies[i].name.clone();
                    if self.job.map_or(false, |j| j.kind == Kind::Relieve) {
                        self.finished(format!("The walls of {} are clear.", name));
                    } else {
                        self.done += 1;
                        self.say(false, format!("The walls of {} are clear.", name));
                    }
                }
            }
            return;
        }
        self.siege_in -= dt;
        if self.siege_in <= 0.0 {
            let may: Vec<usize> = (0..self.colonies.len()).filter(|i| self.halves[*i] > 0.0 && !self.colonies[*i].lost).collect();
            if may.is_empty() {
                self.siege_in = 1.0e9;
            } else {
                let i = may[self.dice.next_u32() as usize % may.len()];
                self.besiege(Some(swarm), i);
            }
        }
    }
}
