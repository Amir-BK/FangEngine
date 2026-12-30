// swarm - the dead as one sees them from the air (docs/design/airlift.md): a great many, each no more than a place, a heading and a pace. Nobody is ever near one, so they do not
// bite, die or think: they wander about their home, go towards the loudest thing they hear, and stand against the walls that stop them. Drawn as instances of shared poses
// (worldvk's swarmdraw.rs). Units: game units (1 m = 100/3), seconds.
//
// `homes` may grow while a run goes on, and a home's `many` may change: one who is not wanted any more walks away from the home's middle and is gone when far from the eye, or
// after a while. A home is known by its number, which never changes.
//
// Cost: what stops them is kept as a map of cells for each chunk (shut or not, and the ground's height), made a few chunks a frame; a step of one of them is then a look into it.
// Choosing where to go and pushing apart are done by a part of them each frame.

use fang::math::{atan2, cos, sin, TWO_PI};

use crate::character::wrap_angle;
use crate::digest::Mix;
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::world::World;

pub const MOST: usize = 20000; // alive at once

const NEAR: f64 = 50000.0; // a home comes to life within this of the eye,
const GONE: f64 = 60000.0; // and goes beyond this
const TRIES: usize = 1500; // places looked at for new ones, a step
const PATCHES: usize = 40; // chunks mapped, a step
const CELLS: usize = 32; // to a side of a chunk
const CELL: f64 = 1000.0 / 32.0;
const KEEP_OFF: f64 = 22.0; // from a building's wall: no point of a free cell is inside (half a cell's diagonal)
const CORNERS: usize = 9; // of the heights, to a side
const RING: usize = 128; // the chunks' maps are kept by their place modulo this
const NO_PATCH: u32 = 0xFFFFFFFF;
const WALL_OFF: f64 = 12.0; // they stand this far off a colony's wall
const PRESS: f64 = 100.0; // and are pressing it within this of its outside
const CROWD: f64 = 56.0; // the cells that count how thick they stand
const COUNTS: usize = 32768;
const SLICES: u32 = 8; // each chooses anew every so many steps
const AMBLE: f32 = 24.0; // units a second
const HURRY: f32 = 105.0;
const HOMEWARD: f32 = 40.0;
const STRIDE: f32 = 46.0; // units to a step cycle
const LEAVE_GONE: f64 = 12000.0; // one who is leaving is taken away beyond this of the eye,
const LEAVE_AFTER: f32 = 36.0; // or after about so many seconds

const AMBLING: u8 = 0;
const STANDING: u8 = 1;
const DRAWN: u8 = 2;
const LINGERING: u8 = 3;
const HOMING: u8 = 4;
const LEAVING: u8 = 5;

// Where some of them live: `many` of them within `r` of the place.
#[derive(Clone, Copy)]
pub struct Home {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub many: u32,
}

// A colony's wall: a square along the axes, `half` to each side of its middle. None of them is ever inside.
#[derive(Clone, Copy)]
pub struct Wall {
    pub x: f64,
    pub y: f64,
    pub half: f64,
}

// Something to be heard: at that place with loudness 1, and not at all from `reach` on. They go to the loudest (`loud` times what is left of it at their distance).
#[derive(Clone, Copy)]
pub struct Noise {
    pub x: f64,
    pub y: f64,
    pub reach: f64,
    pub loud: f64,
}

// One to be drawn.
#[derive(Clone, Copy)]
pub struct Seen {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,  // looks along (-sin yaw, -cos yaw), as onslaught::Figure
    pub pace: f32, // game units a second
    pub phase: f32, // of its step, 0..1
    pub look: u32, // any number: its looks go by it
}

// What one of them has besides what is seen of it (the same number in `who` as in `seen`).
#[derive(Clone, Copy)]
struct Who {
    home: u32,
    k: u32, // which of its home's
    rng: u32,
    ax: f64, // where it was first: its place at home
    ay: f64,
    gx: f64, // where it goes
    gy: f64,
    vx: f32, // the way it heads
    vy: f32,
    px: f32, // the push of those about it
    py: f32,
    speed: f32,
    astray: f32, // seconds that it still goes some other way, as it was stuck
    timer: f32,
    mode: u8,
}

