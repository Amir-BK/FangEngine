// survive_blast - what goes up (docs/design/destruction.md, "Explosives"). G held swings the arm back and shows where the thing will go, the wheel takes the next
// kind, the right button puts it back; let go, it flies, bounces and rolls, or is laid down, and goes up when its time has come. A tap throws at once.
// Whatever goes up, a grenade or a petrol pump, does it by one rule: Survival::blast. The numbers are survival::blast's, fire bottles survive_fire.rs's.
// Ours, not ZombieGame's.

use fang::batch::Batch;
use survival::bag::Stack;
use survival::blast::{self, Throw};
use survival::item::{self, ItemId};

use crate::fingerprint::Mix;
use crate::housewalk::STEP_UP;
use crate::obstacle::Obstacle;
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_npcs::PLAYER;
use crate::world::World;

const FROM_HAND: f64 = 14.0; // over the chest, where it leaves the hand
const SOFT: f64 = 30.0; // slower than this towards what it meets it does not bounce: it rolls
const RESTS: f64 = 12.0; // and slower than this on level ground it lies still
const ARC_STEP: f64 = 1.0 / 30.0;
const ARC_MOST: usize = 90; // points of the way that is shown
const SMOKES: f64 = 14.0; // seconds that what went up is kept for the picture
const MOST: usize = 24; // things that are lit at once: for one more the oldest goes

// Something that will go up: it flies, rolls, lies, or sticks to a wall.
#[derive(Clone, Copy)]
pub struct Lit {
    pub id: u32,
    pub kind: u8,     // survival::blast's
    pub what: ItemId, // how it looks
    pub at: [f64; 3], // its middle
    pub v: [f64; 3],  // units a second; all 0: it lies still
    pub off: [f64; 3], // away from what it lies on or sticks to, a unit vector
    pub yaw: f64,     // how it lies,
    pub roll: f64,    // and how far it has tumbled, radians
    pub age: f64,     // seconds since it left the hand
    pub left: f64,    // seconds until it goes up
    pub by: u32,      // whose it is: PLAYER, an NPC's number, 0: nobody's
}

// What has gone up, for the picture: it is kept as long as its smoke.
#[derive(Clone, Copy)]
pub struct Boom {
    pub id: u32,
    pub kind: u8,
    pub at: [f64; 3],
    pub ground: f64, // under it
    pub age: f64,
}

// Where a thing would be laid down: its middle, the way off what holds it, how it lies.
#[derive(Clone, Copy)]
pub struct Place {
    pub at: [f64; 3],
    pub off: [f64; 3],
    pub yaw: f64,
}

pub struct Blasts {
    pub lit: Vec<Lit>,
    pub booms: Vec<Boom>,
    pub chosen: ItemId,  // what G throws or lays
    pub held: f64,       // seconds G has been held with something to throw, 0: it is not
    pub arc: Vec<[f64; 3]>, // where it would go, while the picture shows it: from the hand to what it first meets
    pub lays: Option<Place>, // where it would be laid
    pub dazed: f64,      // how dazed the player still is, 0 to 1 (survival::blast::dazes)
    put_back: bool,      // the right button has put it back, and G is still down
    wait: f64,
    next: u32,
}

impl Blasts {
    pub fn new() -> Blasts {
        Blasts { lit: Vec::new(), booms: Vec::new(), chosen: item::FIRE_BOTTLE, held: 0.0, arc: Vec::new(), lays: None, dazed: 0.0, put_back: false, wait: 0.0, next: 1 }
    }

    // Are the hands at it (the buttons and the wheel are for this, then)?
    pub fn busy(&self) -> bool {
        self.held > 0.0 || self.put_back
    }

    // For Game::fingerprint. (Nothing while nothing is lit.)
    pub(crate) fn mix(&self, m: &mut Mix) {
        for l in self.lit.iter() {
            m.int(l.kind as i64);
            for k in 0..3 {
                m.long(l.at[k]);
                m.long(l.v[k]);
            }
            m.long(l.left);
        }
    }
}

