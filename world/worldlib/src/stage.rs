// stage - plays a scene (docs/design/scenes.md): puts its units into the world, gives them their orders at their time, moves the vehicles along their
// paths and holds the camera. Game::update calls it at its beginning and its end; without a scene nothing here runs. People are NPCs
// (survive_npcs.rs) whose buttons are pressed here, but for `fight`; who sits in a vehicle is taken out of their list and kept here. The vehicles
// are a Convoy, which the keepers of cars and aircraft draw as they draw a shared world's. No clock and no dice but fixed ones: the same frames
// give the same film.

use fang::color::Color;
use fang::host::Input;
use fang::math::{atan2, Quat, Vec3};
use fang::rng::Rng;
use survival::breaking;
use survival::foe;
use survival::item::ItemId;
use survival::needs::Needs;
use survival::npcio::{wrap, Controls, POST};
use survival::npcmind::Script;
use survival::senses::Mind;
use survival::weapon;
use worldgen::organic_rng::{js_atan2, js_cos, js_sin};

use crate::bikes;
use crate::boatmodel;
use crate::boats::{self, Boats};
use crate::cardrive::{self, ground_pose, CarState};
use crate::carmodel::{WHEEL_X, WHEEL_Y};
use crate::cars::{self, Smashed};
use crate::convoy::{Convoy, Falling, Rolling};
use crate::crashing::{self, Burst, Knock};
use crate::fleet::{BIKE, BOAT, CAR};
use crate::fleetair::{self, PLANE};
use crate::game::{Game, SEEDS};
use crate::landmarks;
use crate::letters::letters;
use crate::obstacle::{Obstacle, KIND_CAR};
use crate::people::{self, Outfit};
use crate::ruins;
use crate::settle::{self, Block, Field, Pose, Track};
use crate::skydive::{self, Dive, Diving, Pull};
use crate::skies::Skies;
use crate::stagefile::{self, Bit, Focus, Order, Origin, Pace, Scene, Spot, Stand, Start, Who, MARKS};
use crate::stagepath::{between, Path};
use crate::survive::Survival;
use crate::survive_npchands;
use crate::survive_npcs::{self, Driver, Newcomer, Npc, Npcs};
use crate::walker;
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
const LOWEST: f64 = 0.25 * M; // a camera over the ground
const SOFT: f64 = 0.4 * M;
const G: f64 = 9.81 * M;
const STRIKES_AT: f64 = 0.8; // of its reach: so near a blow is struck
const TAU: f64 = 360.0 * RAD;
const WAKE_EVERY: f64 = 0.2; // seconds between two points of a boat's wake,
const WAKE_LASTS: f64 = 6.0; // and how old one gets (as boats.rs has it)
const WAKE_SEEN: f64 = 500.0 * M;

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
    eyes: Order, // what it does on its way (Cue::eyes),
    low: bool,   // and crouched
    since: f64, // the second of the order
    way: Vec<[f64; 3]>, // the points it goes to,
    k: usize,           // and which it is on its way to
    round: bool,        // and from the last to the first
    sits: Option<(usize, u8)>,
    kept: Option<Npc>, // while it sits
    last: ([f64; 3], f64), // where it was seen last: the dead are taken away in the end
    falls: Option<Fall>,   // it has jumped (`kept` has it until it is down)
    glance: Glance,
    smile: (f64, f64, f64, f64), // from, to, since, in how many seconds
}

// The head turned from where the body faces (Order::Glance): from where it was, to the place as it is now.
#[derive(Clone, Copy)]
struct Glance {
    given: bool,
    at: Option<Spot>,
    eyes: f64, // degrees, to the right positive
    since: f64,
    over: f64,
    from: (f64, f64), // the head (radians, left positive) and the eyes when it was given
    is: (f64, f64),
}

const NECK: f64 = 1.9; // radians: how far round a head and chest go

fn eased(since: f64, over: f64, now: f64) -> f64 {
    let t = if over <= 0.0 { 1.0 } else { ((now - since) / over).max(0.0).min(1.0) };
    t * t * (3.0 - 2.0 * t)
}

// A weapon into somebody's bag, with a magazine, and into the hands.
fn arm(n: &mut Npc, what: ItemId, now: bool) {
    let w = weapon::of_item(Some(what));
    let d = weapon::def(w);
    if n.bag.count(what) == 0 {
        n.bag.add(what, 1);
        n.hands.loaded[w as usize] = d.magazine;
        if d.gun {
            n.bag.add(d.ammo, d.magazine);
        }
    }
    if now {
        survive_npchands::takes(n, w);
    }
}

#[derive(Clone, Copy)]
struct Fall {
    dive: Diving,
    open: f64, // metres over the ground
    to: Option<[f64; 3]>,
}

// The hour goes from one to another.
#[derive(Clone, Copy)]
struct Glide {
    from: f64, // the second it begins
    over: f64,
    hour: f64, // then,
    more: f64, // and how many go by
    day: u32,
}

const BELLY: f64 = 0.3; // a wreck's middle over the ground, in what it is on its wheels or skids: those have given way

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
    crashes: bool, // what it touches stops it for good
    drops: Option<f64>, // it has crashed: how fast what is left of it comes down, until it lies on its belly
    wake: Vec<[f64; 4]>, // a boat's, the oldest first: x, y, the age and the speed there
}

// Somebody whom the camera goes with. It takes every bump and every turn of a head as a jolt, so it is led by this: a weight on a
// spring that knows how fast they go, and so does not fall behind.
#[derive(Clone, Copy)]
struct Follow {
    at: [f64; 3],
    v: [f64; 3],
    angle: f64,
    w: f64,
    young: bool, // only its first frame is known, and so not yet how fast it goes and turns
    goes: [f64; 3], // how fast they go, taken over a moment: people stop and start from one step to the next
}

// The spring over `dt` seconds: `to` is where it is drawn at the end of them, `went` how fast that got there, and `to_v` the speed it is to take on.
fn spring(x: &mut f64, v: &mut f64, (to, went): (f64, f64), to_v: f64, stiff: f64, dt: f64) {
    let n = (dt * 240.0).ceil().max(1.0) as usize;
    let h = dt / n as f64;
    for k in 1..(n + 1) {
        let there = to - went * (dt - h * k as f64);
        *v += h * (stiff * stiff * (there - *x) + 2.0 * stiff * (to_v - *v));
        *x += h * *v;
    }
}

