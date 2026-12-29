// settle - solid letters (or any row of boxes) put on uneven ground (docs/design/scenes.md): stood on it, each with its own slope, or let go above it,
// so that they fall, bounce, knock against each other and come to rest. A small rigid body solver: boxes, a height field, impulses at the
// points that touch, 240 steps a second. Pure and exact: the same numbers in, the same tracks out. Axes as the renderer's (x, up, z), game units.

use fang::rng::Rng;

pub type V = [f64; 3];

const STEP: f64 = 1.0 / 240.0;
const EVERY: usize = 4; // steps from one kept pose to the next: 60 a second
const LONGEST: f64 = 12.0; // seconds until all lie still
const TIRES: f64 = 7.0; // from here on they are slowed down
const ROUNDS: usize = 10;
const GRIP: f64 = 0.7;
const BOUNCE: f64 = 0.25;
const STEEPEST: f64 = 0.6; // the slope a standing one leans with

#[derive(Clone, Copy)]
pub struct Pose {
    pub at: V, // of the middle of the box
    pub turn: [f64; 4], // w, x, y, z
}

#[derive(Clone)]
pub struct Track {
    pub starts: f64, // seconds after the first one
    pub poses: Vec<Pose>, // 60 a second; the last one stays
}

// A box as it would stand on level ground: the middle of its foot, its half sizes, and the ways its right side and its front look.
#[derive(Clone, Copy)]
pub struct Block {
    pub foot: V,
    pub half: V,
    pub right: V,
    pub front: V,
}

pub fn add(a: V, b: V, k: f64) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn unit(a: V) -> V {
    let l = dot(a, a).sqrt().max(1.0e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

pub fn whole(q: [f64; 4]) -> [f64; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt().max(1.0e-12);
    [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
}

pub fn times(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2], a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]]
}

