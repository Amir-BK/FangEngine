// hook - the line under a helicopter, the hook at its end and the crate on it (docs/design/airlift.md): one weight on a line that does not stretch, let down and taken in, which swings,
// drags and lies on whatever is under it. The crate is the same weight with a floor under it when it hangs on nothing. Metres (x east, y south, z up), kilograms, seconds.
// It knows of the world only a function that says how high the floor is under a point.

use crate::flight::GU;
use crate::obstacle::Obstacle;

pub const LONG: f64 = 20.0; // metres of line that is all out
const OUT: f64 = 5.0; // metres a second it runs out and in
const STEP: f64 = 1.0 / 120.0;
const G: f64 = 9.81;
const HOOK_KG: f64 = 25.0;
const TALL: f64 = 1.1; // a crate, and so the hook over the ground with one on it
const DRAG: f64 = 0.0024; // of the air: a crate trails by some 30 degrees at a cruise
const CALMS: f64 = 0.55; // of its swing under the helicopter that is gone in a second: a real one would swing for minutes, and nobody could aim with it
const LIES: f64 = 6.0; // how fast it loses its speed on the ground
pub const GRABS: f64 = 2.6; // metres from a crate at which the hook takes it,
const GENTLY: f64 = 6.0; // when it goes no faster than this past it

#[derive(Clone, Copy)]
pub struct Crate {
    pub at: [f64; 3], // the middle of its foot
    pub vel: [f64; 3],
    pub kg: f64,
    pub hung: bool,
    pub lies: bool, // it has come to rest on something
    pub struck: f64, // how hard it came down in the last step, metres a second
}

impl Crate {
    pub fn new(at: [f64; 3], kg: f64) -> Crate {
        Crate { at: at, vel: [0.0; 3], kg: kg, hung: false, lies: true, struck: 0.0 }
    }
}

pub struct Hook {
    pub line: f64, // metres of it that are out
    pub down: bool, // it is wanted out
    pub at: [f64; 3],
    pub vel: [f64; 3],
    late: f64,
    shy: bool, // it has just let go: it takes nothing until it has been away from there
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// `below`: how far under the point its foot is.
fn out_of(at: &mut [f64; 3], vel: &mut [f64; 3], below: f64, near: &[Obstacle]) {
    let foot = (at[2] - below) * GU;
    for o in near.iter() {
        let (mut x, mut y) = (at[0] * GU, at[1] * GU);
        let top = if o.is_box() { o.roof_at(x, y) } else { o.top };
        // (from above it comes to lie on it: the floor's business)
        if foot > o.z0 - 40.0 && foot < top - 40.0 && o.push_out(&mut x, &mut y, 18.0) {
            let (dx, dy) = (x / GU - at[0], y / GU - at[1]);
            let d = (dx * dx + dy * dy).sqrt();
            at[0] += dx;
            at[1] += dy;
            if d > 1.0e-6 {
                let into = -(vel[0] * dx + vel[1] * dy) / d;
                if into > 0.0 {
                    vel[0] += dx / d * into;
                    vel[1] += dy / d * into;
                }
            }
        }
    }
}

impl Hook {
    pub fn new(from: [f64; 3]) -> Hook {
        Hook { line: 0.0, down: false, at: from, vel: [0.0; 3], late: 0.0, shy: false }
    }

    pub fn out(&self) -> bool {
        self.line > 0.5
    }

