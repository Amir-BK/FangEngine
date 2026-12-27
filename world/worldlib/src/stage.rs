// stage - plays a scene (docs/design/scenes.md): puts its units into the world, gives them their orders at their time, moves the vehicles along their
// paths and holds the camera. Game::update calls it at its beginning and its end; without a scene nothing here runs. People are NPCs
// (survive_npcs.rs) whose buttons are pressed here, but for `fight`; who sits in a vehicle is taken out of their list and kept here. The vehicles
// are a Convoy, which the keepers of cars and aircraft draw as they draw a shared world's. No clock and no dice but fixed ones: the same frames
// give the same film.

use fang::host::Input;
use fang::math::{atan2, Quat, Vec3};
use fang::rng::Rng;
use survival::foe;
use survival::needs::Needs;
use survival::npcio::{wrap, Controls, POST};
use survival::npcmind::Script;
use survival::senses::Mind;
use survival::weapon;
use worldgen::organic_rng::{js_atan2, js_cos, js_sin};

use crate::cardrive::{ground_pose, CarState};
use crate::carmodel::{WHEEL_X, WHEEL_Y};
use crate::convoy::{Convoy, Rolling};
use crate::fleet::CAR;
use crate::fleetair::{self, PLANE};
use crate::game::{Game, SEEDS};
use crate::skies::Skies;
use crate::stagefile::{self, Focus, Order, Origin, Pace, Scene, Spot, Stand, Start, Who};
use crate::stagepath::{between, Path};
use crate::survive::Survival;
use crate::survive_npcs::{self, Driver, Newcomer, Npc, Npcs};
use crate::world::World;

pub const M: f64 = 1.0 / 0.03; // game units in a metre
const RAD: f64 = 0.017453292519943295;
const HALF_FRAME: f64 = 18.0; // millimetres: half the width of the frame a lens draws on
const HELD: u32 = 60; // frames before the first second, for the world to come (FANG_SCENE_HOLD)
const NAMELESS: usize = 999; // World::seed_idx of an island that is none of the game's seeds
const STEP_ALONG: f64 = 4.0 * M; // the points of a path that people go to one after the other
const NEAR_POINT: f64 = 1.6 * M; // so near one it is the next one's turn,
const AT_DOOR: f64 = 2.4 * M; // and so near a vehicle's door they get in
const CHEST: f64 = 1.35 * M; // what a camera looks at of a person,
const BONNET: f64 = 0.9 * M; // and of a car
const G: f64 = 9.81 * M;

// What the picture is taken with.
#[derive(Clone, Copy)]
pub struct Lens {
    pub mm: f64,
    pub blur: f64,  // how wide a point infinitely far behind what is sharp gets, of the picture's width; 0: all is sharp
    pub focus: f64, // game units in front of the eye
}

struct Actor {
    id: u32, // Npc::id
    order: Order,
    since: f64, // the second of the order
    way: Vec<[f64; 3]>, // the points it goes to,
    k: usize,           // and which it is on its way to
    round: bool,        // and from the last to the first
    sits: Option<(usize, u8)>,
    kept: Option<Npc>, // while it sits
    last: ([f64; 3], f64), // where it was seen last: the dead are taken away in the end
}

struct Roller {
    at: [f64; 3], // an aircraft's centre of gravity, a car's middle on the ground
    angle: f64,
    pitch: f64,
    roll: f64,
    steer: f64,
    engine: f64,
    speed: f64, // game units a second
    slows: bool,
    path: Option<usize>,
    s: f64, // how far along it
    want: f64,
    through: bool,
    gear: f64,  // the centre of gravity over the ground when it stands,
    rests: f64, // and how the nose is then
    high: bool, // it begins in the air
}

#[derive(Clone, Copy)]
struct Eye {
    at: [f64; 3],
    way: [f64; 3],
    roll: f64,
}

pub struct Stage {
    pub scene: Scene,
    pub time: f64,
    pub convoy: Convoy,
    pub lens: Option<Lens>, // while a shot is on
    pub aspect: f32,        // of the picture: whoever draws says it
    hold: u32,
    origin: [f64; 2],
    axis: [f64; 2],
    points: Vec<[f64; 3]>,
    paths: Vec<Path>,
    actors: Vec<Actor>,
    rollers: Vec<Roller>,
    cue: usize,
    eye: Option<Eye>,
    says: bool, // FANG_SCENE_LOG=1: a line on stderr each second, with where everybody is
    said: i64,
}

