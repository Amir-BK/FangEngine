// survive_room - what the player's gun does where there is no room for it (docs/design/arms.md, "No room for the gun"): walls, shut doors,
// furniture, cars, fences and trunks. As the makers of Arma Reforger have it: a little short of room the chest leans back, then the hands come
// back until the gun is at the hip, where one still shoots but does not look down the sights; without any room it is held upright. It comes
// down for a shot whose own way is free (out of a window one stands at, past a door post or a lamp), and else does not shoot: then the trigger
// shoves off whoever is at one's throat. The poses are survive_held.rs's. What is asked is always the line the gun would have with room enough, never the one it has now, or it
// would go to and fro. Only the player's, on foot, and not lying: others hold theirs as before. Ours, not ZombieGame's.

use fang::math::{Quat, Vec3, PI};
use survival::weapon;

use crate::character::{wrap_angle, Boom, Character};
use crate::collide::sight_enter;
use crate::lying;
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_BOX, KIND_LOG};
use crate::survive::{Step, Survival};
use crate::survive_fight::shot_ray;
use crate::survive_held::{self, Holding, Stance};
use crate::survive_sights;
use crate::world::World;

pub const TOLD: f64 = 1.2; // seconds the screen says that there is no room
const FREE: f32 = 1.5; // game units kept before the muzzle
const AHEAD: f32 = 0.13; // seconds: one that walks up to something has the gun back when it is there
const SLACK: f32 = 2.0; // units more than were wanting it takes to do again what there was no room for
const COMES: f32 = 110.0; // units a second the gun comes back,
const GOES: f32 = 45.0; // and out again
const TURNS: f32 = 0.10; // seconds to hold it upright
const DOWN: f64 = 0.4; // seconds it stays down after a shot for which it came down
const PAST: f64 = 4.0; // so much farther than the muzzle a round has to get, for its way to be free
const LOWERED: f32 = 3.0; // at rest, or loading, it is upright when it wants for so much
const BESIDE: f32 = 1.2; // half as wide as a gun and a fist are
const BACK: f32 = 1.6; // the middle between the shoulders is so far behind the feet's middle, as one stands with a gun,
const LEFT: f32 = 1.3; // and to the left of it
const SHOULDERS: f32 = 46.5; // the middle between the shoulders over the feet, standing,
const BENT: f32 = 12.0; // and so much lower sneaking

pub struct Room {
    pub want: f32,   // units too little there are before the gun as it is now held; 0: it has room
    pub give: f32,   // units it is back for that
    pub full: bool,  // it is not to be shot: too little room even at the hip (down the sights: before the eye), and the round would not get out either
    pub blind: bool, // it is not to be looked along
    pub told: f64,   // seconds that the screen still says so
    was: [f64; 2],
    tight: bool, // too little even at the hip
    pub(crate) up: bool, // held upright
}

impl Room {
    pub fn new() -> Room {
        Room { want: 0.0, give: 0.0, full: false, blind: false, told: 0.0, was: [0.0; 2], tight: false, up: false }
    }
}

