// standin - what the stand-in for fights has to do with the world (docs/design/multiplayer.md, "The stand-in"), until slice 5 brings the real ones and this
// file goes: whether a zombie can lunge at somebody, its lunge, whether it has hold of them at its end, and whom a blow with the fists meets. Reaches, times
// and lines of sight are those of the game for one, out of the same tables (survival's foe.rs and weapon.rs). When each of it may happen is the server's
// to say (world/minds, standin.rt). At the end the client's own fists, which are ahead of the server's, and those of the others.

use fang::math::{atan2, cos, sin};
use survival::foe;
use survival::weapon::{self, FISTS};

use crate::horde::Body;
use crate::obstacle::Obstacle;
use crate::survive::CHEST;
use crate::survive_foes::{ashore, chunk_of, flat, turned, under, wall_radius};
use crate::walker::{angle_of, grid, turn_of, Feet, FACE, STEPS};
use crate::world::World;

pub const SWING: u16 = 8; // of Press::held, beside walker.rs's: a blow with the fists
pub const COUNTS: u8 = 64; // of Seen::state, above walker.rs's: how many blows there have been, round and round from 0 to 3

const LEVEL: f64 = 40.0; // game units: on one floor
const TURN: f32 = 7.0 / 30.0; // radians a step
const PIECE: f64 = 6.0; // a lunge goes on in pieces no longer than this, or a feral's would end behind a thin wall
const FACES: f32 = 0.45; // seconds after a blow in which the figure faces where it went

// One kind's blow, in steps; `stride` is how far it comes in one step of its lunge.
#[derive(Clone, Copy)]
pub struct Habit {
    pub winds: u16,
    pub lunges: u16,
    pub hit: u16,
    pub missed: u16,
    stride: f64,
}

// Never less than the time that it is in single player.
fn steps(seconds: f64) -> u16 {
    (seconds * (STEPS as f64) - 1.0e-6).ceil().max(1.0) as u16
}

pub fn habit(kind: u8) -> Habit {
    let a = foe::def(kind).attack;
    let lunges = steps(a.lunge_time);
    Habit { winds: steps(a.windup), lunges: lunges, hit: steps(a.recover_hit), missed: steps(a.recover_miss), stride: a.lunge_distance / (lunges as f64) }
}

// Steps from one blow with the fists to the next.
pub fn every() -> u16 {
    steps(weapon::def(FISTS).cooldown)
}

// How far a blow is heard, 256ths of a game unit.
pub fn loud() -> u32 {
    (survival::senses::NOISE_MELEE * 256.0) as u32
}

pub struct Reach {
    near: Vec<Obstacle>,
}

fn reach(kind: u8) -> f64 {
    foe::PLAYER_RADIUS + foe::def(kind).radius
}

impl Reach {
    pub fn new() -> Reach {
        Reach { near: Vec::new() }
    }

    // Is nothing between the chests of a zombie and of a figure?
    fn is_clear(&mut self, world: &World, b: &Body, p: [f64; 3]) -> bool {
        let (x, y, z) = b.place();
        world.sight_blocked([x, y, z + CHEST * foe::def(b.kind).scale], [p[0], p[1], p[2] + CHEST], &mut self.near).is_none()
    }

    // Which way it lunges at the figure from where it is; None: not from there. `sees`: it has it in sight.
    pub fn could(&mut self, world: &World, b: &Body, f: &Feet, sees: bool) -> Option<u16> {
        let (x, y, z) = b.place();
        let p = f.place();
        let d = flat(x, y, p[0], p[1]);
        if (p[2] - z).abs() >= LEVEL || !(d < reach(b.kind) || (sees && d <= foe::def(b.kind).attack.start_range)) || !self.is_clear(world, b, p) {
            return None;
        }
        Some(if d > 0.001 { turn_of(atan2(-((p[0] - x) as f32), -((p[1] - y) as f32))) } else { b.turn })
    }

    // It draws back, and turns the way that it will lunge.
    pub fn winds(&mut self, b: &mut Body, way: u16) {
        b.turn = turn_of(turned(angle_of(b.turn), angle_of(way), TURN));
    }