struct Patch {
    cx: i32,
    cy: i32,
    shut: [u32; CELLS], // a bit for each cell of a row
    z: [f32; CORNERS * CORNERS],
}

pub struct Swarm {
    pub homes: Vec<Home>,
    pub walls: Vec<Wall>,
    pub seen: Vec<Seen>, // who is about, near enough to the eye to be there at all
    pub time: f64,       // seconds it has run
    seed: u32,
    who: Vec<Who>,
    taken: Vec<Vec<bool>>, // of each home: which of its own are about
    live: Vec<bool>,       // of each home: near enough
    cursor: Vec<u32>,      // of each home: the next of its own to look for
    turn: usize,           // the home looked at first in the next step
    at: Vec<u32>,          // the ring: which patch
    patches: Vec<Patch>,
    mapped: usize, // in this step
    counts: Vec<u16>,
    pressed: Vec<usize>,
    found: Vec<Obstacle>,
    steps: u32,
}

fn mix32(a: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e3779b1);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}

// The next number of one's own series, 0..1.
fn draw(state: &mut u32) -> f32 {
    let mut s = *state;
    s ^= s << 13;
    s ^= s >> 17;
    s ^= s << 5;
    *state = s;
    ((s >> 8) as f32) / 16777216.0
}

// A place in the disc of radius r about (x, y), evenly.
fn in_disc(state: &mut u32, x: f64, y: f64, r: f64) -> (f64, f64) {
    let a = draw(state) * TWO_PI;
    let d = (draw(state) as f64).sqrt() * r;
    (x + (cos(a) as f64) * d, y + (sin(a) as f64) * d)
}

fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn ring_at(cx: i32, cy: i32) -> usize {
    ((cx as u32) as usize % RING) + RING * ((cy as u32) as usize % RING)
}

fn crowd_slot(ix: i32, iy: i32) -> usize {
    ((ix as u32).wrapping_mul(0x9e3779b1) ^ (iy as u32).wrapping_mul(0x7feb352d)) as usize % COUNTS
}

fn in_wall(walls: &[Wall], x: f64, y: f64) -> bool {
    for w in walls.iter() {
        if (x - w.x).abs() < w.half + WALL_OFF && (y - w.y).abs() < w.half + WALL_OFF {
            return true;
        }
    }
    false
}

impl Swarm {
    pub fn new(seed: u32, homes: Vec<Home>, walls: Vec<Wall>) -> Swarm {
        Swarm { homes: homes, walls: walls, seen: Vec::new(), time: 0.0, seed: seed, who: Vec::new(), taken: Vec::new(), live: Vec::new(), cursor: Vec::new(), turn: 0, at: vec![NO_PATCH; RING * RING], patches: Vec::new(), mapped: 0, counts: vec![0; COUNTS], pressed: Vec::new(), found: Vec::new(), steps: 0 }
    }

    fn held(&self, cx: i32, cy: i32) -> u32 {
        let n = self.at[ring_at(cx, cy)];
        if n != NO_PATCH && self.patches[n as usize].cx == cx && self.patches[n as usize].cy == cy {
            n
        } else {
            NO_PATCH
        }
    }

    // The map of a chunk, made now if there is room in this step for one more; NO_PATCH if it cannot be had (the chunk or one about it is not loaded).
    fn patch(&mut self, world: &World, cx: i32, cy: i32) -> u32 {
        let have = self.held(cx, cy);
        if have != NO_PATCH || self.mapped >= PATCHES {
            return have;
        }
        // a building of a chunk beside it may reach over
        for dy in 0..3 {
            for dx in 0..3 {
                if !world.has(cx + dx - 1, cy + dy - 1) {
                    return NO_PATCH;
                }
            }
        }
        self.mapped += 1;
        let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
        let mut p = Patch { cx: cx, cy: cy, shut: [0; CELLS], z: [0.0; CORNERS * CORNERS] };
        let step = 1000.0 / ((CORNERS - 1) as f64);
        for j in 0..CORNERS {
            for i in 0..CORNERS {
                // (just inside, so that the chunk asked is this one)
                let x = x0 + ((i as f64) * step).min(999.9);
                let y = y0 + ((j as f64) * step).min(999.9);
                p.z[j * CORNERS + i] = world.footing(x, y) as f32;
            }
        }
        world.obstacles_near(x0 + 500.0, y0 + 500.0, 720.0, &mut self.found);
        self.found.retain(|o| o.kind == KIND_BOX && !o.rooftop);
        for j in 0..CELLS {
            for i in 0..CELLS {
                let x = x0 + ((i as f64) + 0.5) * CELL;
                let y = y0 + ((j as f64) + 0.5) * CELL;
                let mut shut = world.water_over(x, y) > 0.0;
                for o in self.found.iter() {
                    let (mut px, mut py) = (x, y);
                    shut = shut || o.push_out(&mut px, &mut py, KEEP_OFF);
                }
                if shut {
                    p.shut[j] |= 1u32 << i;
                }
            }
        }
        let slot = ring_at(cx, cy);
        let old = self.at[slot];
        let n = if old != NO_PATCH {
            self.patches[old as usize] = p;
            old
        } else {
            self.patches.push(p);
            (self.patches.len() - 1) as u32
        };
        self.at[slot] = n;
        n
    }

