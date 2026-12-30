// airpilot - somebody who plays Airlift with nothing but its keys (the console's `airlift auto`): for checks, for tuning and for films. He takes the first job he has the fuel for,
// fetches the crate, sets it down where it is wanted, lands and fills the tank. He knows where everything is, but the helicopter flies for him as for anybody.

use fang::host::{KEY_1, KEY_B, KEY_CTRL, KEY_DOWN, KEY_E, KEY_FIRE, KEY_LEFT, KEY_Q, KEY_R, KEY_RIGHT, KEY_T, KEY_THRUST, KEY_UP};
use survival::airlift::{self as rules, Kind};
use worldgen::terrain::Ctx;

use crate::airlift::Airlift;
use crate::flight::{Flight, GU};
use crate::world::World;

const OVER: f64 = 65.0; // metres over the highest ground on the way
const CRUISE: f64 = 40.0;
const NEAR: f64 = 45.0; // metres from a place at which he begins to come down
const HANGS: f64 = 22.3; // metres from the foot of a crate up to the helicopter whose line is all out

pub struct Pilot {
    owes: [f64; 4], // what the keys still owe of ahead, right, up and turn: they are tapped as often as it takes
    held: u64,
    way: [f64; 3],  // where he is going, and the height above the sea on the way there
    lured: f64,     // seconds since he dropped a siren for this job; below zero: he has not
}

impl Pilot {
    pub fn new() -> Pilot {
        Pilot { owes: [0.0; 4], held: 0, way: [1.0e12, 0.0, 0.0], lured: -1.0 }
    }

    fn tap(&mut self, k: usize, want: f64, plus: u64, minus: u64) -> u64 {
        self.owes[k] = (self.owes[k] + want.max(-1.0).min(1.0)).max(-1.5).min(1.5);
        if self.owes[k] > 0.5 {
            self.owes[k] -= 1.0;
            plus
        } else if self.owes[k] < -0.5 {
            self.owes[k] += 1.0;
            minus
        } else {
            0
        }
    }

    // A key that is pressed, not held.
    fn press(&self, key: u64) -> u64 {
        if self.held & key == 0 { key } else { 0 }
    }

    // The keys that take it to `to` (metres; the height above the sea), no faster than `most` metres a second.
    pub fn flies(&mut self, f: &Flight, to: [f64; 3], most: f64) -> u64 {
        let (x, y, z) = f.pos_game();
        let p = [x / GU, y / GU, z / GU];
        let v = [f.plane.vel.x as f64, f.plane.vel.z as f64, f.plane.vel.y as f64];
        let hd = f.plane.bank_pitch_heading().2 as f64;
        let (dx, dy) = (to[0] - p[0], to[1] - p[1]);
        let far = dx.hypot(dy);
        // close by it is done in the hover, whose stick says how fast
        let hover = f.ctl.assist;
        let close = far < NEAR && v[0].hypot(v[1]) < 14.0;
        let mut k = if hover != close { self.press(KEY_B) } else { 0 };
        let fast = (2.0 * 1.3 * far).sqrt().min(if hover { 0.25 } else { 0.45 } * far).min(most);
        let (wx, wy) = if far > 0.01 { (dx / far * fast, dy / far * fast) } else { (0.0, 0.0) };
        let (ax, ay) = if hover { (wx * 0.9, wy * 0.9) } else { ((wx - v[0]) * 0.55, (wy - v[1]) * 0.55) };
        let (s, c) = (hd.sin(), hd.cos());
        let (ahead, right) = (ax * s - ay * c, ax * c + ay * s);
        // (nose down no further than it still climbs)
        let lean = if hover { 1.0 } else { (0.7 + 0.12 * v[2] - 0.012 * (to[2] - p[2]).max(0.0)).max(0.15).min(0.62) };
        k |= self.tap(0, (ahead / 4.0).max(-0.6).min(lean), KEY_UP, KEY_DOWN) | self.tap(1, (right / 4.0).max(-0.5).min(0.5), KEY_RIGHT, KEY_LEFT);
        let climb = ((to[2] - p[2]) * 0.6).max(-4.0).min(6.0);
        k |= self.tap(2, (climb - v[2]) * 0.4, KEY_THRUST, KEY_CTRL);
        if far > 80.0 {
            let mut turn = dx.atan2(-dy) - hd;
            while turn > 3.14159 {
                turn -= 6.28318;
            }
            while turn < -3.14159 {
                turn += 6.28318;
            }
            k |= self.tap(3, turn * 1.2, KEY_E, KEY_Q);
        }
        k
    }