const WALLS: f64 = 450.0; // 49 km/h: what a scene's car keeps, however many walls it goes through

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
    marks: Vec<Option<([f64; 2], [f64; 2])>>, // MARKS on this island: where, and the way one arrives
    lacks: Option<&'static str>, // one that a line names and the island has not
    glide: Option<Glide>,
    haste: [f64; 2], // of the clouds: now, and what it goes to
    wake: Option<(Option<usize>, Who)>, // whose wake is drawn in which shot: the water has one
    pub wants: Vec<String>, // for the console, whose host takes them
    pub texts: Vec<Vec<Track>>, // the letters of each text: where each is, from when the text begins
    follows: Vec<(Who, Follow)>, // whom the shot rides with or looks at, their way made steady
    followed: Option<usize>,     // in which shot
    was: Vec<([f64; 3], f64)>,   // people and vehicles as they were a frame ago
    pub struck: Vec<([f64; 3], usize)>, // where a vehicle has crashed, and which
    fixed: Vec<[Option<[f64; 3]>; 3]>, // of each shot what does not move: the camera, what it looks at, and what it pans to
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

    // So many metres from one of the island's places.
    fn beside(&self, k: u8, x: f64, y: f64) -> Option<(f64, f64)> {
        self.marks[k as usize].map(|(at, way)| (at[0] + (way[0] * x - way[1] * y) * M, at[1] + (way[1] * x + way[0] * y) * M))
    }

    // A place of the file that does not move.
    fn put(&mut self, world: &mut World, s: Spot) -> [f64; 3] {
        match s {
            Spot::Mark(k, x, y, up) => {
                let (gx, gy) = match self.beside(k, x, y) {
                    Some(p) => p,
                    None => {
                        self.lacks = self.lacks.or(Some(MARKS[k as usize]));
                        (self.origin[0], self.origin[1])
                    }
                };
                [gx, gy, ground_there(world, gx, gy) + up * M]
            }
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
        if let Some(f) = &a.falls {
            let (at, yaw) = f.dive.shown();
            return (at, js_atan2(-js_cos(yaw as f64), -js_sin(yaw as f64)));
        }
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
            Spot::Mark(k, x, y, up) => {
                let (gx, gy) = self.beside(k, x, y).unwrap_or((self.origin[0], self.origin[1]));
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

    // Who falls: the person, and its number in the convoy's list.
    pub fn jumpers(&self) -> Vec<(&Npc, u16)> {
        let mut out = Vec::new();
        for (i, a) in self.actors.iter().enumerate() {
            if let (Some(_), Some(n)) = (&a.falls, &a.kept) {
                out.push((n, i as u16 + 1));
            }
        }
        out
    }

    // How fast the clouds go now, of their own pace.
    pub fn haste(&self) -> f64 {
        self.haste[0]
    }

    // The wake that is drawn (Game::wake_line): that of the nearest boat under way or swimmer as the shot began.
    pub fn wake_line(&self, game: &Game, out: &mut Vec<[f32; 4]>) -> f32 {
        let place = |x: f64, y: f64| (((x - game.ox) * 0.01) as f32, ((y - game.oy) * 0.01) as f32);
        match self.wake {
            Some((_, Who::Vehicle(v))) => {
                let r = &self.rollers[v];
                let hull = boatmodel::hull(self.scene.vehicles[v].looks[0]);
                let strong = |speed: f64| ((speed / 260.0).min(1.0) as f32).sqrt();
                for p in r.wake.iter() {
                    let (x, z) = place(p[0], p[1]);
                    out.push([x, z, (p[2] / WAKE_LASTS) as f32, strong(p[3])]);
                }
                for along in [hull.stern as f64, 0.35 * hull.bow as f64] {
                    let p = boats::hull_point(r.at[0], r.at[1], r.angle, along, 0.0);
                    let (x, z) = place(p.0, p.1);
                    out.push([x, z, 0.0, strong(r.speed)]);
                }
                hull.half * 0.01
            }
            Some((_, Who::Person(i))) => {
                let n = match game.survival.as_ref().and_then(|s| s.npcs.at(self.actors[i].id).map(|k| &s.npcs.list[k])) {
                    Some(n) if n.swims() => n,
                    _ => return 0.0,
                };
                let (at, angle) = self.person(game.survival.as_ref().map(|s| &s.npcs), i);
                let (x, z) = place(at[0], at[1]);
                let (fx, fz) = (js_cos(angle) as f32, js_sin(angle) as f32);
                let pace = ((flat(n.before.place(), n.feet.place()) / walker::STEP as f64 / 85.0) as f32).max(0.0).min(1.0);
                // (as the player's own)
                for (along, age) in [(-0.25 - 0.9 * pace, 0.55), (-0.12, 0.05), (0.18, 0.0)] {
                    out.push([x + fx * along, z + fz * along, age, 0.35 + 0.45 * pace]);
                }
                0.11
            }
            _ => 0.0,
        }
    }

    fn choose_wake(&mut self, npcs: &Npcs) {
        let shot = self.scene.shot_at(self.time);
        let eye = match &self.eye {
            Some(e) => e.at,
            None => return,
        };
        // (one that makes none any more leaves it to another)
        let still = match self.wake {
            Some((k, _)) if k != shot => false,
            Some((_, Who::Vehicle(v))) => self.rollers[v].wake.len() > 0 || self.rollers[v].speed > 0.0,
            Some((_, Who::Person(i))) => npcs.at(self.actors[i].id).map_or(false, |k| npcs.list[k].swims()),
            _ => false,
        };
        if still {
            return;
        }
        let mut best: Option<(f64, Who)> = None;
        for v in 0..self.rollers.len() {
            let far = flat(self.rollers[v].at, eye);
            if self.scene.vehicles[v].kind == BOAT && self.rollers[v].speed > 25.0 && far < WAKE_SEEN && best.map_or(true, |b| far < b.0) {
                best = Some((far, Who::Vehicle(v)));
            }
        }
        for i in 0..self.actors.len() {
            if let Some(k) = npcs.at(self.actors[i].id) {
                let far = flat(npcs.list[k].place(), eye);
                if npcs.list[k].swims() && far < WAKE_SEEN && best.map_or(true, |b| far < b.0) {
                    best = Some((far, Who::Person(i)));
                }
            }
        }
        self.wake = best.map(|b| (shot, b.1));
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

    // Orders to nobody: the hour, the sky and the console.
    fn give_world(&mut self, s: &mut Survival, skies: &mut Option<Skies>, world: &World, order: Order) {
        match order {
            Order::Time(hour, over) => {
                let now = s.clock.hour;
                let more = hour - now + if hour < now { 24.0 } else { 0.0 };
                self.glide = Some(Glide { from: self.time, over: over, hour: now, more: more, day: s.clock.day });
            }
            Order::Weather(k) => {
                if skies.is_none() {
                    *skies = Some(Skies::new(&world.seed));
                }
                if let Some(sky) = skies.as_mut() {
                    sky.set(&self.scene.words[k]);
                }
            }
            Order::Clouds(pace) => self.haste[1] = pace,
            Order::Hunt(at) => {
                let who = if let Spot::Person(i) = at { self.actors[i].id } else { 0 };
                s.foes_hunt(who, self.now(Some(&s.npcs), world, at, false));
            }
            Order::Do(k) => {
                let mut line = String::new();
                for b in self.scene.commands[k].iter() {
                    match b {
                        Bit::Text(t) => line.push_str(t),
                        Bit::Place(at) => {
                            let p = self.now(Some(&s.npcs), world, *at, false);
                            line.push_str(&format!("{:.0} {:.0}", p[0], p[1]));
                        }
                        Bit::Face(d) => {
                            let turn = (self.angle(*d) / RAD).round();
                            line.push_str(&format!("{:.0}", turn - (turn / 360.0).floor() * 360.0));
                        }
                    }
                }
                self.wants.push(line);
            }
            _ => {}
        }
    }

    // The hour that is on its way to another, and the clouds' haste.
    fn sky_on(&mut self, s: &mut Survival, dt: f64) {
        self.haste[0] += (self.haste[1] - self.haste[0]) * (2.0 * dt).min(1.0);
        if let Some(g) = self.glide {
            let u = if g.over > 0.0 { ((self.time - g.from) / g.over).max(0.0).min(1.0) } else { 1.0 };
            let hour = g.hour + g.more * u * u * (3.0 - 2.0 * u);
            s.clock.day = g.day + (hour / 24.0).floor() as u32;
            s.clock.hour = hour - (hour / 24.0).floor() * 24.0;
            if u >= 1.0 {
                self.glide = None;
            }
        }
    }

    // Out of the aircraft.
    fn jump(&mut self, world: &World, i: usize, open: f64, to: Option<Spot>) {
        let v = match self.actors[i].sits {
            Some((v, _)) if fleetair::is_aircraft(self.scene.vehicles[v].kind) => v,
            _ => return,
        };
        let r = &self.rollers[v];
        let side = 1.6 * M;
        let (c, s) = (js_cos(r.angle), js_sin(r.angle));
        let speed = r.speed / M;
        // (by the door on the left, and with the aircraft's speed)
        let dive = Dive::new(r.at[0] + s * side - c * 1.5 * M, r.at[1] - c * side - s * 1.5 * M, r.at[2] - 1.6 * M, [c * speed, s * speed, -1.0], yaw_of(r.angle));
        let to = to.map(|t| self.now(None, world, t, false));
        let a = &mut self.actors[i];
        a.falls = Some(Fall { dive: Diving::new(dive), open: open, to: to });
        a.sits = None;
        a.order = Order::Hold;
    }

    fn fall_on(&mut self, s: &mut Survival, world: &World, i: usize, dt: f64) {
        let mut f = match self.actors[i].falls {
            Some(f) => f,
            None => return,
        };
        let d = f.dive.now;
        let high = (d.z - ground(world, d.x, d.y)) / M;
        let mut p = Pull::nothing(d.yaw);
        p.open = d.state == skydive::FALLS && high < f.open;
        if let Some(to) = f.to {
            p.yaw = yaw_to([d.x, d.y, 0.0], to);
            let turn = wrap(p.yaw - d.yaw);
            p.aside = if turn > 0.08 { -1 } else if turn < -0.08 { 1 } else { 0 };
        }
        if d.state == skydive::GLIDES && high < 5.0 {
            p.ahead = -1; // the flare
        }
        let down = f.dive.advance(world, &p, dt as f32);
        self.actors[i].falls = Some(f);
        if let Some(l) = down {
            self.actors[i].falls = None;
            if let Some(mut n) = self.actors[i].kept.take() {
                n.put([l.x, l.y, l.z], l.yaw);
                n.before = n.feet;
                n.going.stop();
                s.npcs.list.push(n);
            }
            let (order, eyes, low) = (self.actors[i].order, self.actors[i].eyes, self.actors[i].low);
            if order != Order::Hold {
                self.give(s, world, Who::Person(i), order, eyes, low); // what it was told in the air
            }
        }
    }

    fn give(&mut self, s: &mut Survival, world: &World, who: Who, order: Order, eyes: Order, low: bool) {
        if let (Who::Person(i), Order::Jump(open, to)) = (who, order) {
            self.jump(world, i, open, to);
            return;
        }
        let i = match who {
            Who::World => return,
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
                    Order::Crash => r.crashes = true,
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
            Order::Glance(at, eyes_too, over) => {
                let g = &mut self.actors[i].glance;
                let from = g.is;
                *g = Glance { given: true, at: at, eyes: eyes_too, since: self.time, over: over, from: from, is: from };
                return; // (and goes on with what it does)
            }
            Order::Smile(k, over) => {
                let is = self.smile_of(i);
                self.actors[i].smile = (is, k, self.time, over);
                return;
            }
            Order::Draw(what) => {
                if let Some(k) = s.npcs.at(self.actors[i].id) {
                    arm(&mut s.npcs.list[k], what, true);
                }
                return;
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
        a.eyes = eyes;
        a.low = low;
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

    fn smile_of(&self, i: usize) -> f64 {
        let (from, to, since, over) = self.actors[i].smile;
        from + (to - from) * eased(since, over, self.time)
    }

    // Its head and face, as the glances and smiles have them now.
    fn wear_mien(&mut self, s: &mut Survival, world: &World, i: usize) {
        let k = match s.npcs.at(self.actors[i].id) {
            Some(k) => k,
            None => return,
        };
        let smile = self.smile_of(i);
        let g = self.actors[i].glance;
        if g.given {
            let (mut head, mut eyes) = (0.0, 0.0);
            if let Some(at) = g.at {
                let to = self.now(Some(&s.npcs), world, at, false);
                let n = &s.npcs.list[k];
                let off = wrap(yaw_to(n.place(), to) - n.look) as f64;
                head = (off + g.eyes * RAD).max(-NECK).min(NECK);
                eyes = -g.eyes; // to the left positive
            }
            let t = eased(g.since, g.over, self.time);
            self.actors[i].glance.is = (g.from.0 + (head - g.from.0) * t, g.from.1 + (eyes - g.from.1) * t);
        }
        let is = self.actors[i].glance.is;
        let n = &mut s.npcs.list[k];
        n.mien.turn = if n.dead { 0.0 } else { is.0 as f32 };
        n.mien.held = g.given;
        n.mien.eyes = (is.1 / 25.0 * people::EYES as f64).round().max(-(people::EYES as f64)).min(people::EYES as f64) as i8;
        n.mien.smile = (smile * people::SMILES as f64).round() as u8;
    }

    // What a person presses in the steps of this frame.
    fn drive_person(&mut self, s: &mut Survival, world: &World, i: usize) {
        let order = self.actors[i].order;
        if self.actors[i].falls.is_some() {
            return;
        }
        if let Some((v, _)) = self.actors[i].sits {
            // whoever has something to do on foot gets out, as soon as the vehicle stands
            let r = &self.rollers[v];
            let under_way = r.want > 0.0 && r.path.map_or(false, |p| self.paths[p].closed || r.through || r.s < self.paths[p].length());
            let stands = !under_way && r.speed < 0.3 * M && has_round(world, r.at[0], r.at[1]) && r.at[2] - r.gear - ground(world, r.at[0], r.at[1]) < 1.2 * M;
            let on_foot = matches!(order, Order::Leave | Order::To(..) | Order::Along(..) | Order::Strike(_) | Order::Fight) || matches!(order, Order::Board(w, _) if w != v);
            if stands && on_foot {
                self.get_out(s, world, i);
                let (eyes, low) = (self.actors[i].eyes, self.actors[i].low);
                self.give(s, world, Who::Person(i), if order == Order::Leave { Order::Hold } else { order }, eyes, low);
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
                if self.free_seat(v).is_none() {
                    eprintln!("scene: {:.1}: there is no free seat in {} for {}", self.time, self.scene.vehicles[v].name, self.scene.people[i].name);
                    self.actors[i].order = Order::Hold;
                    return;
                }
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
            Order::Strike(at) => {
                look = self.mark(s, world, here, at);
                let w = weapon::def(s.npcs.list[k].hands.weapon);
                let reach = if w.gun { 0.8 * M } else { w.reach * STRIKES_AT };
                if let Some(to) = look {
                    if flat(here, to) > reach {
                        pace = Some(Pace::Run);
                        goal = Some([to[0], to[1], ground(world, to[0], to[1])]);
                    }
                }
            }
            Order::Reload => c.reload = self.time - self.actors[i].since < 0.5,
            _ => {}
        }
        // what it looks at and shoots at: all it does, or on its way
        let hands = if self.actors[i].eyes != Order::Hold { self.actors[i].eyes } else { order };
        match hands {
            Order::Face(at) => look = self.mark(s, world, here, at),
            Order::Aim(at) | Order::Fire(at, _) => {
                look = self.mark(s, world, here, at);
                c.aim = look.is_some();
            }
            _ => {}
        }
        c.sneak = self.actors[i].low;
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
        let fires = match hands {
            Order::Fire(_, seconds) => self.time - self.actors[i].since < seconds,
            Order::Strike(_) => goal.is_none(),
            _ => false,
        };
        let tough = self.scene.people[i].tough;
        let n = &mut s.npcs.list[k];
        if tough {
            n.needs = Needs::new();
        }
        n.needs.stamina = 100.0;
        n.strolls = pace == Some(Pace::Walk);
        let mut level = 0.0f32;
        if let Some(to) = goal {
            n.going.go_to(survive_npcs::Spot { what: POST, id: 1, at: to, worth: 1.0, side: 0 });
            // the way the planner has found, or straight on while it has none
            // (nor does it look for one with its eyes on a mark: who backs off slowly would seem to be stuck, and step aside)
            let planned = hands == order && !n.going.lost && !n.going.there && n.going.left > 0.0 && (n.going.next[0] != 0.0 || n.going.next[1] != 0.0);
            let next = if planned && flat(here, [n.going.next[0], n.going.next[1], 0.0]) > 1.0 { [n.going.next[0], n.going.next[1], here[2]] } else { to };
            let turn = wrap(yaw_to(here, next) - n.look);
            if look.is_some() && hands != order {
                // its legs go there, and its eyes stay on the mark (below)
                c.walk(turn, 1.0);
            } else {
                c.turn = (turn * 0.35).max(-0.22).min(0.22);
                c.ahead = if turn.abs() < 1.0 { 1.0 } else { 0.0 };
            }
            c.sprint = pace == Some(Pace::Sprint);
            c.sneak = pace == Some(Pace::Sneak);
        } else {
            n.going.stop();
        }
        if let Some(at) = look.filter(|_| goal.is_none() || !matches!(order, Order::Strike(_))) {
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
            let (gains, loses) = if air { (6.0 * M, 5.0 * M) } else if kind == CAR { (3.2 * M, 4.5 * M) } else { (1.6 * M, 1.8 * M) };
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
            } else if kind == BIKE {
                let (steer, lean) = bikes::round_a_bend(r.speed, bend);
                r.steer += (steer - r.steer) * (8.0 * dt).min(1.0);
                r.roll += (lean - r.roll) * (4.0 * dt).min(1.0);
            } else {
                let steer = (-bend * 2.6 * M / 0.5).max(-1.0).min(1.0);
                r.steer += (steer - r.steer) * (8.0 * dt).min(1.0);
            }
        }
        if kind == BOAT {
            self.sail_on(world, v, dt);
            return;
        }
        if kind == BIKE && has_round(world, r.at[0], r.at[1]) {
            r.at[2] = world.footing(r.at[0], r.at[1]);
            return;
        }
        if kind == CAR && has_round(world, r.at[0], r.at[1]) {
            let (z, pitch, roll) = ground_pose(world, &CarState::at(r.at[0], r.at[1], r.angle), WHEEL_X, WHEEL_Y);
            r.at[2] = z;
            r.pitch = pitch;
            r.roll = roll;
        }
    }

    // What of a boat is not its way: the water under it, the oars (its pitch), how hard it works (its roll; both as fleetboat::told) and the wake.
    fn sail_on(&mut self, world: &World, v: usize, dt: f64) {
        let rows = self.scene.vehicles[v].looks[0] == boatmodel::ROW;
        let stern = boatmodel::hull(self.scene.vehicles[v].looks[0]).stern as f64;
        let r = &mut self.rollers[v];
        if has_round(world, r.at[0], r.at[1]) {
            r.at[2] = world.water(r.at[0], r.at[1]);
        }
        let works = if r.speed > 1.0 && !r.slows { 1.0 } else { 0.0 };
        r.engine += (works - r.engine).max(-1.5 * dt).min(1.5 * dt);
        r.roll = r.engine * 0.25 * TAU;
        if rows && (works > 0.0 || r.pitch.abs() > 0.1) {
            r.pitch += dt * TAU / boats::STROKE_SECONDS;
            if r.pitch > 0.5 * TAU {
                r.pitch -= TAU;
            }
        }
        for p in r.wake.iter_mut() {
            p[2] += dt;
        }
        r.wake.retain(|p| p[2] < WAKE_LASTS);
        if dt > 0.0 && r.speed > 25.0 && r.wake.last().map_or(true, |p| p[2] >= WAKE_EVERY) {
            let p = boats::hull_point(r.at[0], r.at[1], r.angle, stern, 0.0);
            r.wake.push([p.0, p.1, 0.0, r.speed]);
        }
    }

    fn told(&mut self) {
        self.convoy.falling.clear();
        for (i, a) in self.actors.iter().enumerate() {
            if let Some(f) = &a.falls {
                let (at, yaw) = f.dive.shown();
                let (b, n, t) = (&f.dive.before, &f.dive.now, f.dive.between());
                let mix = |a: f32, b: f32| a + (b - a) * t;
                self.convoy.falling.push(Falling { who: i as u16 + 1, x: at[0], y: at[1], z: at[2], yaw: yaw as f64, tip: mix(b.tip, n.tip), turn: mix(b.turn, n.turn), open: mix(b.open, n.open), brakes: mix(b.brakes, n.brakes) });
            }
        }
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
            Who::World => ([self.origin[0], self.origin[1], 0.0], 0.0),
            Who::Person(i) => self.person(npcs, i),
            Who::Vehicle(i) => (self.rollers[i].at, self.rollers[i].angle),
        }
    }

    // The steady ways of those whom the shot has to do with; at its beginning they are where they are.
    fn follow(&mut self, npcs: Option<&Npcs>, dt: f64) {
        let people = self.actors.len();
        let mut now: Vec<([f64; 3], f64)> = Vec::new();
        for i in 0..people {
            now.push(self.person(npcs, i));
        }
        for r in self.rollers.iter() {
            now.push((r.at, r.angle));
        }
        let nth = self.scene.shot_at(self.time);
        if nth != self.followed || dt <= 0.0 {
            self.follows.clear();
        }
        if let Some(shot) = nth.map(|k| self.scene.shots[k]) {
            let mut whos: Vec<Who> = Vec::new();
            if let Stand::Ride(who, _) = shot.stand {
                whos.push(who);
            }
            let stand = if let Stand::Still(s) = shot.stand { Some(s) } else { None };
            for s in [stand, shot.look, shot.pans].iter() {
                match s {
                    Some(Spot::Person(i)) => whos.push(Who::Person(*i)),
                    Some(Spot::Vehicle(i)) => whos.push(Who::Vehicle(*i)),
                    _ => {}
                }
            }
            for (n, who) in whos.iter().enumerate() {
                if whos[..n].contains(who) {
                    continue; // (ridden with and looked at: one spring)
                }
                // (who sits in something goes as that does)
                let k = match who {
                    Who::Person(i) => self.actors[*i].sits.map_or(*i, |s| people + s.0),
                    Who::Vehicle(i) => people + *i,
                    Who::World => continue,
                };
                let (to, angle) = now[k];
                let v = match self.was.get(k) {
                    Some(b) if dt > 0.0 => [(to[0] - b.0[0]) / dt, (to[1] - b.0[1]) / dt, (to[2] - b.0[2]) / dt],
                    _ => [0.0; 3],
                };
                let wheels = k >= people;
                let flies = if wheels { fleetair::is_aircraft(self.scene.vehicles[k - people].kind) } else { self.actors[k].falls.is_some() };
                match self.follows.iter_mut().position(|f| f.0 == *who) {
                    None => self.follows.push((*who, Follow { at: to, v: v, angle: angle, w: 0.0, young: true, goes: v })),
                    Some(j) if dt > 0.0 && nth == self.followed => {
                        let f = &mut self.follows[j].1;
                        for c in 0..3 {
                            if f.young {
                                (f.at[c], f.v[c], f.goes[c]) = (to[c], v[c], v[c]);
                                continue;
                            }
                            // (a car that breaks a fence loses speed from one step to the next)
                            f.goes[c] += (v[c] - f.goes[c]) * (if wheels { 12.0 } else { 4.0 } * dt).min(1.0);
                            let stiff = if c < 2 { if wheels { 9.0 } else { 5.0 } } else if flies { 8.0 } else { 2.5 };
                            spring(&mut f.at[c], &mut f.v[c], (to[c], v[c]), f.goes[c], stiff, dt);
                        }
                        // (the shorter way round; a vehicle turns as its way does, a person when it likes)
                        let turn = |d: f64| d - (d / TAU + 0.5).floor() * TAU;
                        let goal = f.angle + turn(angle - f.angle);
                        let pace = if wheels { self.was.get(k).map_or(0.0, |b| turn(angle - b.1) / dt) } else { 0.0 };
                        if f.young && wheels {
                            f.angle = goal;
                            f.w = pace;
                        }
                        f.young = false;
                        spring(&mut f.angle, &mut f.w, (goal, pace), pace, if wheels { 6.0 } else { 3.0 }, dt);
                    }
                    _ => {}
                }
            }
        }
        self.followed = nth;
        self.was = now;
    }

    // What stands round a place that is loaded: houses, and what a car goes through. For whoever writes a scene.
    pub fn things(&self, world: &mut World, x: f64, y: f64, reach: f64) -> Vec<String> {
        let at = self.xy(x, y);
        let mut near: Vec<Obstacle> = Vec::new();
        world.obstacles_near(at.0, at.1, reach * M, &mut near);
        let mut out = Vec::new();
        for o in near.iter() {
            let what = if o.house { "house" } else if cardrive::breaks(o) { if o.is_box() { "fence or bench" } else { "post" } } else if cardrive::is_lamp(o) { "lamp" } else if cardrive::is_heavy(o) { "young tree or shed" } else if o.is_box() { "other box" } else { "trunk or pole" };
            let what = match if o.house { world.house_near(o.x, o.y, 200.0).and_then(|h| ruins::stuff_of(&h)) } else { None } {
                Some(breaking::SIDING) => "wooden house",
                Some(breaking::BRICK) => "brick house",
                Some(breaking::RENDER) => "rendered house",
                _ => what,
            };
            let p = self.local([o.x, o.y, 0.0]);
            let turn = js_atan2(self.axis[0] * o.uy - self.axis[1] * o.ux, self.axis[0] * o.ux + self.axis[1] * o.uy) / RAD;
            out.push(format!("{} at {:.1} {:.1} face {:.0}, {:.1} by {:.1} m, {:.1} high", what, p.0, p.1, turn, o.hu * 2.0 / M, o.hv * 2.0 / M, (o.top - o.z0) / M));
        }
        out
    }

    // Where the camera is, and which way it looks.
    pub fn picture(&self) -> Option<([f64; 3], [f64; 3])> {
        self.eye.map(|e| (e.at, e.way))
    }

    // A camera's path is told by a few points, and between them the ground may be higher: it is lifted there, softly, so that it keeps
    // over half of the height over the ground that its points have.
    fn clear_ground(&mut self, world: &mut World, p: usize) {
        let path = &self.paths[p];
        let long = path.length();
        if long < 1.0 {
            return;
        }
        let n = (long / (long / 1500.0).max(0.25 * M).min(10.0 * M)).ceil().max(2.0) as usize;
        let mut ups: Vec<(f64, f64)> = Vec::new();
        for s in path.knots() {
            let q = path.at(s);
            ups.push((s, q[2] - ground_there(world, q[0], q[1])));
        }
        let mut need: Vec<f64> = Vec::new();
        let mut k = 0;
        for i in 0..(n + 1) {
            let s = long * i as f64 / n as f64;
            while k + 2 < ups.len() && s > ups[k + 1].0 {
                k += 1;
            }
            let (a, b) = (ups[k], ups[(k + 1).min(ups.len() - 1)]);
            let part = if b.0 > a.0 { ((s - a.0) / (b.0 - a.0)).max(0.0).min(1.0) } else { 0.0 };
            let q = path.at(s);
            need.push((ground_there(world, q[0], q[1]) + ((a.1 + (b.1 - a.1) * part) * 0.6).max(LOWEST) - q[2]).max(0.0));
        }
        if !need.iter().any(|l| *l > 0.0) {
            return;
        }
        // the highest within reach, and that evened out twice over half as far: nowhere less than what is needed
        let half = (n / 80).max(2);
        let reach = |i: usize, w: usize| (i.saturating_sub(w), (i + w).min(n));
        let mut lift: Vec<f64> = Vec::new();
        for i in 0..(n + 1) {
            let (a, b) = reach(i, 2 * half);
            lift.push(need[a..(b + 1)].iter().fold(0.0, |m: f64, l| m.max(*l)));
        }
        for _ in 0..2 {
            let from = lift.clone();
            for i in 0..(n + 1) {
                let mut sum = 0.0;
                for j in 0..(2 * half + 1) {
                    sum += from[(i + j).saturating_sub(half).min(n)];
                }
                lift[i] = sum / (2 * half + 1) as f64;
            }
        }
        let most = lift.iter().fold(0.0, |m: f64, l| m.max(*l));
        eprintln!("scene: the camera's path {} is lifted by up to {:.1} m to stay over the ground", self.scene.paths[p].name, most / M);
        self.paths[p] = self.paths[p].raised(&lift);
    }

    // The letters of a text: on one line, each on the ground, or let go above it.
    fn set_letters(&self, world: &mut World, i: usize, at: [f64; 3], angle: f64, up: f64) -> Vec<Track> {
        let t = &self.scene.texts[i];
        let high = t.high * M;
        let front = [js_cos(angle), 0.0, js_sin(angle)];
        let right = [front[2], 0.0, -front[0]];
        let mut blocks: Vec<Block> = Vec::new();
        for l in letters(&t.text, (t.deep / t.high) as f32, Color::WHITE, Color::WHITE).iter() {
            let across = l.mid[0] as f64 * high;
            let half = [l.half[0] as f64 * high, l.half[1] as f64 * high, l.half[2] as f64 * high];
            // (its foot is where its box begins; what hangs above the line, as an apostrophe does, stays up there)
            let foot = [at[0] + right[0] * across, at[2] + (l.mid[1] as f64) * high - half[1], at[1] + right[2] * across];
            blocks.push(Block { foot: foot, half: half, right: right, front: front });
        }
        if blocks.is_empty() {
            return Vec::new();
        }
        let level = |b: &Block| Pose { at: [b.foot[0], b.foot[1] + b.half[1], b.foot[2]], turn: settle::turn_of([b.right, [0.0, 1.0, 0.0], b.front]) };
        if t.drop == 0.0 && (t.level || up != 0.0) {
            return blocks.iter().map(|b| Track { starts: 0.0, poses: vec![level(b)] }).collect();
        }
        let wide = blocks.iter().map(|b| ((b.foot[0] - at[0]) * right[0] + (b.foot[2] - at[1]) * right[2]).abs() + b.half[0]).fold(0.0, f64::max);
        let reach = wide + if t.drop > 0.0 { 3.0 * high + t.drop * M * 0.5 } else { high };
        let field = Field::new([at[0], at[1]], reach, high * 0.12, &mut |x, y| ground_there(world, x, y));
        if t.drop > 0.0 {
            let drop = settle::drop(&blocks, &field, t.drop * M, t.loose * RAD * 0.5, 0.14, G, 0x7e47 + i as u32);
            return drop;
        }
        blocks
            .iter()
            .map(|b| {
                let mut p = settle::stand(b, &field);
                p.at[1] += (b.foot[1] - at[2]).max(0.0);
                Track { starts: 0.0, poses: vec![p] }
            })
            .collect()
    }

    // A car goes through fences, benches, lamps and young trees as a driven one does; an aircraft that is told to crash does so at the first
    // thing it touches.
    fn runs_into(&mut self, s: &mut Survival, world: &mut World, v: usize, dt: f64) {
        let kind = self.scene.vehicles[v].kind;
        let r = &mut self.rollers[v];
        if let (Some(fast), true) = (r.drops, dt > 0.0) {
            let lies = ground(world, r.at[0], r.at[1]) + BELLY * r.gear;
            let fast = fast + 9.81 * M * dt;
            r.at[2] = (r.at[2] - fast * dt).max(lies.min(r.at[2]));
            r.drops = if r.at[2] > lies { Some(fast) } else { None };
        }
        if dt <= 0.0 || r.speed <= 0.0 || !has_round(world, r.at[0], r.at[1]) {
            return;
        }
        let mut near: Vec<Obstacle> = Vec::new();
        if kind == CAR {
            let bushes = world.car_flattens(&CarState { speed: r.speed, ..CarState::at(r.at[0], r.at[1], r.angle) });
            s.brushed(world, &bushes, r.angle, r.speed);
        }
        if kind == CAR && r.speed >= cardrive::SMASH_FROM {
            let far = r.speed * dt * 1.5 + 4.0;
            let next = CarState { speed: r.speed, ..CarState::at(r.at[0] + js_cos(r.angle) * far, r.at[1] + js_sin(r.angle) * far, r.angle) };
            world.obstacles_near(next.x, next.y, 160.0, &mut near);
            for o in near.iter() {
                if r.speed >= survival::crash::FROM && cardrive::hits_obstacle(&next, o) {
                    s.pump_struck(world, o, 0);
                }
            }
            let mut smashed: Vec<Smashed> = Vec::new();
            let mut trees: Vec<Obstacle> = Vec::new();
            let at = cars::in_the_way(&next, r.speed > cardrive::LAMP_FROM, &near, &mut smashed, &mut trees);
            for t in smashed.iter() {
                world.thrown(&t.o, js_cos(r.angle), js_sin(r.angle));
            }
            if at.len() > 0 && world.break_things(&at) {
                for t in smashed.iter() {
                    s.planks(world, t, r.angle, r.speed, r.at[2]);
                    r.speed *= cardrive::SMASH_KEEPS;
                }
            }
            // trees fall to the side, and the walls of a house that is open break as they do before a car that is driven
            let mut felled: Vec<Smashed> = Vec::new();
            for o in trees.iter() {
                let weight = survival::crash::weight(self.scene.vehicles[v].looks[0]);
                if let Some(keeps) = cars::fell(world, o, (r.at[0], r.at[1]), (js_cos(r.angle), js_sin(r.angle)), r.speed, weight, &mut felled) {
                    r.speed *= keeps;
                }
            }
            for t in felled.iter() {
                s.planks(world, t, r.angle, r.speed, r.at[2]);
            }
            let car = CarState { speed: r.speed, ..CarState::at(r.at[0], r.at[1], r.angle) };
            let mut knocks: Vec<Knock> = Vec::new();
            match crashing::burst(world, &car, self.scene.vehicles[v].looks[0], r.at[2], dt, &[], &mut knocks) {
                // (never so slow that the next wall would not break)
                Burst::Through(speed) => r.speed = speed.max(r.speed * 0.85).max(r.speed.min(WALLS)),
                Burst::Holds(mut wears) => {
                    // (it cannot stop where its path goes on: what would hold gives way too)
                    for k in wears.iter_mut() {
                        k.part = crashing::ALL;
                    }
                    crashing::wear(world, &wears, &mut knocks);
                    r.speed = (r.speed * 0.85).max(r.speed.min(WALLS));
                }
                Burst::Clear => {}
            }
            s.knocked(world, &knocks);
        }
        let r = &self.rollers[v];
        if kind == CAR && r.speed > foe::CAR_MIN_HIT {
            s.foes_struck((r.at[0], r.at[1], r.at[2] - r.gear), (js_cos(r.angle), js_sin(r.angle)), r.speed);
        }
        let r = &mut self.rollers[v];
        if fleetair::is_aircraft(kind) && r.crashes {
            // its nose, its middle and the ends of its wings
            let (c, n) = (js_cos(r.angle), js_sin(r.angle));
            let points = if kind == PLANE { [(5.0, 0.0), (0.0, 0.0), (1.0, 6.0), (1.0, -6.0)] } else { [(3.0, 0.0), (0.0, 0.0), (0.5, 1.5), (0.5, -1.5)] };
            world.obstacles_near(r.at[0], r.at[1], 500.0, &mut near);
            // in the air its skids or wheels come down first: they hang under its middle, and lower where it leans
            let low = r.at[2] - r.gear * (js_cos(r.pitch) * js_cos(r.roll)).max(0.0) - (js_sin(r.pitch).abs() * 1.5 + js_sin(r.roll).abs()) * M;
            let down = r.high && low < ground(world, r.at[0], r.at[1]);
            for (ahead, side) in points.iter() {
                let (x, y) = (r.at[0] + (c * ahead - n * side) * M, r.at[1] + (n * ahead + c * side) * M);
                let z = r.at[2] + js_sin(r.pitch) * ahead * M;
                let struck = down || z < ground(world, x, y) || near.iter().any(|o| {
                    let (dx, dy) = (x - o.x, y - o.y);
                    let (a, b) = (dx * o.ux + dy * o.uy, dy * o.ux - dx * o.uy);
                    let within = if o.is_box() { a.abs() < o.hu && b.abs() < o.hv } else { a * a + b * b < o.hu * o.hu };
                    within && z > o.z0 && z < o.top + o.rise * 0.5
                });
                if struck {
                    let mut wing = Obstacle::new(KIND_CAR);
                    (wing.x, wing.y, wing.ux, wing.uy, wing.hu) = (x, y, -n, c, 4.0 * M);
                    let t = Smashed { o: wing, stuff: breaking::CAR };
                    for _ in 0..4 {
                        s.planks(world, &t, r.angle, r.speed * 0.4, z);
                    }
                    s.blast(world, survival::blast::CRASH, [x, y, z], 0);
                    self.struck.push(([x, y, z], v));
                    r.path = None;
                    r.speed = 0.0;
                    r.high = false;
                    r.crashes = false;
                    r.drops = Some(0.0);
                    break;
                }
            }
        }
    }

    fn camera(&self, npcs: Option<&Npcs>, world: &World) -> Option<(Eye, Lens)> {
        let nth = self.scene.shot_at(self.time)?;
        let shot = &self.scene.shots[nth];
        // where a place is: once for all if it stays where it is, and of who is followed the steady way
        let place = |s: Spot, fixed: Option<[f64; 3]>, body: bool| {
            if let Some(p) = fixed {
                return p;
            }
            let who = match s {
                Spot::Person(i) => Who::Person(i),
                Spot::Vehicle(i) => Who::Vehicle(i),
                _ => return self.now(npcs, world, s, body),
            };
            match self.follows.iter().find(|f| f.0 == who) {
                Some((_, f)) => {
                    let raw = self.frame_of(npcs, who).0;
                    let p = self.now(npcs, world, s, body);
                    [f.at[0], f.at[1], f.at[2] + p[2] - raw[2]]
                }
                None => self.now(npcs, world, s, body),
            }
        };
        let u = ((self.time - shot.from) / (shot.to - shot.from)).max(0.0).min(1.0);
        let u = if shot.ease { u * u * (3.0 - 2.0 * u) } else { u };
        let mut roll = shot.roll * RAD;
        let (at, ahead) = match shot.stand {
            Stand::Still(s) => (place(s, self.fixed[nth][0], false), [self.axis[0], self.axis[1], 0.0]),
            Stand::On(p) => {
                let s = u * self.paths[p].length();
                if shot.bank > 0.0 {
                    // (looked at over a second of the way, so that it comes and goes softly)
                    let v = self.paths[p].length() / (shot.to - shot.from);
                    let (a, b) = (self.paths[p].way(s - 0.5 * v, 0.5 * v), self.paths[p].way(s + 0.5 * v, 0.5 * v));
                    let turn = js_atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
                    roll += js_atan2(v * turn, G).max(-0.7).min(0.7) * shot.bank;
                }
                let pace = self.paths[p].length() / (shot.to - shot.from);
                (self.paths[p].at(s), self.paths[p].way(s, (0.25 * pace).max(2.0 * M)))
            }
            Stand::Ride(who, off) => {
                let (at, angle) = self.follows.iter().find(|f| f.0 == who).map_or(self.frame_of(npcs, who), |f| (f.1.at, f.1.angle));
                let (c, s) = (js_cos(angle), js_sin(angle));
                let mut p = [at[0] + (c * off[0] - s * off[1]) * M, at[1] + (s * off[0] + c * off[1]) * M, at[2] + off[2] * M];
                // (it comes to the ground ever more slowly, and never into it)
                let floor = ground(world, p[0], p[1]) + LOWEST;
                let over = p[2] - floor;
                if over < SOFT {
                    p[2] = floor + SOFT * (((over - SOFT) / SOFT) as f32).exp() as f64;
                }
                (p, [c, s, 0.0])
            }
        };
        let mut seen = shot.look.map(|s| place(s, self.fixed[nth][1], true));
        if let (Some(a), Some(to)) = (seen, shot.pans) {
            seen = Some(between(a, place(to, self.fixed[nth][2], true), u));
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
                let p = place(s, None, true);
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
        if shot.tilt != 0.0 {
            let flat = (way[0] * way[0] + way[1] * way[1]).sqrt().max(1.0e-6);
            let up = js_atan2(way[2], flat) + shot.tilt * RAD;
            let whole = (flat * flat + way[2] * way[2]).sqrt();
            let k = whole * js_cos(up) / flat;
            way = [way[0] * k, way[1] * k, whole * js_sin(up)];
        }
        if shot.shake > 0.0 {
            // a hand's: slow and a little quicker, never the same twice in a minute
            let k = shot.shake * 0.0022 * (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
            let wave = |a: f64, b: f64, c: f64| js_sin(self.time * a + c) + 0.6 * js_sin(self.time * b + c * 2.7) + 0.3 * js_sin(self.time * (a + b) * 1.7 + c);
            let flat = (way[0] * way[0] + way[1] * way[1]).sqrt().max(1.0e-6);
            let side = wave(1.31, 2.93, 0.4) * k;
            way = [way[0] - way[1] / flat * side, way[1] + way[0] / flat * side, way[2] + wave(1.07, 3.41, 2.1) * k];
        }
        Some((Eye { at: at, way: way, roll: roll }, Lens { mm: mm, blur: blur, focus: sharp_mm / 1000.0 * M }))
    }

    // A place of the world in metres of the scene.
    fn local(&self, p: [f64; 3]) -> (f64, f64) {
        let (x, y) = ((p[0] - self.origin[0]) / M, (p[1] - self.origin[1]) / M);
        (self.axis[0] * x + self.axis[1] * y, self.axis[0] * y - self.axis[1] * x)
    }

    // One line of where everybody is, for a check and for FANG_SCENE_LOG=1.
    pub fn told_line(&self, game: &Game) -> String {
        let npcs = game.survival.as_ref().map(|s| &s.npcs);
        let mut out = format!("scene: {:.2}", self.time);
        let local = |p: [f64; 3]| self.local(p);
        for i in 0..self.actors.len() {
            let p = local(self.person(npcs, i).0);
            let a = &self.actors[i];
            let state = if let Some(f) = &a.falls { if f.dive.now.open > 0.0 { " under its canopy".to_string() } else { " falls".to_string() } } else { match (a.sits, npcs.and_then(|l| l.at(a.id).map(|k| l.list[k].dead))) {
                (Some((v, k)), _) => format!(" in {} seat {}", self.scene.vehicles[v].name, k),
                (None, Some(false)) => String::new(),
                (None, Some(true)) => " dead".to_string(),
                (None, None) => " gone".to_string(),
            } };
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

    // One of MARKS: its place and the way one looks who arrives there.
    fn mark_at(&mut self, k: usize, middle: (f64, f64)) -> Option<([f64; 2], [f64; 2])> {
        let off = |t: &(f64, f64, f64)| (t.1 - middle.0) * (t.1 - middle.0) + (t.2 - middle.1) * (t.2 - middle.1);
        match MARKS[k] {
            "airfield" => self.world.airfield_near(middle.0, middle.1).map(|af| ([af.cx, af.cy], [af.dx, af.dy])),
            "town" => self.towns_near().iter().min_by(|a, b| off(a).partial_cmp(&off(b)).unwrap_or(std::cmp::Ordering::Equal)).map(|t| ([t.1, t.2], [1.0, 0.0])),
            "middle" => Some(([middle.0, middle.1], [1.0, 0.0])),
            word => {
                let net = self.world.cache.laid(&self.world.seed)?;
                landmarks::named(net).iter().find(|n| n.word == word).map(|n| {
                    let yaw = n.before.2 as f64;
                    ([n.before.0, n.before.1], [-js_sin(yaw), -js_cos(yaw)])
                })
            }
        }
    }

    // Puts everybody of the scene in place. Last, when survival is on.
    pub fn begin_stage(&mut self, scene: Scene) -> Result<(), String> {
        let hold = std::env::var("FANG_SCENE_HOLD").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(HELD);
        // (the middle of the island; in the world without end, where a game begins)
        let start = self.at();
        let middle = if scene.island.is_some() { (0.0, 0.0) } else { (start.0, start.1) };
        let mut marks = Vec::new();
        for k in 0..MARKS.len() {
            marks.push(self.mark_at(k, middle));
        }
        let (origin, mut axis) = match scene.origin {
            Origin::Mark(k) => match marks[k as usize] {
                Some(m) => m,
                None => return Err(format!("this island has no {} for `origin {}`", MARKS[k as usize], MARKS[k as usize])),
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
            marks: marks,
            lacks: None,
            glide: None,
            haste: [1.0; 2],
            wake: None,
            wants: Vec::new(),
            texts: Vec::new(),
            follows: Vec::new(),
            followed: None,
            was: Vec::new(),
            struck: Vec::new(),
            fixed: Vec::new(),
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
        for i in 0..st.scene.texts.len() {
            let (at, face) = (st.scene.texts[i].at, st.scene.texts[i].face);
            let p = st.put(&mut self.world, at);
            let a = st.angle(face);
            let up = match at {
                Spot::At(_, _, up) => up,
                Spot::Mark(_, _, _, up) => up,
                _ => 0.0,
            };
            let set = st.set_letters(&mut self.world, i, p, a, up);
            st.texts.push(set);
        }
        for i in 0..st.scene.shots.len() {
            let shot = st.scene.shots[i];
            if let Stand::On(p) = shot.stand {
                if !st.scene.shots[..i].iter().any(|s| s.stand == shot.stand) {
                    st.clear_ground(&mut self.world, p);
                }
            }
            let stand = if let Stand::Still(s) = shot.stand { Some(s) } else { None };
            let mut fixed = [None; 3];
            for (k, s) in [stand, shot.look, shot.pans].iter().enumerate() {
                if let Some(s) = s.filter(|s| matches!(s, Spot::At(..) | Spot::Mark(..))) {
                    let mut at = st.put(&mut self.world, s);
                    if k == 0 {
                        at[2] = at[2].max(ground_there(&mut self.world, at[0], at[1]) + LOWEST);
                    }
                    fixed[k] = Some(at);
                }
            }
            st.fixed.push(fixed);
        }
        if st.scene.vehicles.iter().any(|v| v.kind == BOAT) {
            // (the keeper that draws others' boats, with those of the island lying at their places)
            if self.boats.is_none() {
                return Err("a boat needs the sea, which is off (FANG_SEA)".to_string());
            }
            self.boats = Some(Boats::shared());
        }
        if self.bikes.is_none() && st.scene.vehicles.iter().any(|v| v.kind == BIKE) {
            self.enable_bikes();
        }
        for i in 0..st.scene.vehicles.len() {
            let (kind, at, face) = (st.scene.vehicles[i].kind, st.scene.vehicles[i].at, st.scene.vehicles[i].face);
            let mut at = st.put(&mut self.world, at);
            let angle = st.angle(face);
            let on = ground_there(&mut self.world, at[0], at[1]);
            let high = at[2] - on > 0.5 * M;
            if let Some(w) = st.lacks {
                return Err(format!("this island has no {}, which a line names", w));
            }
            if kind == BOAT && self.world.water(at[0], at[1]) - self.world.footing(at[0], at[1]) < boatmodel::hull(st.scene.vehicles[i].looks[0]).draught as f64 {
                return Err(format!("the water is not deep enough for {} where it is to be", st.scene.vehicles[i].name));
            }
            let (mut gear, mut rests) = (0.0, 0.0);
            if fleetair::is_aircraft(kind) {
                let stood = fleetair::air_of(&fleetair::stood(&self.world, kind, at[0], at[1], angle));
                gear = stood.at[2] - self.world.footing(at[0], at[1]);
                rests = stood.pitch;
                at[2] += gear;
            }
            st.rollers.push(Roller { at: at, angle: angle, pitch: if high { 0.0 } else { rests }, roll: 0.0, steer: 0.0, engine: if high { 1.0 } else { 0.0 }, speed: 0.0, slows: false, path: None, s: 0.0, want: 0.0, through: false, gear: gear, rests: rests, high: high, crashes: false, drops: None, wake: Vec::new() });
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
                n.mien.tint = p.tint;
                if !p.wear.is_empty() {
                    let mut o = Outfit::default();
                    for (part, value) in p.wear.iter() {
                        let _ = o.set_part(part, value); // (the file's reader has tried them)
                    }
                    n.wears = Some(o.clamped());
                }
                if let Some(g) = p.gun {
                    let w = weapon::of_item(Some(g));
                    if n.bag.count(g) == 0 {
                        n.bag.add(g, 1);
                    }
                    n.hands.weapon = w;
                    n.hands.loaded[w as usize] = weapon::def(w).magazine;
                    n.bag.add(weapon::def(w).ammo, weapon::def(w).magazine);
                }
                for g in p.with.iter() {
                    arm(n, *g, false);
                }
            }
            st.actors.push(Actor { id: id, order: Order::Hold, eyes: Order::Hold, low: false, since: 0.0, way: Vec::new(), k: 0, round: false, sits: None, kept: None, last: (at, st.angle(p.face)), falls: None, glance: Glance { given: false, at: None, eyes: 0.0, since: 0.0, over: 0.0, from: (0.0, 0.0), is: (0.0, 0.0) }, smile: (0.0, 0.0, 0.0, 0.0) });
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
        if let Some(w) = st.lacks {
            return Err(format!("this island has no {}, which a line names", w));
        }
        if st.says {
            for k in 0..MARKS.len() {
                if let Some((at, way)) = st.marks[k] {
                    let p = st.local([at[0], at[1], 0.0]);
                    let turn = js_atan2(st.axis[0] * way[1] - st.axis[1] * way[0], st.axis[0] * way[0] + st.axis[1] * way[1]) / RAD;
                    eprintln!("scene: {} is at {:.0} {:.0} face {:.0}", MARKS[k], p.0, p.1, turn);
                }
            }
        }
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
                if c.who == Who::World {
                    st.give_world(&mut s, &mut self.skies, &self.world, c.order);
                } else {
                    st.give(&mut s, &self.world, c.who, c.order, c.eyes, c.low);
                }
            }
            st.sky_on(&mut s, dt);
            for v in 0..st.rollers.len() {
                st.roll_on(&self.world, v, dt);
            }
            for i in 0..st.actors.len() {
                st.drive_person(&mut s, &self.world, i);
                st.wear_mien(&mut s, &self.world, i);
                st.fall_on(&mut s, &self.world, i, dt);
            }
            for i in 0..st.actors.len() {
                st.actors[i].last = st.person(Some(&s.npcs), i);
            }
            if !st.played() {
                s.needs = Needs::new(); // whoever is not there does not starve
                s.dead = false;
                s.torch = false; // (nor has a torch in the picture)
            }
            self.survival = Some(s);
        }
        if let Some(mut s) = self.survival.take() {
            for v in 0..st.rollers.len() {
                st.runs_into(&mut s, &mut self.world, v, dt);
            }
            self.survival = Some(s);
        }
        st.told();
        st.follow(self.survival.as_ref().map(|s| &s.npcs), dt);
        let was = st.filming();
        let got = st.camera(self.survival.as_ref().map(|s| &s.npcs), &self.world);
        st.eye = got.map(|g| g.0);
        st.lens = got.map(|g| g.1);
        if let Some(s) = &self.survival {
            st.choose_wake(&s.npcs);
        }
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
