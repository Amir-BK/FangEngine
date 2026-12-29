// tumble - one stiff thing that is knocked off its place, flies, turns over and comes to rest on the ground: a road sign (survive_debris.rs). The
// numbers are settle.rs's, which does the same for a row of boxes beforehand; here one body goes on a little in each frame, and touches the
// ground with a few points of its outline. Pure. Axes as the renderer's (x, up, z), game units.

use crate::settle::{add, axes, cross, dot, times, unit, whole, V};

const STEP: f64 = 1.0 / 240.0;
const MOST_STEPS: usize = 24; // in one frame
const ROUNDS: usize = 5;
const GRIP: f64 = 0.55;
const BOUNCE: f64 = 0.28;
const GRAVITY: f64 = 330.0;
const TIRES: f64 = 5.0; // seconds after which it is slowed down
const SLOW: f64 = 6.0;  // units a second, below which it lies

#[derive(Clone)]
pub struct Body {
    pub at: V, // its centre of mass
    pub turn: [f64; 4],
    pub v: V,
    pub w: V,
    points: Vec<V>, // of its outline, from the centre
    one_over: V,    // the moment of inertia about its own axes, for a mass of 1
    age: f64,
    still: f64,
    pub rests: bool,
}

// The ground about it: a plane through `at` (its height) that rises by `sx` and `sz`.
#[derive(Clone, Copy)]
pub struct Ground {
    pub x: f64,
    pub z: f64,
    pub high: f64,
    pub sx: f64,
    pub sz: f64,
}

impl Ground {
    fn at(&self, x: f64, z: f64) -> f64 {
        self.high + (x - self.x) * self.sx + (z - self.z) * self.sz
    }
}

impl Body {
    // Of a sheet of triangles (corners in game units, as it stands): its mass is its surface.
    pub fn of(tris: &[[V; 3]]) -> Body {
        let mut mass = 0.0;
        let mut at = [0.0; 3];
        let mids: Vec<(V, f64)> = tris
            .iter()
            .map(|t| {
                let n = cross(add(t[1], t[0], -1.0), add(t[2], t[0], -1.0));
                let m = dot(n, n).sqrt() * 0.5;
                (add(add(add([0.0; 3], t[0], 1.0 / 3.0), t[1], 1.0 / 3.0), t[2], 1.0 / 3.0), m)
            })
            .collect();
        for (p, m) in mids.iter() {
            mass += m;
            at = add(at, *p, *m);
        }
        let mass = if mass > 1.0e-6 { mass } else { 1.0 };
        at = add([0.0; 3], at, 1.0 / mass);
        let mut i = [0.0; 3];
        for (p, m) in mids.iter() {
            let r = add(*p, at, -1.0);
            for k in 0..3 {
                i[k] += (dot(r, r) - r[k] * r[k]) * m / mass;
            }
        }
        // what reaches farthest out each way
        let mut points: Vec<V> = Vec::new();
        for c in 0..27 {
            let d = [(c % 3) as f64 - 1.0, (c / 3 % 3) as f64 - 1.0, (c / 9) as f64 - 1.0];
            if d == [0.0; 3] {
                continue;
            }
            let mut best = (-1.0e300, [0.0; 3]);
            for t in tris.iter() {
                for p in t.iter() {
                    let far = dot(*p, d);
                    if far > best.0 {
                        best = (far, add(*p, at, -1.0));
                    }
                }
            }
            if best.0 > -1.0e299 && !points.iter().any(|p| dot(add(*p, best.1, -1.0), add(*p, best.1, -1.0)) < 9.0) {
                points.push(best.1);
            }
        }
        let one = |v: f64| 1.0 / v.max(60.0);
        Body { at: at, turn: [1.0, 0.0, 0.0, 0.0], v: [0.0; 3], w: [0.0; 3], points: points, one_over: [one(i[0]), one(i[1]), one(i[2])], age: 0.0, still: 0.0, rests: false }
    }

    fn spun(&self, l: V) -> V {
        let a = axes(self.turn);
        let mut out = [0.0; 3];
        for k in 0..3 {
            out = add(out, a[k], dot(a[k], l) * self.one_over[k]);
        }
        out
    }

    fn speed(&self, r: V) -> V {
        add(self.v, cross(self.w, r), 1.0)
    }

    fn kick(&mut self, r: V, d: V, j: f64) {
        self.v = add(self.v, d, j);
        let turn = self.spun(cross(r, d));
        self.w = add(self.w, turn, j);
    }