// Off what it strikes, whose way out is `n` (a unit vector). How fast it came at it.
fn thrown_back(v: &mut [f64; 3], n: [f64; 3], t: &Throw) -> f64 {
    let into = -(v[0] * n[0] + v[1] * n[1] + v[2] * n[2]);
    if into <= 0.0 {
        return 0.0;
    }
    let (back, along) = if into < SOFT { (0.0, 1.0) } else { (t.bounce, t.slides) };
    for k in 0..3 {
        v[k] = (v[k] + n[k] * into) * along + n[k] * into * back;
    }
    into
}

// The way out of the wall, trunk or car that a small ball at `p`, which came the way `v`, is in or against. None: it is a floor or a ceiling, or nothing.
fn way_out(world: &World, p: [f64; 3], v: [f64; 3], r: f64, scratch: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    let long = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if long < 1.0e-6 {
        return None;
    }
    let (x0, y0) = (p[0] + v[0] / long, p[1] + v[1] / long);
    let (mut x, mut y) = (x0, y0);
    if !world.collide_solid(&mut x, &mut y, r + 3.0, p[2], scratch) {
        return None;
    }
    let (dx, dy) = (x - x0, y - y0);
    let d = (dx * dx + dy * dy).sqrt();
    if d < 1.0e-6 {
        None
    } else {
        Some([dx / d, dy / d, 0.0])
    }
}

// One step of a thing that flies or rolls. How fast it came at what it met (0: at nothing).
fn fly(world: &World, at: &mut [f64; 3], v: &mut [f64; 3], t: &Throw, dt: f64, scratch: &mut Vec<Obstacle>) -> f64 {
    v[2] -= blast::GRAVITY * dt;
    let from = *at;
    let mut to = [from[0] + v[0] * dt, from[1] + v[1] * dt, from[2] + v[2] * dt];
    let mut struck = 0.0f64;
    if let Some(k) = world.sight_blocked(from, to, scratch) {
        // this side of what it met
        let k = (k - 0.15).max(0.0);
        for i in 0..3 {
            to[i] = from[i] + (to[i] - from[i]) * k;
        }
        let long = (v[0] * v[0] + v[1] * v[1]).sqrt();
        let n = match way_out(world, to, *v, t.half, scratch) {
            Some(n) => n,
            None if v[2].abs() > long * 0.3 || long < 1.0 => [0.0, 0.0, if v[2] > 0.0 { -1.0 } else { 1.0 }],
            None => [-v[0] / long, -v[1] / long, 0.0],
        };
        struck = thrown_back(v, n, t);
    }
    // the ground, a floor, a roof: nothing that is higher than where it was
    let low = world.stand(to[0], to[1], from[2] - STEP_UP + 1.0) + t.half;
    if to[2] <= low {
        to[2] = low;
        let z = to[2] - STEP_UP + 1.0;
        let h = |x: f64, y: f64| world.stand(to[0] + x, to[1] + y, z).max(low - 8.0).min(low + 8.0);
        let (sx, sy) = ((h(4.0, 0.0) - h(-4.0, 0.0)) / 8.0, (h(0.0, 4.0) - h(0.0, -4.0)) / 8.0);
        let k = 1.0 / (1.0 + sx * sx + sy * sy).sqrt();
        struck = struck.max(thrown_back(v, [-sx * k, -sy * k, k], t));
        let fast = (v[0] * v[0] + v[1] * v[1]).sqrt();
        if v[2].abs() < SOFT {
            let keeps = if fast > 1.0e-6 { ((fast - t.rolls * dt) / fast).max(0.0) } else { 0.0 };
            v[0] *= keeps;
            v[1] *= keeps;
            if fast * keeps < RESTS && sx * sx + sy * sy < 0.04 {
                *v = [0.0, 0.0, 0.0];
            }
        }
    }
    *at = to;
    struck
}