    // A frame. The line hangs from `from`, which moves with `vel`; `floor(x, y, z)`: how high what is under that point is. The crate goes along if it hangs, falls if it does not.
    // The answer: how the line pulls at the helicopter, in kilograms times metres a second (its speed changes by this over its weight).
    pub fn step(&mut self, from: [f64; 3], vel: [f64; 3], load: Option<&mut Crate>, dt: f64, floor: &dyn Fn(f64, f64, f64) -> f64) -> [f64; 3] {
        let mut pulls = [0.0; 3];
        self.late = (self.late + dt).min(0.2);
        let steps = (self.late / STEP) as i32;
        self.late -= steps as f64 * STEP;
        let mut none = Crate::new([0.0; 3], 0.0);
        let there = load.is_some();
        let load = match load {
            Some(c) => c,
            None => &mut none,
        };
        load.struck = 0.0;
        for n in 0..steps {
            // (where the end of the line is within this frame)
            let back = (steps - 1 - n) as f64 * STEP;
            let top = [from[0] - vel[0] * back, from[1] - vel[1] * back, from[2] - vel[2] * back];
            let to = if self.down { LONG } else { 0.0 };
            // (with a crate on it the line stays out far enough to keep that clear of the skids)
            let to = if load.hung { to.max(0.35 * LONG) } else { to };
            self.line += (to - self.line).max(-OUT * STEP).min(OUT * STEP);
            let kg = HOOK_KG + if load.hung { load.kg } else { 0.0 };
            if self.line < 0.05 {
                self.at = top;
                self.vel = vel;
            } else {
                let fast = length(self.vel);
                for k in 0..3 {
                    self.vel[k] -= self.vel[k] * (DRAG * fast * STEP).min(0.5);
                }
                for k in 0..2 {
                    self.vel[k] -= (self.vel[k] - vel[k]) * CALMS * STEP;
                }
                self.vel[2] -= G * STEP;
                for k in 0..3 {
                    self.at[k] += self.vel[k] * STEP;
                }
                // the line: no longer than it is, and it takes away the speed that would make it so
                let d = [self.at[0] - top[0], self.at[1] - top[1], self.at[2] - top[2]];
                let far = length(d);
                if far > self.line {
                    let u = [d[0] / far, d[1] / far, d[2] / far];
                    let away = (0..3).map(|k| (self.vel[k] - vel[k]) * u[k]).sum::<f64>().max(0.0);
                    // (what it is too far is taken back in place, not as speed)
                    for k in 0..3 {
                        self.at[k] = top[k] + u[k] * self.line;
                        self.vel[k] -= u[k] * away;
                        pulls[k] += u[k] * away * kg;
                    }
                }
                // what is under it
                let tall = if load.hung { TALL } else { 0.1 };
                let f = floor(self.at[0], self.at[1], self.at[2] - tall) + tall;
                if self.at[2] < f {
                    if load.hung {
                        load.struck = load.struck.max(-self.vel[2]);
                    }
                    self.at[2] = f;
                    self.vel[2] = self.vel[2].max(0.0);
                    for k in 0..2 {
                        self.vel[k] -= self.vel[k] * LIES * STEP;
                    }
                }
            }
            if load.hung {
                load.at = [self.at[0], self.at[1], self.at[2] - TALL];
                load.vel = self.vel;
                load.lies = false;
            } else if there && !load.lies {
                let fast = length(load.vel);
                for k in 0..3 {
                    load.vel[k] -= load.vel[k] * (DRAG * fast * STEP).min(0.5);
                }
                load.vel[2] -= G * STEP;
                for k in 0..3 {
                    load.at[k] += load.vel[k] * STEP;
                }
                let f = floor(load.at[0], load.at[1], load.at[2]);
                if load.at[2] <= f {
                    load.struck = load.struck.max(-load.vel[2]);
                    load.at[2] = f;
                    load.vel[2] = 0.0;
                    for k in 0..2 {
                        load.vel[k] -= load.vel[k] * LIES * STEP;
                    }
                    load.lies = length(load.vel) < 0.3;
                }
            }
        }
        pulls
    }

    // Neither the hook nor the crate goes through what stands there: beside it, and below its top, it is pushed out.
    pub fn keeps_out(&mut self, load: Option<&mut Crate>, near: &[Obstacle]) {
        let hung = load.as_ref().map_or(false, |c| c.hung);
        out_of(&mut self.at, &mut self.vel, if hung { TALL } else { 0.0 }, near);
        if let Some(c) = load {
            if hung {
                c.at = [self.at[0], self.at[1], self.at[2] - TALL];
            } else if !c.lies {
                out_of(&mut c.at, &mut c.vel, 0.0, near);
            }
        }
    }

    // Could it take that crate now? (Its ring is on top of it.)
    pub fn reaches(&mut self, c: &Crate) -> bool {
        let d = [self.at[0] - c.at[0], self.at[1] - c.at[1], self.at[2] - c.at[2] - TALL];
        let v = [self.vel[0] - c.vel[0], self.vel[1] - c.vel[1], self.vel[2] - c.vel[2]];
        if length(d) > 1.6 * GRABS {
            self.shy = false;
        }
        self.out() && !self.shy && !c.hung && length(d) < GRABS && length(v) < GENTLY
    }

    pub fn takes(&mut self, c: &mut Crate) {
        c.hung = true;
        c.lies = false;
        self.at = [c.at[0], c.at[1], c.at[2] + TALL];
        self.vel = c.vel;
    }

    pub fn lets_go(&mut self, c: &mut Crate) {
        self.shy = true;
        c.hung = false;
        c.lies = false;
    }
}