    // Whether one may stand there, and then the ground's height; None where it may not, or where there is no map yet.
    fn ground(&mut self, world: &World, x: f64, y: f64) -> Option<f32> {
        let (cx, cy) = (chunk_of(x), chunk_of(y));
        let n = self.patch(world, cx, cy);
        if n == NO_PATCH {
            return None;
        }
        let p = &self.patches[n as usize];
        let (lx, ly) = (x - (cx as f64) * 1000.0, y - (cy as f64) * 1000.0);
        let i = ((lx / CELL) as usize).min(CELLS - 1);
        let j = ((ly / CELL) as usize).min(CELLS - 1);
        if p.shut[j] & (1u32 << i) != 0 || in_wall(&self.walls, x, y) {
            return None;
        }
        let step = 1000.0 / ((CORNERS - 1) as f64);
        let a = ((lx / step) as usize).min(CORNERS - 2);
        let b = ((ly / step) as usize).min(CORNERS - 2);
        let u = ((lx / step) - (a as f64)) as f32;
        let v = ((ly / step) - (b as f64)) as f32;
        let k = b * CORNERS + a;
        let low = p.z[k] + (p.z[k + 1] - p.z[k]) * u;
        let high = p.z[k + CORNERS] + (p.z[k + CORNERS + 1] - p.z[k + CORNERS]) * u;
        Some(low + (high - low) * v)
    }

    // New ones for the homes that are near, a few places looked at a step; the homes take turns.
    fn fill(&mut self, world: &World, eye: [f64; 3]) {
        let n = self.homes.len();
        while self.taken.len() < n {
            self.taken.push(Vec::new());
            self.live.push(false);
            self.cursor.push(0);
        }
        for h in 0..n {
            let home = self.homes[h];
            let (dx, dy) = (home.x - eye[0], home.y - eye[1]);
            let d = (dx * dx + dy * dy).sqrt() - home.r;
            self.live[h] = d < NEAR || (self.live[h] && d < GONE);
        }
        let mut left = TRIES;
        let from = self.turn;
        for o in 0..n {
            let h = (from + o) % n;
            let home = self.homes[h];
            if !self.live[h] || home.many == 0 {
                continue;
            }
            let many = (home.many as usize).min(MOST);
            if self.taken[h].len() < many {
                self.taken[h].resize(many, false);
            }
            // (one round of its own, at most)
            for _i in 0..many {
                if left == 0 || self.seen.len() >= MOST {
                    break;
                }
                let k = (self.cursor[h] as usize) % many;
                self.cursor[h] = ((k + 1) % many) as u32;
                if self.taken[h][k] {
                    continue;
                }
                left -= 1;
                self.spawn(world, h, k as u32);
            }
            self.turn = (h + 1) % n;
            if left == 0 {
                break;
            }
        }
    }