impl Survival {
    // How it would leave the hand now: from where, and how fast.
    fn leaves_hand(&self, aim: &Aim, t: &Throw) -> ([f64; 3], [f64; 3]) {
        let (c, d) = (aim.chest, aim.dir);
        ([c[0], c[1], c[2] + FROM_HAND], [d[0] * t.speed, d[1] * t.speed, (d[2] + t.lift) * t.speed])
    }

    // Where one who looks so would lay `what`: a charge on the wall before him, or on the ground; a gas bottle stands on the ground. None: there is no room.
    fn laid_at(&mut self, world: &World, aim: &Aim, what: ItemId) -> Option<Place> {
        let t = blast::throw(what);
        let (c, d) = (aim.chest, aim.dir);
        let to = [c[0] + d[0] * blast::LAYS, c[1] + d[1] * blast::LAYS, c[2] + d[2] * blast::LAYS];
        let yaw = fang::math::atan2(-d[0] as f32, -d[1] as f32) as f64;
        let k = world.sight_blocked(c, to, &mut self.scratch);
        let part = (k.unwrap_or(1.0) - 0.03).max(0.0);
        let p = [c[0] + (to[0] - c[0]) * part, c[1] + (to[1] - c[1]) * part, c[2] + (to[2] - c[2]) * part];
        if what == item::CHARGE && k.is_some() {
            if let Some(n) = way_out(world, p, d, 0.0, &mut self.scratch) {
                return Some(Place { at: [p[0] + n[0] * t.half * 0.5, p[1] + n[1] * t.half * 0.5, p[2]], off: n, yaw: fang::math::atan2(-n[0] as f32, -n[1] as f32) as f64 });
            }
        }
        // on what is under that place, or before the feet
        let (mut x, mut y) = (p[0], p[1]);
        let feet = self.player.z;
        world.collide_solid(&mut x, &mut y, t.half + 3.0, feet, &mut self.scratch);
        let z = world.stand(x, y, feet);
        if (z - feet).abs() > STEP_UP + 1.0 {
            return None;
        }
        Some(Place { at: [x, y, z + t.half], off: [0.0, 0.0, 1.0], yaw: yaw })
    }

    // The arm: G is `down`, `back` is the right button's click and `turns` the wheel's. What leaves the hand in this step.
    pub fn arm_step(&mut self, s: &Step, world: &World, may: bool, down: bool, back: bool, turns: i32) -> Option<ItemId> {
        self.blasts.wait -= s.dt;
        self.blasts.arc.clear();
        self.blasts.lays = None;
        let mut has = [false; 5];
        for k in 0..has.len() {
            has[k] = self.bag.count(blast::ORDER[k]) > 0;
        }
        let was = self.blasts.held > 0.0;
        let what = blast::chosen(self.blasts.chosen, &has, if was { turns } else { 0 });
        let what = match what {
            Some(w) if may && !self.dead => w,
            _ => {
                self.blasts.held = 0.0;
                self.blasts.put_back = self.blasts.put_back && down;
                return None;
            }
        };
        self.blasts.chosen = what;
        if !down {
            self.blasts.held = 0.0;
            let goes = was && self.blasts.wait <= 0.0;
            self.blasts.put_back = false;
            if goes {
                self.blasts.wait = blast::WAIT;
                return Some(what);
            }
            return None;
        }
        if was && back {
            self.blasts.put_back = true;
            self.blasts.held = 0.0;
        }
        if self.blasts.put_back {
            return None;
        }
        self.blasts.held += s.dt;
        if self.blasts.held < blast::SHOWS {
            return None;
        }
        let t = blast::throw(what);
        if t.speed <= 0.0 {
            self.blasts.lays = self.laid_at(world, &s.aim, what);
        } else if self.mode.arc {
            let (mut at, mut v) = self.leaves_hand(&s.aim, &t);
            let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
            self.blasts.arc.push(at);
            while self.blasts.arc.len() < ARC_MOST {
                let met = fly(world, &mut at, &mut v, &t, ARC_STEP, &mut scratch) > 0.0;
                self.blasts.arc.push(at);
                if met {
                    break;
                }
            }
            self.scratch = scratch;
        }
        None
    }