    // To a place on the ground, high on the way, and at `up` metres over its ground once he is over it. Is he?
    fn comes(&mut self, world: &mut World, f: &Flight, to: [f64; 3], up: f64) -> (u64, bool) {
        let (x, y, z) = f.pos_game();
        let p = [x / GU, y / GU, z / GU];
        if (self.way[0] - to[0]).hypot(self.way[1] - to[1]) > 60.0 {
            let mut top = p[2].min(to[2] + OVER).max(to[2]);
            let seed = world.seed;
            for n in 0..41 {
                let t = n as f64 / 40.0;
                let (gx, gy) = ((p[0] + (to[0] - p[0]) * t) * GU, (p[1] + (to[1] - p[1]) * t) * GU);
                top = top.max(Ctx::new(&seed, &mut world.cache, (gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32).ground(gx, gy) / GU);
            }
            self.way = [to[0], to[1], top + OVER];
        }
        let far = (to[0] - p[0]).hypot(to[1] - p[1]);
        if far > NEAR {
            // (up first, and only then on)
            let low = p[2] < self.way[2] - 35.0 && far > 3.0 * NEAR;
            let k = if low { self.flies(f, [p[0], p[1], self.way[2]], 3.0) } else { self.flies(f, [to[0], to[1], self.way[2]], CRUISE) };
            return (k, false);
        }
        let z = if far > 2.5 { (to[2] + up + 22.0).min(p[2].max(to[2] + up + 6.0)) } else { to[2] + up };
        (self.flies(f, [to[0], to[1], z], 10.0), far < 2.5)
    }

    // What he presses in this frame.
    pub fn plays(&mut self, world: &mut World, a: &Airlift, f: &Flight, held: usize, dt: f64) -> u64 {
        let k = if a.over || f.plane.crashed() { 0 } else { self.thinks(world, a, f, held, dt) };
        self.held = k;
        k
    }

    fn thinks(&mut self, world: &mut World, a: &Airlift, f: &Flight, held: usize, dt: f64) -> u64 {
        if self.lured >= 0.0 {
            self.lured += dt;
        }
        let place = |p: &crate::airlift::Place| [p.x / GU, p.y / GU, p.z / GU];
        let j = match a.job {
            Some(j) => j,
            None => {
                self.lured = -1.0;
                if let (Some(i), true) = (a.here, a.landed) {
                    if a.hook.down {
                        return self.press(KEY_R);
                    }
                    if a.fuel < 0.97 && (a.colonies[i].home || a.colonies[i].fuel > 0.01) {
                        return 0;
                    }
                    // the job there is the fuel for, a siege first
                    let can = |k: usize| a.long(&a.offers[k]) < 0.8 * rules::reach(a.fuel, 300.0);
                    let pick = (0..a.offers.len()).find(|k| can(*k)).unwrap_or(0);
                    return self.press(KEY_1 << pick);
                }
                // down at the nearest
                let (x, y, _z) = f.pos_game();
                let mut best = (1.0e12, 0);
                for (i, c) in a.colonies.iter().enumerate() {
                    let d = (a.pads[i].x - x).hypot(a.pads[i].y - y);
                    if !c.lost && d < best.0 {
                        best = (d, i);
                    }
                }
                let (k, over) = self.comes(world, f, place(&a.pads[best.1]), if a.pads[best.1].known { -3.0 } else { 30.0 });
                let _ = over;
                return k | if a.hook.down { self.press(KEY_R) } else { 0 };
            }
        };
        // the rotor first
        if a.landed && f.plane.rpm < 310.0 {
            return KEY_THRUST;
        }
        let (x, y, _z) = f.pos_game();
        let from = |p: [f64; 3]| (p[0] - x / GU).hypot(p[1] - y / GU);
        if j.kind == Kind::Relieve {
            // to the side of it, and a siren there; without one he hovers low and leads them himself
            let c = place(&a.pads[j.to]);
            let (gx, gy) = ((c[0] + 330.0) * GU, (c[1] + 60.0) * GU);
            let seed = world.seed;
            // (over the ground there, which may be higher than the colony's)
            let z = Ctx::new(&seed, &mut world.cache, (gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32).ground(gx, gy) / GU;
            let aside = [gx / GU, gy / GU, z.max(c[2])];
            let (k, over) = self.comes(world, f, aside, if a.sirens > 0 || !a.lures.is_empty() { 60.0 } else { 25.0 });
            return k | if over && a.lures.is_empty() && a.sirens > 0 { self.press(KEY_T) } else { 0 };
        }
        match &a.load {
            Some(c) if c.hung => {
                let d = a.docks[j.to];
                let up = c.at[2] - d.z / GU;
                let (k, over) = self.comes(world, f, place(&d), if d.known { HANGS - 3.0 } else { 60.0 });
                k | if over && d.known && up < 0.4 { self.press(KEY_FIRE) } else { 0 }
            }
            _ => {
                let to = match &a.load {
                    Some(c) => c.at,
                    None => place(&if j.kind == Kind::Fetch { a.towns[j.town].street } else { a.docks[j.from] }),
                };
                // the dead in the street are called away first, from so far off
                if j.kind == Kind::Fetch && self.lured < 0.0 && a.sirens > 0 && from(to) < 280.0 {
                    self.lured = 0.0;
                    return self.press(KEY_T);
                }
                let (k, over) = self.comes(world, f, to, if a.load.is_none() || held >= rules::HELD_BY { 60.0 } else if from(to) < 2.5 { HANGS - 0.6 } else { HANGS + 6.0 });
                let _ = over;
                k | if !a.hook.down && from(to) < 60.0 { self.press(KEY_R) } else { 0 }
            }
        }
    }
}