    // The k-th of home h, at its own place, which the seed and these two numbers alone say.
    fn spawn(&mut self, world: &World, h: usize, k: u32) {
        let home = self.homes[h];
        let own = mix32(mix32(self.seed ^ 0x5a17c0de).wrapping_add((h as u32).wrapping_mul(0x632be5ab)).wrapping_add(k.wrapping_mul(0x85157af5)));
        let mut rng = own | 1;
        for _try in 0..4 {
            let (x, y) = in_disc(&mut rng, home.x, home.y, home.r);
            // (not loaded, or no map yet: later, at this same place, or where it stands would go by what was loaded when)
            let z = match self.ground(world, x, y) {
                Some(z) => z,
                None => {
                    if self.held(chunk_of(x), chunk_of(y)) == NO_PATCH || !world.has(chunk_of(x), chunk_of(y)) {
                        return;
                    }
                    continue;
                }
            };
            let yaw = draw(&mut rng) * TWO_PI;
            let stands = draw(&mut rng) < 0.4;
            let timer = draw(&mut rng) * 8.0;
            let phase = draw(&mut rng);
            self.seen.push(Seen { x: x, y: y, z: z as f64, yaw: yaw, pace: 0.0, phase: phase, look: own });
            self.who.push(Who { home: h as u32, k: k, rng: rng, ax: x, ay: y, gx: x, gy: y, vx: 0.0, vy: 0.0, px: 0.0, py: 0.0, speed: 0.0, astray: 0.0, timer: timer, mode: if stands { STANDING } else { AMBLING } });
            self.taken[h][k as usize] = true;
            return;
        }
    }

    fn remove(&mut self, i: usize) {
        let w = self.who[i];
        if w.mode != LEAVING {
            self.taken[w.home as usize][w.k as usize] = false;
        }
        self.who.swap_remove(i);
        self.seen.swap_remove(i);
    }

    // Who is not to be there any more goes; who is not wanted any more sets off.
    fn cull(&mut self, world: &World, dt: f32, eye: [f64; 3]) {
        let mut i = 0;
        while i < self.seen.len() {
            let s = self.seen[i];
            let w = self.who[i];
            let h = w.home as usize;
            let (dx, dy) = (s.x - eye[0], s.y - eye[1]);
            let mut gone = !world.has(chunk_of(s.x), chunk_of(s.y));
            if w.mode == LEAVING {
                self.who[i].timer -= dt;
                gone = gone || self.who[i].timer <= 0.0 || dx * dx + dy * dy > LEAVE_GONE * LEAVE_GONE;
            } else if !self.live[h] {
                gone = true;
            } else if w.k >= self.homes[h].many {
                // its number is free at once, and it walks off
                self.taken[h][w.k as usize] = false;
                let home = self.homes[h];
                let (mut ox, mut oy) = (s.x - home.x, s.y - home.y);
                let d = (ox * ox + oy * oy).sqrt();
                if d < 1.0 {
                    ox = 1.0;
                    oy = 0.0;
                } else {
                    ox /= d;
                    oy /= d;
                }
                let me = &mut self.who[i];
                me.mode = LEAVING;
                me.timer = LEAVE_AFTER + draw(&mut me.rng) * 8.0;
                me.vx = ox as f32;
                me.vy = oy as f32;
                me.speed = HOMEWARD * 1.4;
            }
            if gone {
                self.remove(i);
            } else {
                i += 1;
            }
        }
    }