    // Once a step: what left the hand is on its way, what is lit burns down, and what has burnt down goes up.
    pub fn blast_step(&mut self, s: &Step, world: &mut World, out: Option<ItemId>) {
        self.blasts.dazed = (self.blasts.dazed - s.dt / blast::DAZED).max(0.0);
        for b in self.blasts.booms.iter_mut() {
            b.age += s.dt;
        }
        self.blasts.booms.retain(|b| b.age < SMOKES);
        if let Some(what) = out.filter(|w| *w != item::FIRE_BOTTLE) {
            self.let_go(s, world, what);
        }
        if self.blasts.lit.is_empty() {
            return;
        }
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        for i in 0..self.blasts.lit.len() {
            let mut l = self.blasts.lit[i];
            let was = l.left;
            l.age += s.dt;
            l.left -= s.dt;
            if l.v != [0.0, 0.0, 0.0] {
                let struck = fly(world, &mut l.at, &mut l.v, &blast::throw(l.what), s.dt, &mut scratch);
                l.roll += (l.v[0] * l.v[0] + l.v[1] * l.v[1]).sqrt() * s.dt * 0.03;
                if struck > SOFT {
                    self.event(EventKind::Bounces, l.at[0], l.at[1], l.at[2], struck);
                }
            }
            // a pipe bomb and a charge are heard to burn down: once a second, and four times in each of the last two
            let beat = if l.left < 2.0 { 0.25 } else { 1.0 };
            if l.kind != blast::GRENADE && (was / beat).floor() != (l.left / beat).floor() && l.left > 0.0 {
                self.event(EventKind::Beeps, l.at[0], l.at[1], l.at[2], l.left);
            }
            self.blasts.lit[i] = l;
        }
        self.scratch = scratch;
        // (one that goes up can light others, which wait for their own time)
        let mut i = 0;
        while i < self.blasts.lit.len() {
            if self.blasts.lit[i].left > 0.0 {
                i += 1;
                continue;
            }
            let l = self.blasts.lit.remove(i);
            self.blast(world, l.kind, l.at, l.by);
        }
    }

    // `what` leaves the hand: it flies, or is laid down.
    fn let_go(&mut self, s: &Step, world: &World, what: ItemId) {
        let t = blast::throw(what);
        let place = if t.speed > 0.0 {
            None
        } else {
            match self.laid_at(world, &s.aim, what) {
                Some(p) => Some(p),
                None => return,
            }
        };
        if self.bag.spend(what, 1) != 1 {
            return;
        }
        let (at, v) = self.leaves_hand(&s.aim, &t);
        match (blast::of_item(what), place) {
            (Some(kind), None) => {
                self.light(kind, what, at, v, blast::def(kind).fuse, PLAYER);
                self.event(EventKind::Throws, at[0], at[1], at[2], what as f64);
            }
            (Some(kind), Some(p)) => {
                self.light(kind, what, p.at, [0.0, 0.0, 0.0], blast::def(kind).fuse, PLAYER);
                if let Some(l) = self.blasts.lit.last_mut() {
                    l.off = p.off;
                    l.yaw = p.yaw;
                }
                self.event(EventKind::Lays, p.at[0], p.at[1], p.at[2], what as f64);
            }
            (None, Some(p)) => {
                // a gas bottle is a thing that lies there, to be taken up again
                let _ = self.loot.lay(p.at[0], p.at[1], p.at[2] - t.half, Stack { item: what, count: 1 }, Vec::new());
                self.event(EventKind::Lays, p.at[0], p.at[1], p.at[2], what as f64);
            }
            (None, None) => {}
        }
    }