fn step_to(now: f32, to: f32, up: f32, down: f32) -> f32 {
    if to > now { (now + up).min(to) } else { (now - down).max(to) }
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl World {
    // How far one gets from a to b before something solid: a share of the way, 1 if all of it.
    pub fn poke_way(&self, a: [f64; 3], b: [f64; 3], near: &Vec<Obstacle>, scratch: &mut Vec<Obstacle>) -> f64 {
        let mut t = self.sight_blocked(a, b, scratch).unwrap_or(1.0).min(self.things_way(a, b)).min(self.leaf_way(a, b));
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        // (fences, hedges and what else a look goes over; houses, what is built and logs have been asked themselves, holes and all)
        for o in near.iter().filter(|o| o.kind != KIND_BOX && o.kind != KIND_BLOCK && o.kind != KIND_LOG) {
            t = t.min(sight_enter(o, a, d, false));
        }
        t.max(0.0).min(1.0)
    }
}

// How much too long a way over `points` is, in units of its last stretch: a gun drawn back by it has its muzzle free.
pub(crate) fn wanting(world: &World, points: &[[f64; 3]; 3], near: &Vec<Obstacle>, scratch: &mut Vec<Obstacle>) -> f32 {
    let mut most = short(world, points, near, scratch);
    let d = [points[2][0] - points[1][0], points[2][1] - points[1][1]];
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if len > 1.0 {
        for side in [-BESIDE as f64, BESIDE as f64] {
            let mut p = *points;
            for q in p.iter_mut().skip(1) {
                q[0] -= d[1] / len * side;
                q[1] += d[0] / len * side;
            }
            most = most.max(short(world, &p, near, scratch));
        }
    }
    most
}

fn short(world: &World, points: &[[f64; 3]; 3], near: &Vec<Obstacle>, scratch: &mut Vec<Obstacle>) -> f32 {
    let mut left = 0.0;
    let mut hit = false;
    for i in 1..3 {
        let (a, b) = (points[i - 1], points[i]);
        let len = length([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        if hit {
            left += len;
            continue;
        }
        let t = world.poke_way(a, b, near, scratch);
        if t < 1.0 {
            hit = true;
            left = len * (1.0 - t);
        }
    }
    left as f32
}

// The way from the middle of the body over the fist to before the muzzle, of a gun held as `st` by who faces `yaw`.
fn along(ch: &Character, h: &Holding, st: &Stance, yaw: f32, extra: f32) -> [[f64; 3]; 3] {
    let turned = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw + PI);
    let grip = match st.arms.right {
        Some(r) => turned.rotate(r.grip) * h.upm,
        None => Vec3::ZERO,
    };
    let f = turned.rotate(st.forward).normalized();
    let u = turned.rotate(st.up);
    let (x, y) = survive_held::muzzle_fitted(h.weapon, h.on);
    let end = grip + f * (x + extra) + u * y;
    let c = ch.aloft(ch.z + (SHOULDERS - BENT * ch.crouch) as f64, lying::CHEST_UP);
    let v = turned.rotate(Vec3::new(LEFT, 0.0, -BACK));
    let c = [c[0] + v.x as f64, c[1] + v.z as f64, c[2]];
    let at = |v: Vec3| [c[0] + v.x as f64, c[1] + v.z as f64, c[2] + v.y as f64];
    [[c[0], c[1], c[2] + grip.y as f64], at(grip), at(end)]
}

impl Survival {
    // Does a shot now get farther than `far` units from where it starts? (Shots start at the body, by the camera's line, not at the muzzle.)
    fn gets_out(&mut self, world: &World, s: &Step, ch: &Character, far: f64) -> bool {
        let eye = ch.aloft(ch.z + weapon::EYE_HEIGHT, lying::EYE_UP);
        let (a, d) = shot_ray(world, s.aim, eye[0], eye[1], ch.z, eye[2], &mut self.scratch);
        world.sight_blocked(a, [a[0] + d[0] * far, a[1] + d[1] * far, a[2] + d[2] * far], &mut self.scratch).is_none()
    }

    // Before the trigger is asked: how much room there is for the gun in hand.
    pub(crate) fn room_step(&mut self, s: &Step, world: &World, ch: &Character, boom: &Boom, w: u8) {
        let was = self.fight.room.was;
        self.fight.room.was = [ch.x, ch.y];
        self.fight.room.told = (self.fight.room.told - s.dt).max(0.0);
        self.fight.room.want = 0.0;
        self.fight.room.up = false;
        if !weapon::def(w).gun || ch.prone > 0.0 {
            self.fight.room.full = false;
            self.fight.room.tight = false;
            self.fight.room.blind = false;
            return;
        }
        let mut h = self.holding(ch, w);
        let doing = (h.raised, h.reload);
        h.close = 0.0;
        h.give = 0.0;
        h.shot = 10.0;
        let (aside, rise) = self.pointing(s, world, ch, boom, w);
        let mut near = Vec::new();
        world.obstacles_near(ch.x, ch.y, 70.0, &mut near);
        let mut scratch = Vec::new();
        // how fast one goes the way the gun points
        let far = [(ch.x - was[0]) as f32, (ch.y - was[1]) as f32];
        let rush = |f: Vec3| if far[0].abs() + far[1].abs() > 20.0 { 0.0 } else { ((far[0] * f.x + far[1] * f.z) / (s.dt as f32).max(0.001) * AHEAD).max(0.0).min(20.0) };
        // aimed at what the cross-hair is on: by who faces it, as whoever pulls the trigger does
        h.raised = true;
        h.reload = -1.0;
        let face = self.rush_yaw().unwrap_or(boom.yaw);
        let st = survive_held::stance(survive_held::aimed(h, wrap_angle(aside + ch.yaw - face), rise).0);
        let ahead = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), face + PI).rotate(st.forward);
        let aim = wanting(world, &along(ch, &h, &st, face, FREE + rush(ahead)), &near, &mut scratch);
        let most = survive_held::most(w) * h.upm;
        let held = along(ch, &h, &st, face, FREE);
        self.fight.room.tight = aim > if self.fight.room.tight { most - SLACK } else { most };
        // and before the eye, down its sights
        let eye = Boom::eye(world, ch);
        let t = s.aim.target;
        let d = [t[0] - eye[0], t[1] - eye[1], t[2] - eye[2]];
        // (at what is nearer than the gun is long, the way the camera looks)
        let d = if length(d) > 80.0 { d } else { s.aim.look };
        let long = (survive_held::muzzle_fitted(w, h.on).0 - survive_sights::gun_fitted(w, h.on[survival::fit::SIGHT]).eye) as f64 + if self.fight.room.blind { SLACK as f64 } else { 0.0 };
        let k = long / length(d).max(0.001);
        self.fight.room.blind = world.poke_way(eye, [eye[0] + d[0] * k, eye[1] + d[1] * k, eye[2] + d[2] * k], &near, &mut scratch) < 1.0;
        let short = if boom.sights >= survive_sights::SWAP { self.fight.room.blind } else { self.fight.room.tight };
        let span = |i: usize| length([held[i + 1][0] - held[i][0], held[i + 1][1] - held[i][1], held[i + 1][2] - held[i][2]]);
        let free = short && self.gets_out(world, s, ch, span(0) + span(1) - most as f64 + PAST);
        self.fight.room.full = short && !free;
        if doing.0 && doing.1 < 0.0 {
            self.fight.room.want = aim.min(most);
            self.fight.room.up = self.fight.room.tight && !(free && self.fight.shot < DOWN);
            return;
        }
        h.raised = doing.0;
        h.reload = doing.1;
        let st = survive_held::stance(survive_held::aimed(h, aside, rise).0);
        let ahead = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), ch.yaw + PI).rotate(st.forward);
        self.fight.room.want = wanting(world, &along(ch, &h, &st, ch.yaw, FREE + rush(ahead)), &near, &mut scratch);
    }

    // The hands come back and go out again, a step at a time; `now`: at once, for a shot.
    pub(crate) fn room_ease(&mut self, w: u8, dt: f32, now: bool) {
        let short = self.fight.reload_left <= 0.0 && !survive_held::gun_hold(w).map_or(false, |g| g.0);
        let raised = self.player.aiming || self.fight.ready > 0.0;
        let aims = raised && self.fight.reload_left <= 0.0;
        let r = &mut self.fight.room;
        // aimed it comes back; a pistol at rest goes to the belt; anything else goes up, as far as it has to
        let give = if aims || short { r.want } else { 0.0 };
        let up = if aims { r.up as u8 as f32 } else if short || !weapon::def(w).gun { 0.0 } else { (r.want / LOWERED).min(1.0) };
        r.give = if now { give } else { step_to(r.give, give, COMES * dt, GOES * dt) };
        let quick = if up > 0.0 { TURNS } else { survive_held::DRAW };
        let up = if self.fight.near && !aims { 1.0 } else { up };
        self.fight.close = if now { up } else { step_to(self.fight.close, up, dt / quick, dt / survive_held::DRAW) };
    }
}