    // Where one goes and how fast: what it hears, else what it was at.
    fn choose(&mut self, i: usize, noises: &[Noise], dt: f32, spread: f64) {
        let s = self.seen[i];
        let w = &mut self.who[i];
        let mut best = 0.0;
        let mut at = (0.0, 0.0);
        for n in noises.iter() {
            if n.reach <= 0.0 {
                continue;
            }
            let (dx, dy) = (n.x - s.x, n.y - s.y);
            let loud = n.loud * (1.0 - (dx * dx + dy * dy).sqrt() / n.reach);
            if loud > best {
                best = loud;
                at = (n.x, n.y);
            }
        }
        w.timer -= dt;
        if best > 0.0 {
            // its own place in the crowd about the noise, a little another every few seconds
            let mut own = mix32(s.look ^ 0x51ed) | 1;
            let (ox, oy) = in_disc(&mut own, 0.0, 0.0, spread);
            // (the noise moves)
            let off = (w.gx - at.0 - ox).abs() > 160.0 || (w.gy - at.1 - oy).abs() > 160.0;
            if w.mode != DRAWN || w.timer <= 0.0 || off {
                w.timer = 2.0 + draw(&mut w.rng) * 5.0;
                let (gx, gy) = in_disc(&mut w.rng, at.0 + ox, at.1 + oy, 60.0);
                w.gx = gx;
                w.gy = gy;
                w.mode = DRAWN;
            }
        } else if w.mode == DRAWN {
            w.mode = LINGERING;
            w.timer = 6.0 + draw(&mut w.rng) * 14.0;
        } else if w.mode == LINGERING {
            if w.timer <= 0.0 {
                w.mode = HOMING;
                w.gx = w.ax;
                w.gy = w.ay;
            }
        } else if w.mode == HOMING {
            let (dx, dy) = (w.ax - s.x, w.ay - s.y);
            if dx * dx + dy * dy < 120.0 * 120.0 {
                w.mode = AMBLING;
                w.timer = 0.0;
            }
        } else if w.timer <= 0.0 {
            w.timer = 3.0 + draw(&mut w.rng) * 9.0;
            if draw(&mut w.rng) < 0.4 {
                w.mode = STANDING;
            } else {
                w.mode = AMBLING;
                let (gx, gy) = in_disc(&mut w.rng, w.ax, w.ay, 260.0);
                w.gx = gx;
                w.gy = gy;
            }
        }
        let (dx, dy) = (w.gx - s.x, w.gy - s.y);
        let d = (dx * dx + dy * dy).sqrt();
        let own = 0.8 + 0.4 * ((s.look >> 7) & 255) as f32 / 255.0;
        w.speed = own * match w.mode {
            DRAWN => if d > 80.0 { HURRY } else { AMBLE * 0.6 },
            HOMING => HOMEWARD,
            AMBLING => AMBLE,
            _ => 0.0,
        };
        w.astray -= dt;
        if d < 20.0 {
            w.speed = 0.0;
        } else if w.astray <= 0.0 {
            w.vx = (dx / d) as f32;
            w.vy = (dy / d) as f32;
        }
    }

    // How they push each other apart, from how thick they stand on each side.
    fn push_apart(&mut self, i: usize) {
        let s = self.seen[i];
        let ix = (s.x / CROWD).floor() as i32;
        let iy = (s.y / CROWD).floor() as i32;
        let here = self.counts[crowd_slot(ix, iy)];
        let (mut px, mut py) = (0.0f32, 0.0f32);
        if here > 2 {
            let h = here as f32;
            px = (self.counts[crowd_slot(ix - 1, iy)] as f32 - self.counts[crowd_slot(ix + 1, iy)] as f32) / h;
            py = (self.counts[crowd_slot(ix, iy - 1)] as f32 - self.counts[crowd_slot(ix, iy + 1)] as f32) / h;
            // and everyone its own way out of a thick place
            let a = ((s.look.wrapping_add(self.steps / 48) & 1023) as f32) / 1024.0 * TWO_PI;
            let out = ((here - 2) as f32 * 0.25).min(1.0);
            px = px.max(-1.0).min(1.0) + cos(a) * out;
            py = py.max(-1.0).min(1.0) + sin(a) * out;
        }
        self.who[i].px = px * 26.0;
        self.who[i].py = py * 26.0;
    }