    fn gives(&self, r: V, d: V) -> f64 {
        1.0 / (1.0 + dot(cross(self.spun(cross(r, d)), r), d))
    }

    // Something strikes it at `p` and takes that point along at `speed`, the way `d` (a unit vector).
    pub fn struck(&mut self, p: V, d: V, speed: f64) {
        let r = add(p, self.at, -1.0);
        let j = (speed - dot(self.speed(r), d)) * self.gives(r, d);
        if j > 0.0 {
            self.kick(r, d, j);
        }
        self.rests = false;
        self.still = 0.0;
    }

    // It tips over about its foot, the way `d` (level), `w` radians a second at first.
    pub fn tips(&mut self, foot: V, d: V, w: f64) {
        self.w = add([0.0; 3], cross([0.0, 1.0, 0.0], d), w);
        let r = add(self.at, foot, -1.0);
        self.v = cross(self.w, r);
        self.rests = false;
        self.still = 0.0;
    }

    // `dt` seconds go by. True: it struck the ground hard in them.
    pub fn step(&mut self, dt: f64, g: &Ground) -> bool {
        let mut hard = false;
        let n = ((dt / STEP).ceil() as usize).max(1).min(MOST_STEPS);
        let h = (dt / n as f64).min(STEP * 1.5);
        let up = unit([-g.sx, 1.0, -g.sz]);
        for _ in 0..n {
            if self.rests {
                break;
            }
            self.age += h;
            let tired = if self.age > TIRES { 4.0 } else { 0.0 };
            self.v[1] -= GRAVITY * h;
            self.v = add([0.0; 3], self.v, 1.0 - (0.25 + tired) * h);
            self.w = add([0.0; 3], self.w, 1.0 - (0.9 + tired) * h);
            let a = axes(self.turn);
            // the points that are in the ground: from the centre, the speed each is to have, and what has pushed and rubbed it so far
            let mut touch: Vec<(V, f64, f64, V)> = Vec::new();
            for p in self.points.iter() {
                let r = add(add(add([0.0; 3], a[0], p[0]), a[1], p[1]), a[2], p[2]);
                let q = add(self.at, r, 1.0);
                let deep = (g.at(q[0], q[2]) - q[1]) * up[1];
                if deep > 0.0 {
                    let v = dot(self.speed(r), up);
                    hard = hard || v < -90.0;
                    let out = ((deep - 0.4).max(0.0) * 0.12 / h).min(60.0);
                    touch.push((r, out.max(if v < -25.0 { -v * BOUNCE } else { 0.0 }), 0.0, [0.0; 3]));
                }
            }
            for _ in 0..ROUNDS {
                for t in touch.iter_mut() {
                    let j = (t.1 - dot(self.speed(t.0), up)) * self.gives(t.0, up);
                    let next = (t.2 + j).max(0.0);
                    self.kick(t.0, up, next - t.2);
                    t.2 = next;
                    let v = self.speed(t.0);
                    let slides = add(v, up, -dot(v, up));
                    let s = dot(slides, slides).sqrt();
                    if s > 1.0e-6 {
                        let d = add([0.0; 3], slides, -1.0 / s);
                        let want = add(t.3, d, s * self.gives(t.0, d));
                        let l = dot(want, want).sqrt();
                        let most = GRIP * t.2;
                        let next = if l > most { add([0.0; 3], want, most / l) } else { want };
                        self.kick(t.0, add(next, t.3, -1.0), 1.0);
                        t.3 = next;
                    }
                }
            }
            self.at = add(self.at, self.v, h);
            let q = times([0.0, self.w[0], self.w[1], self.w[2]], self.turn);
            self.turn = whole([self.turn[0] + q[0] * 0.5 * h, self.turn[1] + q[1] * 0.5 * h, self.turn[2] + q[2] * 0.5 * h, self.turn[3] + q[3] * 0.5 * h]);
            let quiet = !touch.is_empty() && dot(self.v, self.v).sqrt() < SLOW && dot(self.w, self.w).sqrt() < 0.25;
            self.still = if quiet { self.still + h } else { 0.0 };
            self.rests = self.still > 0.4 || self.age > TIRES * 3.0;
        }
        hard
    }

    // Where a point of it is now that was at `p` as it stood; `from`: its centre then.
    pub fn place(&self, a: &[V; 3], from: V, p: V) -> V {
        let r = add(p, from, -1.0);
        add(add(add(self.at, a[0], r[0]), a[1], r[1]), a[2], r[2])
    }
}