    // One step of its lunge that way. `f`: whom it is after, if they are still about: it does not come nearer than it stands to them.
    pub fn lunge(&mut self, world: &World, b: &mut Body, way: u16, f: Option<Feet>) {
        self.winds(b, way);
        let far = habit(b.kind).stride;
        let pieces = (far / PIECE).ceil().max(1.0);
        let a = angle_of(way);
        let (gx, gy) = (-(sin(a) as f64) * far / pieces, -(cos(a) as f64) * far / pieces);
        let near = reach(b.kind) - foe::PLAYER_OVERLAP;
        for _ in 0..(pieces as u32) {
            let (ox, oy, oz) = b.place();
            let (mut x, mut y) = (ox + gx, oy + gy);
            if let Some(f) = f {
                let p = f.place();
                let e = flat(p[0], p[1], x, y);
                if e < near && (p[2] - oz).abs() < LEVEL {
                    let (ux, uy) = if e > 1.0e-6 { ((x - p[0]) / e, (y - p[1]) / e) } else { (sin(a) as f64, cos(a) as f64) };
                    x = p[0] + ux * near;
                    y = p[1] + uy * near;
                }
            }
            world.collide_circle(&mut x, &mut y, wall_radius(b.kind), oz, &mut self.near);
            let to = ashore(world, b.kind, (ox, oy), (x, y));
            if !world.has(chunk_of(to.0), chunk_of(to.1)) {
                return;
            }
            let z = world.stand(to.0, to.1, oz).max(world.water(to.0, to.1) - under(world, b.kind));
            b.x = grid(to.0);
            b.y = grid(to.1);
            b.z = grid(z);
        }
    }

    // Has it hold of the figure: in reach, on the same floor, and nothing between?
    pub fn holds(&mut self, world: &World, b: &Body, f: &Feet) -> bool {
        let (x, y, z) = b.place();
        let p = f.place();
        flat(x, y, p[0], p[1]) < reach(b.kind) && (p[2] - z).abs() < LEVEL && self.is_clear(world, b, p)
    }

    // Does a blow of the figure's fists the way of `yaw` reach it? (Of several the nearest is struck: that is for the caller.)
    pub fn meets(&mut self, world: &World, f: &Feet, yaw: u16, b: &Body) -> bool {
        let (x, y, z) = b.place();
        let p = f.place();
        let a = angle_of(yaw);
        (z - p[2]).abs() < LEVEL
            && weapon::blow_reaches(FISTS, x - p[0], y - p[1], -(sin(a) as f64), -(cos(a) as f64))
            && world.sight_blocked([p[0], p[1], p[2] + CHEST], [x, y, z + CHEST], &mut self.near).is_none()
    }
}

// The blows of a figure as a client draws and hears them.
#[derive(Clone, Copy)]
pub struct Blows {
    wait: u16,       // steps until the next may come
    last: Option<u8>, // of another's: how many the server has counted
    pub swings: u32, // how many there have been,
    pub swung: f32,  // seconds since the last
    pub fresh: bool, // it has only just begun (whoever has made that heard puts this back)
}

impl Blows {
    pub fn new() -> Blows {
        Blows { wait: 0, last: None, swings: 0, swung: 10.0, fresh: false }
    }

    fn begins(&mut self) {
        self.swings = self.swings.wrapping_add(1);
        self.swung = 0.0;
        self.fresh = true;
    }

    // One step of the player's own: what its input has held besides, a blow if it wants one and may.
    pub fn step(&mut self, wants: bool) -> u16 {
        self.wait = self.wait.saturating_sub(1);
        if wants && self.wait == 0 {
            self.wait = every();
            self.begins();
            return SWING | FACE;
        }
        if self.swung < FACES { FACE } else { 0 }
    }

    // Another's, as the server has just said it (Seen::state).
    pub fn told(&mut self, state: u16) {
        let count = ((state / (COUNTS as u16)) % 4) as u8;
        if self.last.is_some() && self.last != Some(count) {
            self.begins();
        }
        self.last = Some(count);
    }

    pub fn age(&mut self, dt: f32) {
        self.swung = (self.swung + dt).min(10.0);
    }
}