// The scene that FANG_SCENE names. One that cannot be read, or has any bad line: every error on stderr and exit status 2.
pub fn from_env(host: &str) -> Option<Scene> {
    let path = match std::env::var("FANG_SCENE") {
        Ok(v) if v.len() > 0 => v,
        _ => return None,
    };
    let read = match std::fs::read_to_string(&path) {
        Ok(text) => stagefile::read(&text),
        Err(e) => Err(vec![format!("cannot read the file: {}", e)]),
    };
    match read {
        Ok(mut s) => {
            // (a file it names is beside it)
            if let Some(e) = s.edits.take() {
                let dir = path.rfind(|c| c == '/' || c == '\\').map_or("", |i| &path[..i + 1]);
                s.edits = Some(format!("{}{}", dir, e));
            }
            Some(s)
        }
        Err(errors) => {
            for m in errors.iter() {
                eprintln!("{}: {}: {}", host, path, m);
            }
            std::process::exit(2);
        }
    }
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

// The yaw of a figure at `a` that looks at `b`: it faces (-sin, -cos).
fn yaw_to(a: [f64; 3], b: [f64; 3]) -> f32 {
    atan2((a[0] - b[0]) as f32, (a[1] - b[1]) as f32)
}

fn yaw_of(angle: f64) -> f32 {
    atan2(-js_cos(angle) as f32, -js_sin(angle) as f32)
}

fn ground(world: &World, x: f64, y: f64) -> f64 {
    world.footing(x, y).max(world.water(x, y))
}

// The same where nothing may be loaded yet.
fn ground_there(world: &mut World, x: f64, y: f64) -> f64 {
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    if !world.has(cx, cy) {
        world.stream(cx, cy, 1, 0);
    }
    ground(world, x, y)
}

fn has_round(world: &World, x: f64, y: f64) -> bool {
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for dy in -1..2 {
        for dx in -1..2 {
            if !world.has(cx + dx, cy + dy) {
                return false;
            }
        }
    }
    true
}

impl Stage {
    fn xy(&self, x: f64, y: f64) -> (f64, f64) {
        let (c, s) = (self.axis[0], self.axis[1]);
        (self.origin[0] + (c * x - s * y) * M, self.origin[1] + (s * x + c * y) * M)
    }

    // An angle of the file as one of the world.
    fn angle(&self, degrees: f64) -> f64 {
        js_atan2(self.axis[1], self.axis[0]) + degrees * RAD
    }

    // A place of the file that does not move.
    fn put(&self, world: &mut World, s: Spot) -> [f64; 3] {
        match s {
            Spot::At(x, y, up) => {
                let (gx, gy) = self.xy(x, y);
                [gx, gy, ground_there(world, gx, gy) + up * M]
            }
            Spot::Point(i) => self.points[i],
            _ => [self.origin[0], self.origin[1], 0.0],
        }
    }

    // A person's feet as the picture has them, and where it faces.
    fn person(&self, npcs: Option<&Npcs>, i: usize) -> ([f64; 3], f64) {
        let a = &self.actors[i];
        if let Some((v, _)) = a.sits {
            return (self.rollers[v].at, self.rollers[v].angle);
        }
        if let Some((n, part)) = npcs.and_then(|l| l.at(a.id).map(|k| (&l.list[k], l.between()))) {
            let look = n.look as f64;
            return (between(n.before.place(), n.feet.place(), part), js_atan2(-js_cos(look), -js_sin(look)));
        }
        a.last
    }

    // Where something is now; `body`: the middle of it, not its feet or its wheels.
    fn now(&self, npcs: Option<&Npcs>, world: &World, s: Spot, body: bool) -> [f64; 3] {
        match s {
            Spot::At(x, y, up) => {
                let (gx, gy) = self.xy(x, y);
                [gx, gy, ground(world, gx, gy) + up * M]
            }
            Spot::Zombies => [self.origin[0], self.origin[1], 0.0], // (mark())
            Spot::Point(i) => self.points[i],
            Spot::Person(i) => {
                let p = self.person(npcs, i).0;
                [p[0], p[1], p[2] + if body { CHEST } else { 0.0 }]
            }
            Spot::Vehicle(i) => {
                let p = self.rollers[i].at;
                [p[0], p[1], p[2] + if body && self.scene.vehicles[i].kind == CAR { BONNET } else { 0.0 }]
            }
        }
    }

    // What somebody at `from` aims at; None: there is no zombie left.
    fn mark(&self, s: &Survival, world: &World, from: [f64; 3], at: Spot) -> Option<[f64; 3]> {
        if at != Spot::Zombies {
            return Some(self.now(Some(&s.npcs), world, at, true));
        }
        let mut best: Option<(f64, [f64; 3])> = None;
        for z in s.foes.list.iter() {
            let p = [z.x, z.y, z.z + 1.15 * M];
            let far = flat(from, p);
            if z.alive() && best.map_or(true, |b| far < b.0) {
                best = Some((far, p));
            }
        }
        best.map(|b| b.1)
    }

    // Beside the door of a seat.
    fn door(&self, v: usize, seat: u8) -> [f64; 3] {
        let r = &self.rollers[v];
        let air = fleetair::is_aircraft(self.scene.vehicles[v].kind);
        let ahead = if air { 0.0 } else if seat < 2 { 14.0 } else { -28.0 };
        // (as the seats are: even ones on the +y side)
        let side = (if air { 2.6 * M } else { 1.5 * M }) * if seat % 2 == 0 { 1.0 } else { -1.0 };
        let (c, s) = (js_cos(r.angle), js_sin(r.angle));
        [r.at[0] + c * ahead - s * side, r.at[1] + s * ahead + c * side, r.at[2]]
    }

    fn free_seat(&self, v: usize) -> Option<u8> {
        for k in 0..self.scene.seats(v) {
            if !self.actors.iter().any(|a| a.sits == Some((v, k))) {
                return Some(k);
            }
        }
        None
    }

    // Who sits where: the person, its number, the vehicle's in the convoy, and the seat.
    pub fn crew(&self) -> Vec<(&Npc, u32, u8)> {
        let mut out = Vec::new();
        for a in self.actors.iter() {
            if let (Some((v, seat)), Some(n)) = (a.sits, &a.kept) {
                out.push((n, v as u32 + 1, seat));
            }
        }
        out
    }

    // Is a shot on?
    pub fn filming(&self) -> bool {
        self.eye.is_some()
    }

    pub fn played(&self) -> bool {
        self.scene.player.is_some()
    }

    fn sit(&mut self, s: &mut Survival, i: usize, v: usize, seat: u8) {
        let seat = if seat == 255 || self.actors.iter().any(|a| a.sits == Some((v, seat))) { self.free_seat(v) } else { Some(seat) };
        if let (Some(seat), Some(k)) = (seat, s.npcs.at(self.actors[i].id)) {
            if !s.npcs.list[k].dead {
                let a = &mut self.actors[i];
                a.kept = Some(s.npcs.list.remove(k));
                a.sits = Some((v, seat));
            }
        }
    }

    fn get_out(&mut self, s: &mut Survival, world: &World, i: usize) {
        let (v, seat) = match self.actors[i].sits.take() {
            Some(p) => p,
            None => return,
        };
        let mut at = self.door(v, seat);
        at[2] = ground(world, at[0], at[1]);
        let yaw = yaw_of(self.rollers[v].angle);
        if let Some(mut n) = self.actors[i].kept.take() {
            n.put(at, yaw);
            n.before = n.feet;
            n.going.stop();
            s.npcs.list.push(n);
        }
    }

    // ---- orders

    fn give(&mut self, s: &mut Survival, world: &World, who: Who, order: Order) {
        let i = match who {
            Who::Vehicle(v) => {
                let r = &mut self.rollers[v];
                match order {
                    Order::Drive(p, kmh, through) => {
                        r.path = Some(p);
                        r.want = kmh / 3.6 * M;
                        r.through = through;
                        r.s = self.paths[p].nearest(r.at);
                        if r.high && r.speed == 0.0 && self.scene.vehicles[v].kind == PLANE {
                            r.speed = r.want; // it has been flying
                        }
                    }
                    _ => r.want = 0.0,
                }
                return;
            }
            Who::Person(i) => i,
        };
        match order {
            Order::Say(what) => {
                if let Some(k) = s.npcs.at(self.actors[i].id) {
                    s.npcs.list[k].said = what;
                    s.npcs.list[k].said_t = 2.5;
                }
                return; // (and goes on with what it does)
            }
            Order::Die => {
                if let Some(k) = s.npcs.at(self.actors[i].id) {
                    let mut n = std::mem::replace(&mut s.npcs.list[k], Npc::nobody());
                    s.npc_dies(&mut n, 0);
                    s.npcs.list[k] = n;
                }
                return;
            }
            _ => {}
        }
        let mut way = Vec::new();
        let mut round = false;
        match order {
            Order::To(_, to) => way.push(self.now(Some(&s.npcs), world, to, false)),
            Order::Along(_, p) => {
                let path = &self.paths[p];
                let n = (path.length() / STEP_ALONG).ceil().max(1.0) as usize;
                round = path.closed;
                for k in (if round { 1 } else { 0 })..(n + 1) {
                    way.push(path.at(path.length() * (k as f64) / (n as f64) - if round && k == n { 0.001 } else { 0.0 }));
                }
            }
            _ => {}
        }
        let time = self.time;
        let a = &mut self.actors[i];
        a.order = order;
        a.since = time;
        a.way = way;
        a.k = 0;
        a.round = round;
        if let Some(k) = s.npcs.at(a.id) {
            let n = &mut s.npcs.list[k];
            n.going.stop();
            n.driver = if order == Order::Fight { Driver::Script(Box::new(Script::new(n.skill, n.role, n.nature, n.id.wrapping_mul(0x9e37_79b1) | 1))) } else { Driver::Outside };
            n.controls = Controls::still();
            n.strolls = false;
        }
    }

    // What a person presses in the steps of this frame.
    fn drive_person(&mut self, s: &mut Survival, world: &World, i: usize) {
        let order = self.actors[i].order;
        if let Some((v, _)) = self.actors[i].sits {
            // whoever has something to do on foot gets out, as soon as the vehicle stands
            let r = &self.rollers[v];
            let under_way = r.want > 0.0 && r.path.map_or(false, |p| self.paths[p].closed || r.through || r.s < self.paths[p].length());
            let stands = !under_way && r.speed < 0.3 * M && has_round(world, r.at[0], r.at[1]) && r.at[2] - r.gear - ground(world, r.at[0], r.at[1]) < 1.2 * M;
            let on_foot = matches!(order, Order::Leave | Order::To(..) | Order::Along(..) | Order::Fight) || matches!(order, Order::Board(w, _) if w != v);
            if stands && on_foot {
                self.get_out(s, world, i);
                self.give(s, world, Who::Person(i), if order == Order::Leave { Order::Hold } else { order });
            }
            return;
        }
        if order == Order::Fight {
            return;
        }
        let k = match s.npcs.at(self.actors[i].id) {
            Some(k) => k,
            None => return,
        };
        if s.npcs.list[k].dead {
            return;
        }
        let here = s.npcs.list[k].place();
        let mut c = Controls::still();
        let mut pace = None;
        let mut goal: Option<[f64; 3]> = None;
        let mut look: Option<[f64; 3]> = None;
        match order {
            Order::To(p, to) => {
                if let Spot::Person(_) | Spot::Vehicle(_) = to {
                    let there = self.now(Some(&s.npcs), world, to, false);
                    if flat(there, self.actors[i].way[0]) > 1.5 * M {
                        self.actors[i].way[0] = there;
                    }
                }
                pace = Some(p);
            }
            Order::Along(p, _) => pace = Some(p),
            Order::Board(v, seat) => {
                let seat = if seat == 255 { self.free_seat(v).unwrap_or(0) } else { seat };
                let door = self.door(v, seat);
                if flat(here, door) < AT_DOOR {
                    self.sit(s, i, v, seat);
                    self.actors[i].order = Order::Hold;
                    return;
                }
                pace = Some(Pace::Run);
                goal = Some([door[0], door[1], ground(world, door[0], door[1])]);
            }
            Order::Face(at) => look = self.mark(s, world, here, at),
            Order::Aim(at) | Order::Fire(at, _) => {
                look = self.mark(s, world, here, at);
                c.aim = true;
            }
            _ => {}
        }
        if goal.is_none() && pace.is_some() {
            // on to the next point of the way
            let a = &mut self.actors[i];
            let near = if a.way.len() == 1 { 0.9 * M + if let Order::To(_, Spot::Person(_)) = order { M } else { 0.0 } } else { NEAR_POINT };
            if a.k < a.way.len() && flat(here, a.way[a.k]) < near {
                a.k += 1;
                if a.k == a.way.len() && a.round {
                    a.k = 0;
                }
            }
            goal = a.way.get(a.k).copied();
            // (who follows somebody goes on when that one does)
            if a.k > 0 && a.way.len() == 1 {
                if let Order::To(_, Spot::Person(_)) = order {
                    if flat(here, a.way[0]) > 3.5 * M {
                        a.k = 0;
                    }
                }
            }
        }
        let fires = match order {
            Order::Fire(_, seconds) => self.time - self.actors[i].since < seconds,
            _ => false,
        };
        let n = &mut s.npcs.list[k];
        n.needs.stamina = 100.0;
        n.strolls = pace == Some(Pace::Walk);
        let mut level = 0.0f32;
        if let Some(to) = goal {
            n.going.go_to(survive_npcs::Spot { what: POST, id: 1, at: to, worth: 1.0, side: 0 });
            // the way the planner has found, or straight on while it has none
            let planned = !n.going.lost && !n.going.there && n.going.left > 0.0 && (n.going.next[0] != 0.0 || n.going.next[1] != 0.0);
            let next = if planned && flat(here, [n.going.next[0], n.going.next[1], 0.0]) > 1.0 { [n.going.next[0], n.going.next[1], here[2]] } else { to };
            let turn = wrap(yaw_to(here, next) - n.look);
            c.turn = (turn * 0.35).max(-0.22).min(0.22);
            c.ahead = if turn.abs() < 1.0 { 1.0 } else { 0.0 };
            c.sprint = pace == Some(Pace::Sprint);
            c.sneak = pace == Some(Pace::Sneak);
        } else {
            n.going.stop();
        }
        if let Some(at) = look {
            let from = n.chest();
            c.turn = (wrap(yaw_to(from, at) - n.look) * 0.35).max(-0.22).min(0.22);
            if c.aim {
                level = atan2((at[2] - from[2]) as f32, flat(from, at) as f32);
            }
            if fires {
                let w = n.hands.weapon;
                let d = weapon::def(w);
                let laid = wrap(yaw_to(from, at) - n.look).abs() < 0.05;
                if d.gun {
                    // its rounds do not run out
                    if n.bag.count(d.ammo) < d.magazine as u32 {
                        n.bag.add(d.ammo, d.magazine);
                    }
                    c.reload = n.hands.loaded[w as usize] == 0;
                }
                c.fire = laid && !c.reload && !(weapon::one_pull(w) && n.hands.pulled);
            }
        }
        c.tilt = ((level - n.pitch) * 0.35).max(-0.15).min(0.15);
        n.controls = c;
    }

    // ---- vehicles

    fn roll_on(&mut self, world: &World, v: usize, dt: f64) {
        let kind = self.scene.vehicles[v].kind;
        let air = fleetair::is_aircraft(kind);
        let r = &mut self.rollers[v];
        if air {
            let to = if r.path.is_some() || r.high { 1.0 } else { 0.0 };
            r.engine += (to - r.engine).max(-0.35 * dt).min(0.35 * dt);
        }
        let ease = (3.0 * dt).min(1.0);
        r.slows = false;
        if let Some(p) = r.path {
            let path = &self.paths[p];
            let whole = path.length();
            let (gains, loses) = if air { (6.0 * M, 5.0 * M) } else { (3.2 * M, 4.5 * M) };
            let mut want = r.want;
            if !path.closed && !r.through {
                want = want.min((2.0 * loses * (whole - r.s).max(0.0)).sqrt());
            }
            if r.speed < want {
                r.speed = (r.speed + gains * dt).min(want);
            } else if r.speed > want {
                r.speed = (r.speed - 1.4 * loses * dt).max(want);
                r.slows = true;
            }
            r.s += r.speed * dt;
            if path.closed && whole > 0.0 {
                r.s -= (r.s / whole).floor() * whole;
            }
            if !path.closed && !r.through && whole - r.s < 0.5 {
                r.s = whole;
                r.speed = 0.0;
            }
            let reach = if air { 6.0 * M } else { 1.4 * M };
            let way = path.way(r.s, reach);
            let along = (way[0] * way[0] + way[1] * way[1]).sqrt();
            let mut at = path.at(r.s);
            if r.s > whole && along > 0.0 {
                // through the end, and straight on
                let k = (r.s - whole) / along;
                at = [at[0] + way[0] * k, at[1] + way[1] * k, at[2] + way[2] * k];
            }
            if along > 1.0e-6 {
                r.angle = js_atan2(way[1], way[0]);
            }
            // how much it bends: the way a little before and a little after
            let (a, b) = (path.way(r.s - reach, reach), path.way(r.s + reach, reach));
            let turn = js_atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
            let bend = turn / (2.0 * reach);
            r.at[0] = at[0];
            r.at[1] = at[1];
            if air {
                r.at[2] = at[2] + r.gear;
                let low = has_round(world, at[0], at[1]) && at[2] - ground(world, at[0], at[1]) < 0.5 * M;
                let slope = if along > 1.0e-6 { js_atan2(way[2], along) } else { 0.0 };
                let pace = r.speed / M;
                let nose = if low { r.rests * (1.0 - pace / 22.0).max(0.0) } else if kind == PLANE { slope } else { slope * 0.3 - 0.12 * (pace / 40.0).min(1.0) };
                let bank = if low { 0.0 } else { js_atan2(r.speed * r.speed * bend, G).max(-1.0).min(1.0) };
                r.pitch += (nose - r.pitch) * ease;
                r.roll += (bank - r.roll) * ease * 0.6;
            } else {
                let steer = (-bend * 2.6 * M / 0.5).max(-1.0).min(1.0);
                r.steer += (steer - r.steer) * (8.0 * dt).min(1.0);
            }
        }
        if !air && has_round(world, r.at[0], r.at[1]) {
            let (z, pitch, roll) = ground_pose(world, &CarState::at(r.at[0], r.at[1], r.angle), WHEEL_X, WHEEL_Y);
            r.at[2] = z;
            r.pitch = pitch;
            r.roll = roll;
        }
    }

    fn told(&mut self) {
        self.convoy.rolling.clear();
        for v in 0..self.rollers.len() {
            let l = &self.scene.vehicles[v];
            let r = &self.rollers[v];
            let mut seats = vec![0u16; 8];
            for (i, a) in self.actors.iter().enumerate() {
                if let Some((w, k)) = a.sits {
                    if w == v && (k as usize) < seats.len() {
                        seats[k as usize] = i as u16 + 1;
                    }
                }
            }
            let steer = if fleetair::is_aircraft(l.kind) { r.engine } else { r.steer };
            self.convoy.rolling.push(Rolling { id: v as u32 + 1, kind: l.kind, looks: l.looks, x: r.at[0], y: r.at[1], z: r.at[2], angle: r.angle, pitch: r.pitch, roll: r.roll, steer: steer, speed: r.speed, slows: r.slows, seats: seats });
        }
    }

    // ---- the camera

    fn frame_of(&self, npcs: Option<&Npcs>, who: Who) -> ([f64; 3], f64) {
        match who {
            Who::Person(i) => self.person(npcs, i),
            Who::Vehicle(i) => (self.rollers[i].at, self.rollers[i].angle),
        }
    }

    fn camera(&self, npcs: Option<&Npcs>, world: &World) -> Option<(Eye, Lens)> {
        let shot = &self.scene.shots[self.scene.shot_at(self.time)?];
        let u = ((self.time - shot.from) / (shot.to - shot.from)).max(0.0).min(1.0);
        let u = if shot.ease { u * u * (3.0 - 2.0 * u) } else { u };
        let (at, ahead) = match shot.stand {
            Stand::Still(s) => (self.now(npcs, world, s, false), [self.axis[0], self.axis[1], 0.0]),
            Stand::On(p) => {
                let s = u * self.paths[p].length();
                (self.paths[p].at(s), self.paths[p].way(s, 2.0 * M))
            }
            Stand::Ride(who, off) => {
                let (at, angle) = self.frame_of(npcs, who);
                let (c, s) = (js_cos(angle), js_sin(angle));
                ([at[0] + (c * off[0] - s * off[1]) * M, at[1] + (s * off[0] + c * off[1]) * M, at[2] + off[2] * M], [c, s, 0.0])
            }
        };
        let mut seen = shot.look.map(|s| self.now(npcs, world, s, true));
        if let (Some(a), Some(to)) = (seen, shot.pans) {
            seen = Some(between(a, self.now(npcs, world, to, true), u));
        }
        let mut way = match seen {
            Some(p) => [p[0] - at[0], p[1] - at[1], p[2] - at[2]],
            None => ahead,
        };
        let far = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
        if far < 1.0e-6 {
            way = [self.axis[0], self.axis[1], 0.0];
        }
        let distance = |f: Focus| match f {
            Focus::Metres(m) => m * M,
            Focus::Seen => if seen.is_some() { far } else { 10.0 * M },
            Focus::On(s) => {
                let p = self.now(npcs, world, s, true);
                let k = far.max(1.0e-6);
                ((p[0] - at[0]) * way[0] + (p[1] - at[1]) * way[1] + (p[2] - at[2]) * way[2]) / k
            }
        };
        // (a hand on the ring goes evenly in one over the distance)
        let (near, late) = (distance(shot.focus[0]).max(0.1 * M), distance(shot.focus[1]).max(0.1 * M));
        let sharp = 1.0 / (1.0 / near + (1.0 / late - 1.0 / near) * u);
        let mm = shot.lens[0] + (shot.lens[1] - shot.lens[0]) * u;
        // the thin lens's circle for a point infinitely far off, of a frame 36 mm wide (the shader does the rest of it, by distance)
        let sharp_mm = (sharp / M * 1000.0).max(mm * 1.5);
        let blur = if shot.aperture > 0.0 { mm * mm / (shot.aperture * (sharp_mm - mm)) / (2.0 * HALF_FRAME) } else { 0.0 };
        if shot.shake > 0.0 {
            // a hand's: slow and a little quicker, never the same twice in a minute
            let k = shot.shake * 0.0022 * (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
            let wave = |a: f64, b: f64, c: f64| js_sin(self.time * a + c) + 0.6 * js_sin(self.time * b + c * 2.7) + 0.3 * js_sin(self.time * (a + b) * 1.7 + c);
            let flat = (way[0] * way[0] + way[1] * way[1]).sqrt().max(1.0e-6);
            let side = wave(1.31, 2.93, 0.4) * k;
            way = [way[0] - way[1] / flat * side, way[1] + way[0] / flat * side, way[2] + wave(1.07, 3.41, 2.1) * k];
        }
        Some((Eye { at: at, way: way, roll: shot.roll * RAD }, Lens { mm: mm, blur: blur, focus: sharp_mm / 1000.0 * M }))
    }

    // One line of where everybody is, for a check and for FANG_SCENE_LOG=1.
    pub fn told_line(&self, game: &Game) -> String {
        let npcs = game.survival.as_ref().map(|s| &s.npcs);
        let mut out = format!("scene: {:.2}", self.time);
        let local = |p: [f64; 3]| -> (f64, f64) {
            let (x, y) = ((p[0] - self.origin[0]) / M, (p[1] - self.origin[1]) / M);
            (self.axis[0] * x + self.axis[1] * y, self.axis[0] * y - self.axis[1] * x)
        };
        for i in 0..self.actors.len() {
            let p = local(self.person(npcs, i).0);
            let a = &self.actors[i];
            let state = match (a.sits, npcs.and_then(|l| l.at(a.id).map(|k| l.list[k].dead))) {
                (Some((v, k)), _) => format!(" in {} seat {}", self.scene.vehicles[v].name, k),
                (None, Some(false)) => String::new(),
                (None, Some(true)) => " dead".to_string(),
                (None, None) => " gone".to_string(),
            };
            out.push_str(&format!("; {} {:.1} {:.1}{}", self.scene.people[i].name, p.0, p.1, state));
        }
        for v in 0..self.rollers.len() {
            let r = &self.rollers[v];
            let p = local(r.at);
            out.push_str(&format!("; {} {:.1} {:.1} {:.0} km/h", self.scene.vehicles[v].name, p.0, p.1, r.speed / M * 3.6));
        }
        if self.scene.zombies.len() > 0 {
            let up = game.survival.as_ref().map_or(0, |s| s.foes.list.iter().filter(|z| z.alive()).count());
            out.push_str(&format!("; {} zombies up", up));
        }
        if let Some(e) = &self.eye {
            let p = local(e.at);
            out.push_str(&format!("; camera {:.1} {:.1} up {:.1}", p.0, p.1, (e.at[2] - ground(&game.world, e.at[0], e.at[1])) / M));
        }
        out
    }
}

impl Game {
    // The island of a scene, before the rest of the world is set up.
    pub fn stage_island(&mut self, scene: &Scene) {
        if let Some(name) = &scene.island {
            self.set_island(worldgen::island::radius_from_km(scene.km));
            let idx = SEEDS.iter().position(|s| *s == name.as_str()).unwrap_or(NAMELESS);
            self.world.set_seed(name, idx);
        }
    }

    // Puts everybody of the scene in place. Last, when survival is on.
    pub fn begin_stage(&mut self, scene: Scene) -> Result<(), String> {
        let hold = std::env::var("FANG_SCENE_HOLD").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(HELD);
        // (the middle of the island; in the world without end, where a game begins)
        let start = self.at();
        let middle = if scene.island.is_some() { (0.0, 0.0) } else { (start.0, start.1) };
        let off = |t: &(f64, f64, f64)| (t.1 - middle.0) * (t.1 - middle.0) + (t.2 - middle.1) * (t.2 - middle.1);
        let towns = self.towns_near();
        let (origin, mut axis) = match scene.origin {
            Origin::Airfield => match self.world.airfield_near(middle.0, middle.1) {
                Some(af) => ([af.cx, af.cy], [af.dx, af.dy]),
                None => return Err("this island has no airfield for `origin airfield`".to_string()),
            },
            Origin::Town => match towns.iter().min_by(|a, b| off(a).partial_cmp(&off(b)).unwrap_or(std::cmp::Ordering::Equal)) {
                Some(t) => ([t.1, t.2], [1.0, 0.0]),
                None => return Err("this island has no town for `origin town`".to_string()),
            },
            Origin::At(x, y) => ([x, y], [1.0, 0.0]),
        };
        if scene.turn != 0.0 {
            let (c, s) = (js_cos(scene.turn * RAD), js_sin(scene.turn * RAD));
            axis = [axis[0] * c - axis[1] * s, axis[1] * c + axis[0] * s];
        }
        if let Some(w) = &scene.weather {
            self.skies = Skies::start(&self.world.seed, w);
        }
        let mut st = Stage {
            scene: scene,
            time: 0.0,
            convoy: Convoy::new(),
            lens: None,
            aspect: 16.0 / 9.0,
            hold: hold,
            origin: origin,
            axis: axis,
            points: Vec::new(),
            paths: Vec::new(),
            actors: Vec::new(),
            rollers: Vec::new(),
            cue: 0,
            eye: None,
            says: std::env::var("FANG_SCENE_LOG").map_or(false, |v| v == "1"),
            said: -1,
        };
        for i in 0..st.scene.points.len() {
            let p = st.put(&mut self.world, st.scene.points[i].1);
            st.points.push(p);
        }
        for i in 0..st.scene.paths.len() {
            let mut through = Vec::new();
            for k in 0..st.scene.paths[i].through.len() {
                through.push(st.put(&mut self.world, st.scene.paths[i].through[k]));
            }
            st.paths.push(Path::through(&through, st.scene.paths[i].closed));
        }
        for i in 0..st.scene.vehicles.len() {
            let (kind, at, face) = (st.scene.vehicles[i].kind, st.scene.vehicles[i].at, st.scene.vehicles[i].face);
            let mut at = st.put(&mut self.world, at);
            let angle = st.angle(face);
            let on = ground_there(&mut self.world, at[0], at[1]);
            let high = at[2] - on > 0.5 * M;
            let (mut gear, mut rests) = (0.0, 0.0);
            if fleetair::is_aircraft(kind) {
                let stood = fleetair::air_of(&fleetair::stood(&self.world, kind, at[0], at[1], angle));
                gear = stood.at[2] - self.world.footing(at[0], at[1]);
                rests = stood.pitch;
                at[2] += gear;
            }
            st.rollers.push(Roller { at: at, angle: angle, pitch: if high { 0.0 } else { rests }, roll: 0.0, steer: 0.0, engine: if high { 1.0 } else { 0.0 }, speed: 0.0, slows: false, path: None, s: 0.0, want: 0.0, through: false, gear: gear, rests: rests, high: high });
        }
        if let Some(p) = st.scene.player {
            let at = st.put(&mut self.world, p.at);
            if !self.teleport(at[0], at[1], yaw_of(st.angle(p.face))) {
                return Err("there is no room for the player where he is to be".to_string());
            }
        }
        let mut s = match self.survival.take() {
            Some(s) => s,
            None => return Err("a scene needs survival".to_string()),
        };
        s.npcs_reset(1);
        s.npcs.on = true;
        s.npcs.comes.on = false;
        s.npcs.ghost = !st.played();
        s.npcs.reach = 1.0e9; // everybody is awake wherever the camera is (while the world is there round them)
        s.director.on = false;
        s.foes.nobody = true;
        s.foes.kept = true;
        s.foes.notice = 1.0e9;
        s.loot.started = true; // nothing lies ready before the player
        if let Some(t) = &st.scene.time {
            s.set_clock(Some(t.clone()), None);
        }
        if let Some(g) = st.scene.player.and_then(|p| p.gun) {
            let d = weapon::def(weapon::of_item(Some(g)));
            s.bag.add(g, 1);
            s.bag.add(d.ammo, d.magazine * 3);
        }
        for i in 0..st.scene.people.len() {
            let p = st.scene.people[i].clone();
            let at = match p.start {
                Start::Stands(at) => st.put(&mut self.world, at),
                Start::Sits(v, _) => st.rollers[v].at,
            };
            ground_there(&mut self.world, at[0], at[1]);
            let band = if p.side == 0 { 0 } else { s.npcs.next_band + p.side };
            let id = s.npc_spawn(&self.world, Newcomer { role: p.role, nature: p.nature, level: p.level, band: band, number: i as u8, at: at, indoors: false, yaw: yaw_of(st.angle(p.face)), kit: true });
            if let Some(k) = s.npcs.at(id) {
                let n = &mut s.npcs.list[k];
                n.driver = Driver::Outside;
                if let Some(g) = p.gun {
                    let w = weapon::of_item(Some(g));
                    if n.bag.count(g) == 0 {
                        n.bag.add(g, 1);
                    }
                    n.hands.weapon = w;
                    n.hands.loaded[w as usize] = weapon::def(w).magazine;
                    n.bag.add(weapon::def(w).ammo, weapon::def(w).magazine);
                }
            }
            st.actors.push(Actor { id: id, order: Order::Hold, since: 0.0, way: Vec::new(), k: 0, round: false, sits: None, kept: None, last: (at, st.angle(p.face)) });
            if let Start::Sits(v, seat) = p.start {
                st.sit(&mut s, i, v, seat);
                if st.actors[i].sits.is_none() {
                    return Err(format!("there is no free seat in {} for {}", st.scene.vehicles[v].name, p.name));
                }
            }
        }
        s.npcs.next_band += 100;
        let mut dice = Rng::new(0x5ce9e);
        for i in 0..st.scene.zombies.len() {
            let z = st.scene.zombies[i];
            let at = st.put(&mut self.world, z.at);
            for _ in 0..z.count {
                // (evenly over the round place)
                let far = (dice.next_f32() as f64).sqrt() * z.within * M;
                let turn = dice.next_f32() as f64 * 360.0 * RAD;
                let (x, y) = (at[0] + js_cos(turn) * far, at[1] + js_sin(turn) * far);
                let on = ground_there(&mut self.world, x, y);
                s.foes.spawn(foe::WALKER, x, y, on, dice.next_f32() * 6.28, Mind::Idle, false);
            }
        }
        self.survival = Some(s);
        st.told();
        eprintln!("scene: length {:.3}", st.scene.length); // (tools/film.sh reads it)
        self.stage = Some(st);
        Ok(())
    }

    // At the beginning of a frame: the scene goes on, and the camera is where the world is to be loaded. What is left of the input for the player.
    pub(crate) fn stage_before(&mut self, input: &Input) -> Input {
        let mut st = match self.stage.take() {
            Some(s) => s,
            None => return *input,
        };
        let mut dt = (input.dt as f64).max(0.0).min(0.1);
        if st.hold > 0 {
            if dt > 0.0 {
                st.hold -= 1;
            }
            dt = 0.0;
        }
        st.time += dt;
        if let Some(mut s) = self.survival.take() {
            while st.cue < st.scene.cues.len() && st.scene.cues[st.cue].at <= st.time && st.hold == 0 {
                let c = st.scene.cues[st.cue];
                st.cue += 1;
                st.give(&mut s, &self.world, c.who, c.order);
            }
            for v in 0..st.rollers.len() {
                st.roll_on(&self.world, v, dt);
            }
            for i in 0..st.actors.len() {
                st.drive_person(&mut s, &self.world, i);
            }
            for i in 0..st.actors.len() {
                st.actors[i].last = st.person(Some(&s.npcs), i);
            }
            if !st.played() {
                s.needs = Needs::new(); // whoever is not there does not starve
                s.dead = false;
            }
            self.survival = Some(s);
        }
        st.told();
        let was = st.filming();
        let got = st.camera(self.survival.as_ref().map(|s| &s.npcs), &self.world);
        st.eye = got.map(|g| g.0);
        st.lens = got.map(|g| g.1);
        let mut left = *input;
        if let Some(e) = &st.eye {
            self.char_mode = false;
            self.cam.x = e.at[0];
            self.cam.y = e.at[1];
            self.cam.alt = e.at[2];
            self.alt_cap = self.alt_cap.max(e.at[2]);
            if !st.played() {
                // (the zombies and the sounds are those round the figure, whom nobody sees)
                self.ch.place(e.at[0], e.at[1], 0.0);
                self.ch.z = ground(&self.world, e.at[0], e.at[1]);
            }
            left = Input { keys: 0, dt: input.dt, buttons: 0, dx: 0, dy: 0, wheel: 0 };
        } else if was {
            self.char_mode = true;
            self.snap = true;
        }
        if let Some(s) = self.survival.as_mut() {
            s.npcs.ghost = !st.played() || st.eye.is_some();
        }
        self.stage = Some(st);
        left
    }

    // At its end: the picture is the shot's, whatever the game's own camera has done.
    pub(crate) fn stage_after(&mut self) {
        let e = match self.stage.as_ref().and_then(|s| s.eye) {
            Some(e) => e,
            None => return,
        };
        let along = (e.way[0] * e.way[0] + e.way[1] * e.way[1]).sqrt();
        self.cam.x = e.at[0];
        self.cam.y = e.at[1];
        self.cam.alt = e.at[2];
        self.cam.yaw = atan2(-e.way[0] as f32, -e.way[1] as f32);
        self.cam.pitch = atan2(e.way[2] as f32, along as f32);
        self.cam_pos = Vec3::new(((e.at[0] - self.ox) * 0.01) as f32, (e.at[2] * 0.01) as f32, ((e.at[1] - self.oy) * 0.01) as f32);
        let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.cam.yaw).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), self.cam.pitch));
        self.cam_orient = turn.mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -(e.roll as f32))).normalized();
    }

    pub(crate) fn stage_says(&mut self) {
        let line = match &self.stage {
            Some(s) if s.says && s.time.floor() as i64 > s.said => s.told_line(self),
            _ => return,
        };
        eprintln!("{}", line);
        if let Some(s) = self.stage.as_mut() {
            s.said = s.time.floor() as i64;
        }
    }

    // The vehicles others drive, a shared world's or a scene's.
    pub fn convoy(&self) -> Option<&Convoy> {
        match (&self.led, &self.stage) {
            (Some(l), _) => Some(&l.convoy),
            (None, Some(s)) => Some(&s.convoy),
            _ => None,
        }
    }
}

impl Lens {
    // The angle of the picture from its lower edge to the upper one, radians.
    pub fn fov_y(&self, aspect: f32) -> f32 {
        2.0 * atan2((HALF_FRAME / self.mm) as f32 / aspect.max(0.1), 1.0)
    }
}