    // Something is lit, and goes up `left` seconds from now.
    pub fn light(&mut self, kind: u8, what: ItemId, at: [f64; 3], v: [f64; 3], left: f64, by: u32) {
        if self.blasts.lit.len() >= MOST {
            self.blasts.lit.remove(0);
        }
        let id = self.blasts.next;
        self.blasts.next = id.wrapping_add(1);
        let yaw = fang::math::atan2(-v[0] as f32, -v[1] as f32) as f64;
        self.blasts.lit.push(Lit { id: id, kind: kind, what: what, at: at, v: v, off: [0.0, 0.0, 1.0], yaw: yaw, roll: 0.0, age: 0.0, left: left, by: by });
    }

    // Something of this kind goes up at `at`, lit by `by`. The one way for all of them.
    pub fn blast(&mut self, world: &mut World, kind: u8, at: [f64; 3], _by: u32) {
        let b = blast::def(kind);
        let id = self.blasts.next;
        self.blasts.next = id.wrapping_add(1);
        let ground = world.stand(at[0], at[1], at[2]);
        self.blasts.booms.push(Boom { id: id, kind: kind, at: at, ground: ground, age: 0.0 });
        self.event(EventKind::Explodes, at[0], at[1], at[2], kind as f64);
        self.foes.noise(at[0], at[1], at[2], b.heard);
    }

    pub fn blast_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        for l in self.blasts.lit.iter() {
            let low = l.at[2] - blast::throw(l.what).half;
            crate::survive_loot::shape(out, l.at[0] - ox, l.at[1] - oy, low, (l.yaw + l.roll) as f32, l.what);
        }
    }

    // The console's word `boom`: KIND goes up where one looks (from `eye` the way `dir`), or at X Y; `up H`: so high over the ground; `in S`: it lies there
    // lit for so many seconds.
    pub fn boom_word(&mut self, world: &mut World, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "boom KIND X Y up H in S: grenade, pipe, charge, gas, fuel, crash";
        let mut words = arg.split_whitespace();
        let kind = match words.next().and_then(blast::named) {
            Some(k) => k,
            None => return usage.to_string(),
        };
        let mut at: Vec<f64> = Vec::new();
        let (mut up, mut left) = (4.0, 0.0);
        while let Some(w) = words.next() {
            let v = if w == "up" || w == "in" { words.next().and_then(|n| n.parse::<f64>().ok()) } else { w.parse::<f64>().ok() };
            match (w, v) {
                ("up", Some(v)) => up = v,
                ("in", Some(v)) => left = v,
                (_, Some(v)) => at.push(v),
                _ => return usage.to_string(),
            }
        }
        let p = if at.len() == 2 {
            [at[0], at[1], world.stand(at[0], at[1], 1.0e9) + up]
        } else {
            let to = [eye[0] + dir[0] * 3000.0, eye[1] + dir[1] * 3000.0, eye[2] + dir[2] * 3000.0];
            let k = world.sight_blocked(eye, to, &mut self.scratch).unwrap_or(1.0);
            let mut p = [0.0; 3];
            for i in 0..100 {
                let t = (k * (i as f64 + 1.0) / 100.0 - 0.002).max(0.0);
                p = [eye[0] + (to[0] - eye[0]) * t, eye[1] + (to[1] - eye[1]) * t, eye[2] + (to[2] - eye[2]) * t];
                let low = world.stand(p[0], p[1], p[2]);
                if p[2] <= low + up {
                    p[2] = low + up;
                    break;
                }
            }
            p
        };
        if left > 0.0 {
            let what = match kind {
                blast::PIPE_BOMB => item::PIPE_BOMB,
                blast::CHARGE => item::CHARGE,
                blast::GAS => item::GAS_BOTTLE,
                _ => item::GRENADE,
            };
            self.light(kind, what, p, [0.0, 0.0, 0.0], left, 0);
            return format!("{} lit", blast::def(kind).name);
        }
        self.blast(world, kind, p, 0);
        format!("{} at {} {}", blast::def(kind).name, p[0] as i64, p[1] as i64)
    }
}