// The ways the box's right side, top and front look.
pub fn axes(q: [f64; 4]) -> [V; 3] {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
        [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
        [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

pub fn turn_of(a: [V; 3]) -> [f64; 4] {
    let (r, u, f) = (a[0], a[1], a[2]);
    let all = r[0] + u[1] + f[2];
    whole(if all > 0.0 {
        [1.0 + all, u[2] - f[1], f[0] - r[2], r[1] - u[0]]
    } else if r[0] >= u[1] && r[0] >= f[2] {
        [u[2] - f[1], 1.0 + r[0] - u[1] - f[2], r[1] + u[0], f[0] + r[2]]
    } else if u[1] >= f[2] {
        [f[0] - r[2], r[1] + u[0], 1.0 + u[1] - r[0] - f[2], u[2] + f[1]]
    } else {
        [r[1] - u[0], f[0] + r[2], u[2] + f[1], 1.0 + f[2] - r[0] - u[1]]
    })
}

pub fn between(a: &Pose, b: &Pose, k: f64) -> Pose {
    let same = a.turn[0] * b.turn[0] + a.turn[1] * b.turn[1] + a.turn[2] * b.turn[2] + a.turn[3] * b.turn[3] >= 0.0;
    let mut q = [0.0; 4];
    for i in 0..4 {
        q[i] = a.turn[i] * (1.0 - k) + if same { b.turn[i] } else { -b.turn[i] } * k;
    }
    Pose { at: [a.at[0] + (b.at[0] - a.at[0]) * k, a.at[1] + (b.at[1] - a.at[1]) * k, a.at[2] + (b.at[2] - a.at[2]) * k], turn: whole(q) }
}

impl Track {
    // `t` seconds after the first one was let go; None: this one is not there yet.
    pub fn at(&self, t: f64) -> Option<Pose> {
        if t < self.starts || self.poses.is_empty() {
            return None;
        }
        let f = (t - self.starts) / (STEP * EVERY as f64);
        let last = self.poses.len() - 1;
        let i = f.floor().min(last as f64) as usize;
        Some(if i >= last { self.poses[last] } else { between(&self.poses[i], &self.poses[i + 1], f - i as f64) })
    }
}

// The ground as heights on a grid, `cell` apart.
pub struct Field {
    x: f64,
    z: f64,
    cell: f64,
    n: usize,
    high: Vec<f64>,
}

impl Field {
    pub fn new(mid: [f64; 2], reach: f64, cell: f64, ground: &mut dyn FnMut(f64, f64) -> f64) -> Field {
        let n = ((2.0 * reach / cell).ceil() as usize).max(2).min(240) + 1;
        let cell = 2.0 * reach / ((n - 1) as f64);
        let (x, z) = (mid[0] - reach, mid[1] - reach);
        let mut high = Vec::new();
        for j in 0..n {
            for i in 0..n {
                high.push(ground(x + i as f64 * cell, z + j as f64 * cell));
            }
        }
        Field { x: x, z: z, cell: cell, n: n, high: high }
    }

    // The height there, and how it rises along x and z.
    pub fn at(&self, x: f64, z: f64) -> (f64, f64, f64) {
        let most = (self.n - 1) as f64 - 1.0e-6;
        let (u, v) = (((x - self.x) / self.cell).max(0.0).min(most), ((z - self.z) / self.cell).max(0.0).min(most));
        let (i, j) = (u.floor() as usize, v.floor() as usize);
        let (a, b) = (u - i as f64, v - j as f64);
        let h = |i: usize, j: usize| self.high[j * self.n + i];
        let (p, q, r, s) = (h(i, j), h(i + 1, j), h(i, j + 1), h(i + 1, j + 1));
        let there = (p * (1.0 - a) + q * a) * (1.0 - b) + (r * (1.0 - a) + s * a) * b;
        (there, ((q - p) * (1.0 - b) + (s - r) * b) / self.cell, ((r - p) * (1.0 - a) + (s - q) * a) / self.cell)
    }
}

// A block on the ground under it: it leans with the slope and stands on the highest place under its foot, so that none of it is in the ground.
pub fn stand(b: &Block, field: &Field) -> Pose {
    const N: i32 = 3; // places to each side
    let mut here: Vec<(f64, f64, f64)> = Vec::new();
    let (mut mean, mut along, mut out, mut uu) = (0.0, 0.0, 0.0, 0.0);
    for j in -N..(N + 1) {
        for i in -N..(N + 1) {
            let (u, v) = (i as f64 / N as f64, j as f64 / N as f64);
            let p = add(add(b.foot, b.right, u * b.half[0]), b.front, v * b.half[2]);
            let g = field.at(p[0], p[2]).0;
            mean += g;
            along += g * u;
            out += g * v;
            uu += u * u;
            here.push((u, v, g));
        }
    }
    mean = mean / here.len() as f64;
    let a = (along / (uu * b.half[0])).max(-STEEPEST).min(STEEPEST);
    let c = (out / (uu * b.half[2])).max(-STEEPEST).min(STEEPEST);
    let up = [0.0, 1.0, 0.0];
    let r = unit(add(b.right, up, a));
    let f = add(b.front, up, c);
    let f = unit(add(f, r, -dot(f, r)));
    let u = cross(f, r);
    // (the foot is as wide as the block whatever its slope, so it reaches a little less far over the ground than was looked at)
    let over = here.iter().map(|h| h.2 - (mean + a * h.0 * b.half[0] + c * h.1 * b.half[2])).fold(0.0, f64::max);
    Pose { at: add([b.foot[0], mean + over, b.foot[2]], u, b.half[1]), turn: turn_of([r, u, f]) }
}

struct Body {
    at: V,
    turn: [f64; 4],
    v: V,
    w: V,
    half: V,
    slim: f64, // half the width towards its neighbours: letters may stand with their boxes in one another
    one_over: V, // the moment of inertia about its own axes
    still: f64,
    rests: bool,
    lets_go: f64,
}

struct Touch {
    a: usize,
    b: Option<usize>, // None: the ground
    ra: V,
    rb: V,
    n: V, // away from b
    t: [V; 2],
    want: f64, // the speed along n that is to be left
    push: f64,
    rub: [f64; 2],
}

fn spun(b: &Body, l: V) -> V {
    // the inverse of the inertia tensor times l
    let a = axes(b.turn);
    let mut out = [0.0; 3];
    for k in 0..3 {
        out = add(out, a[k], dot(a[k], l) * b.one_over[k]);
    }
    out
}

fn speed(b: &Body, r: V) -> V {
    add(b.v, cross(b.w, r), 1.0)
}

impl Touch {
    fn gives(&self, bodies: &[Body], d: V) -> f64 {
        let mut m = 0.0;
        for (who, r) in [(Some(self.a), self.ra), (self.b, self.rb)] {
            if let Some(i) = who.filter(|i| !bodies[*i].rests) {
                m += 1.0 + dot(cross(spun(&bodies[i], cross(r, d)), r), d);
            }
        }
        if m > 0.0 { 1.0 / m } else { 0.0 }
    }

    fn slides(&self, bodies: &[Body]) -> V {
        let a = speed(&bodies[self.a], self.ra);
        self.b.map_or(a, |b| add(a, speed(&bodies[b], self.rb), -1.0))
    }

    fn kick(&self, bodies: &mut [Body], d: V, j: f64) {
        for (who, r, k) in [(Some(self.a), self.ra, j), (self.b, self.rb, -j)] {
            if let Some(i) = who.filter(|i| !bodies[*i].rests) {
                let turn = spun(&bodies[i], cross(r, d));
                bodies[i].v = add(bodies[i].v, d, k);
                bodies[i].w = add(bodies[i].w, turn, k);
            }
        }
    }
}

// All blocks are let go `high` above the place where each would stand, one after another, `loose` (0 to 1) out of true.
pub fn drop(blocks: &[Block], field: &Field, high: f64, loose: f64, apart: f64, gravity: f64, seed: u32) -> Vec<Track> {
    let mut dice = Rng::new(seed);
    let mut any = || dice.next_f32() as f64 * 2.0 - 1.0;
    let mut bodies: Vec<Body> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let on = stand(b, field);
        let mut slim = b.half[0];
        for j in [i.wrapping_sub(1), i + 1] {
            if let Some(o) = blocks.get(j) {
                let gap = dot(add(o.foot, b.foot, -1.0), b.right).abs() - b.half[0] - o.half[0];
                slim = slim.min(b.half[0] + (gap * 0.5).min(0.0));
            }
        }
        // (straight down, with the slope it would stand on: most stay on their feet)
        let level = if loose > 0.0 { turn_of([b.right, [0.0, 1.0, 0.0], b.front]) } else { on.turn };
        let tilt = whole([1.0, any() * loose, any() * loose * 0.6, any() * loose]);
        let h = b.half;
        bodies.push(Body {
            at: add(on.at, [0.0, 1.0, 0.0], high),
            turn: whole(times(tilt, level)),
            v: [0.0; 3],
            w: [any() * loose * 2.0, any() * loose, any() * loose * 2.0],
            half: h,
            slim: slim.max(h[0] * 0.3),
            one_over: [3.0 / (h[1] * h[1] + h[2] * h[2]), 3.0 / (h[0] * h[0] + h[2] * h[2]), 3.0 / (h[0] * h[0] + h[1] * h[1])],
            still: 0.0,
            rests: false,
            lets_go: i as f64 * apart,
        });
    }
    let mut tracks: Vec<Track> = bodies.iter().map(|b| Track { starts: b.lets_go, poses: vec![Pose { at: b.at, turn: b.turn }] }).collect();
    let last = blocks.len() as f64 * apart;
    let size = blocks.iter().map(|b| b.half[1]).fold(1.0e9, f64::min);
    let slop = size * 0.004;
    let slow = 0.03 * gravity * 0.1; // (3 cm a second, in the units gravity has)
    let steps = ((LONGEST + last) / STEP) as usize;
    for k in 1..(steps + 1) {
        let t = k as f64 * STEP;
        let awake = |b: &Body| t > b.lets_go && !b.rests;
        for b in bodies.iter_mut() {
            if t > b.lets_go && !b.rests {
                b.v[1] -= gravity * STEP;
                let tired = if t > last + TIRES { 4.0 } else { 0.0 };
                b.v = add([0.0; 3], b.v, 1.0 - (0.05 + tired) * STEP);
                b.w = add([0.0; 3], b.w, 1.0 - (0.6 + tired) * STEP);
            }
        }
        let mut all: Vec<Touch> = Vec::new();
        for i in 0..bodies.len() {
            if !awake(&bodies[i]) {
                continue;
            }
            let b = &bodies[i];
            let a = axes(b.turn);
            for c in 0..27 {
                let e = [(c % 3) as f64 - 1.0, (c / 3 % 3) as f64 - 1.0, (c / 9) as f64 - 1.0];
                let edge = e.iter().filter(|x| **x != 0.0).count();
                if edge < 2 {
                    continue; // the corners, and the middles of the edges
                }
                let r = add(add(add([0.0; 3], a[0], e[0] * b.half[0]), a[1], e[1] * b.half[1]), a[2], e[2] * b.half[2]);
                let p = add(b.at, r, 1.0);
                let (g, sx, sz) = field.at(p[0], p[2]);
                let n = unit([-sx, 1.0, -sz]);
                let deep = (g - p[1]) * n[1];
                if deep > 0.0 {
                    all.push(Touch { a: i, b: None, ra: r, rb: [0.0; 3], n: n, t: [[0.0; 3]; 2], want: deep, push: 0.0, rub: [0.0; 2] });
                }
                for j in [i.wrapping_sub(2), i.wrapping_sub(1), i + 1, i + 2] {
                    if j >= bodies.len() || t <= bodies[j].lets_go {
                        continue;
                    }
                    let o = &bodies[j];
                    let q = add(add(add(b.at, a[0], e[0] * b.slim), a[1], e[1] * b.half[1]), a[2], e[2] * b.half[2]);
                    let d = add(q, o.at, -1.0);
                    let oa = axes(o.turn);
                    let mut best = (1.0e300, [0.0; 3]);
                    let mut inside = true;
                    for m in 0..3 {
                        let far = dot(d, oa[m]);
                        let left = (if m == 0 { o.slim } else { o.half[m] }) - far.abs();
                        inside = inside && left > 0.0;
                        if left < best.0 {
                            best = (left, add([0.0; 3], oa[m], if far < 0.0 { -1.0 } else { 1.0 }));
                        }
                    }
                    if inside {
                        all.push(Touch { a: i, b: Some(j), ra: add(q, b.at, -1.0), rb: d, n: best.1, t: [[0.0; 3]; 2], want: best.0, push: 0.0, rub: [0.0; 2] });
                    }
                }
            }
        }
        // what a sleeping one is struck by wakes it
        for c in all.iter() {
            if let Some(j) = c.b.filter(|j| bodies[*j].rests) {
                if dot(c.slides(&bodies), c.n) < -10.0 * slow {
                    bodies[j].rests = false;
                    bodies[j].still = 0.0;
                }
            }
        }
        for c in all.iter_mut() {
            let v = dot(c.slides(&bodies), c.n);
            let out = ((c.want - slop).max(0.0) * 0.15 / STEP).min(size * 3.0);
            c.want = out.max(if v < -gravity * 0.06 { -v * BOUNCE } else { 0.0 });
            let other = if c.n[0].abs() < 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
            let t = unit(cross(c.n, other));
            c.t = [t, cross(c.n, t)];
        }
        for _ in 0..ROUNDS {
            for c in all.iter_mut() {
                let j = (c.want - dot(c.slides(&bodies), c.n)) * c.gives(&bodies, c.n);
                let next = (c.push + j).max(0.0);
                c.kick(&mut bodies, c.n, next - c.push);
                c.push = next;
                for m in 0..2 {
                    let j = -dot(c.slides(&bodies), c.t[m]) * c.gives(&bodies, c.t[m]);
                    let most = GRIP * c.push;
                    let next = (c.rub[m] + j).max(-most).min(most);
                    c.kick(&mut bodies, c.t[m], next - c.rub[m]);
                    c.rub[m] = next;
                }
            }
        }
        let mut done = true;
        for (i, b) in bodies.iter_mut().enumerate() {
            if t <= b.lets_go {
                done = false;
                continue;
            }
            if !b.rests {
                b.at = add(b.at, b.v, STEP);
                let q = times([0.0, b.w[0], b.w[1], b.w[2]], b.turn);
                b.turn = whole([b.turn[0] + q[0] * 0.5 * STEP, b.turn[1] + q[1] * 0.5 * STEP, b.turn[2] + q[2] * 0.5 * STEP, b.turn[3] + q[3] * 0.5 * STEP]);
                let quiet = dot(b.v, b.v).sqrt() < slow && dot(b.w, b.w).sqrt() * size < slow;
                b.still = if quiet { b.still + STEP } else { 0.0 };
                if b.still > 0.35 {
                    b.rests = true;
                    b.v = [0.0; 3];
                    b.w = [0.0; 3];
                }
                done = done && b.rests;
            }
            // (each on its own clock, from the moment it is let go)
            let own = k - (b.lets_go / STEP).floor() as usize;
            if own % EVERY == 0 {
                tracks[i].poses.push(Pose { at: b.at, turn: b.turn });
            }
        }
        if done {
            break;
        }
    }
    tracks
}

// How deep the lowest corner of a pose is in the ground.
pub fn sunk(p: &Pose, half: V, field: &Field) -> f64 {
    let a = axes(p.turn);
    let mut most = -1.0e300;
    for c in 0..8 {
        let e = [(c % 2) as f64 * 2.0 - 1.0, (c / 2 % 2) as f64 * 2.0 - 1.0, (c / 4) as f64 * 2.0 - 1.0];
        let q = add(add(add(p.at, a[0], e[0] * half[0]), a[1], e[1] * half[1]), a[2], e[2] * half[2]);
        most = f64::max(most, field.at(q[0], q[2]).0 - q[1]);
    }
    most
}