    fn walk(&mut self, world: &World, i: usize, dt: f32) {
        let mut s = self.seen[i];
        let w = self.who[i];
        let mx = ((w.vx * w.speed + w.px) * dt) as f64;
        let my = ((w.vy * w.speed + w.py) * dt) as f64;
        let mut went = 0.0f64;
        if mx != 0.0 || my != 0.0 {
            let (x, y) = (s.x, s.y);
            let mut to = (x + mx, y + my);
            let mut z = self.ground(world, to.0, to.1);
            // along what stops it
            if z.is_none() && mx.abs() > 0.02 {
                to = (x + mx, y);
                z = self.ground(world, to.0, to.1);
            }
            if z.is_none() && my.abs() > 0.02 {
                to = (x, y + my);
                z = self.ground(world, to.0, to.1);
            }
            // and round a house, each to the side it takes, and round a colony whose wall is in their way; those who want to go in stay at it
            if z.is_none() && w.speed > 0.0 && !in_wall(&self.walls, w.gx, w.gy) {
                let side = if s.look & 64 != 0 { 1.0 } else { -1.0 };
                to = (x - my * side, y + mx * side);
                z = self.ground(world, to.0, to.1);
            }
            if let Some(z) = z {
                went = ((to.0 - x) * (to.0 - x) + (to.1 - y) * (to.1 - y)).sqrt();
                s.x = to.0;
                s.y = to.1;
                s.z = z as f64;
            }
        }
        // held up on the way to somewhere by a wall or in a corner: along it for a while, each to its own side, and to either when that is no way either
        if went < 0.4 * (w.speed * dt) as f64 && w.mode != LEAVING && !in_wall(&self.walls, w.gx, w.gy) {
            let me = &mut self.who[i];
            let left = if w.astray > 0.0 { draw(&mut me.rng) < 0.5 } else { s.look & 64 != 0 };
            let a = atan2(w.vy, w.vx) + (1.3 + 0.8 * draw(&mut me.rng)) * if left { 1.0 } else { -1.0 };
            me.vx = cos(a);
            me.vy = sin(a);
            me.astray = 3.0 + 4.0 * draw(&mut me.rng);
        }
        // a wall that was put where it stands pushes it out
        for k in 0..self.walls.len() {
            let wall = self.walls[k];
            let out = wall.half + WALL_OFF;
            let (dx, dy) = (s.x - wall.x, s.y - wall.y);
            if dx.abs() < out && dy.abs() < out {
                if dx.abs() > dy.abs() {
                    s.x = wall.x + if dx >= 0.0 { out } else { -out };
                } else {
                    s.y = wall.y + if dy >= 0.0 { out } else { -out };
                }
            }
        }
        let pace = if dt > 0.0 { (went as f32) / dt } else { s.pace };
        s.pace += (pace - s.pace) * (dt * 6.0).min(1.0);
        s.phase += (went as f32) / STRIDE;
        s.phase -= s.phase.floor();
        // it turns to where it heads
        if w.speed > 0.0 {
            let turn = wrap_angle(atan2(-w.vx, -w.vy) - s.yaw);
            let most = 4.0 * dt;
            s.yaw = wrap_angle(s.yaw + turn.max(-most).min(most));
        }
        self.seen[i] = s;
    }

    // One frame. `eye`: the helicopter; who lives far from it need not be there.
    pub fn step(&mut self, world: &World, dt: f64, eye: [f64; 3], noises: &[Noise]) {
        self.time += dt;
        let dt = dt as f32;
        self.steps = self.steps.wrapping_add(1);
        self.mapped = 0;
        self.cull(world, dt, eye);
        self.fill(world, eye);
        for c in self.counts.iter_mut() {
            *c = 0;
        }
        let n = self.seen.len();
        for i in 0..n {
            let s = self.seen[i];
            let slot = crowd_slot((s.x / CROWD).floor() as i32, (s.y / CROWD).floor() as i32);
            if self.counts[slot] < 60000 {
                self.counts[slot] += 1;
            }
        }
        // how wide the crowd about a noise is: wider with more of them
        let spread = 90.0 + 15.0 * (n as f64).sqrt();
        self.pressed.clear();
        self.pressed.resize(self.walls.len(), 0);
        let turn = self.steps % SLICES;
        for i in 0..n {
            // (by its number, not its place in the list, which goes by what was loaded when)
            if self.seen[i].look % SLICES == turn && self.who[i].mode != LEAVING {
                self.choose(i, noises, dt * (SLICES as f32), spread);
                self.push_apart(i);
            }
            self.walk(world, i, dt);
            let s = self.seen[i];
            for k in 0..self.walls.len() {
                let wall = self.walls[k];
                let ex = ((s.x - wall.x).abs() - wall.half).max(0.0);
                let ey = ((s.y - wall.y).abs() - wall.half).max(0.0);
                if ex * ex + ey * ey < PRESS * PRESS {
                    self.pressed[k] += 1;
                }
            }
        }
    }

    // How many are within `r` of a place.
    pub fn count(&self, x: f64, y: f64, r: f64) -> usize {
        self.seen.iter().filter(|s| (s.x - x) * (s.x - x) + (s.y - y) * (s.y - y) < r * r).count()
    }

    // How many stand right against a wall (by its number), 0 while it is too far from the eye.
    pub fn pressing(&self, wall: usize) -> usize {
        if wall < self.pressed.len() {
            self.pressed[wall]
        } else {
            0
        }
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.seen.len() as i64);
        for s in self.seen.iter() {
            m.int(s.x.to_bits() as i64);
            m.int(s.y.to_bits() as i64);
        }
    }
}
