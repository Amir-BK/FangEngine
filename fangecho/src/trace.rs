// trace - which echoes come back to an ear, how long and dull the place rings and how much sky is open, found by rays.
// A fixed set of rays goes out from the ear and bounces off the walls. Each carries a share of a sound's strength, in a low and a high band, and loses
// what the walls swallow. At every bounce it is worked out what of it comes back to the ear from there, when and from where. The answer to "which
// walls slap straight back" is worked out exactly, from the walls the rays saw first. A look is done a few rays at a time.

use fang::math::{cos, exp2, sin, TWO_PI};

use crate::scene::{finite, stuff_of, STUFFS};
use crate::{Scene, SPEED};

pub const ECHOES: usize = 12;

// One echo: how long after the sound, how strong (of the sound at 1 m), where it comes from (from the ear, length 1) and the highest pitch left.
#[derive(Clone, Copy)]
pub struct Echo {
    pub late: f32,
    pub gain: f32,
    pub from: [f32; 3],
    pub hz: f32,
}

// What a look gives. The first `count` echoes are real, in the order they arrive.
#[derive(Clone, Copy)]
pub struct Answer {
    pub echoes: [Echo; ECHOES],
    pub count: usize,
    pub rest: f32,  // how strong all is that is not in an echo,
    pub after: f32, // and when it begins, in seconds
    pub long: f32,  // seconds until the ringing is 60 dB down
    pub damp: f32,  // Hz: above this it is gone sooner
    pub open: f32,  // the share of the sound that goes off into the sky
}

const SILENT: Echo = Echo { late: 0.0, gain: 0.0, from: [1.0, 0.0, 0.0], hz: 18000.0 };
const NONE: Answer = Answer { echoes: [SILENT; ECHOES], count: 0, rest: 0.0, after: 0.0, long: 0.08, damp: 12000.0, open: 0.0 };

// For each stuff: the share of a sound's strength it swallows, low and high, and the share it throws back every which way and not as a mirror does.
// In the order of the stuffs: plaster (with the small things of a room), brick, wood, stone, metal, grass, glass, furniture.
const SWALLOW_LOW: [f32; STUFFS] = [0.12, 0.03, 0.11, 0.02, 0.04, 0.30, 0.12, 0.35];
const SWALLOW_HIGH: [f32; STUFFS] = [0.28, 0.06, 0.16, 0.022, 0.06, 0.65, 0.06, 0.6];
const SCATTER: [f32; STUFFS] = [0.4, 0.3, 0.35, 0.2, 0.15, 0.7, 0.1, 0.8];

const AIR: f32 = 0.004; // what the air takes of the high band, per metre, in halvings
const FAR: f32 = 180.0; // a ray that meets nothing this far has gone to the sky
const BOUNCES: usize = 24;
const LAST: f32 = 1.5; // seconds followed
const BIN: f32 = 0.004; // of the record of what arrives
const BINS: usize = 375;
const EARLY: usize = 150; // echoes are sought in the first 0.6 s
const APART: f32 = 0.008; // no two echoes nearer in time than this
const STEP: f32 = 0.01; // of the record of what is still on its way
const STEPS: usize = 150;
const OFF: f32 = 0.002; // a bounce starts this far off the wall
const GONE: f32 = 3.0; // metres a ray flies on into the sky before it counts as lost
const MOST: usize = 100000;

#[derive(Clone, Copy)]
struct Bin {
    low: f32,
    high: f32,
    when: f32, // low times the time it arrives
    from: [f32; 3],
}

const EMPTY: Bin = Bin { low: 0.0, high: 0.0, when: 0.0, from: [0.0; 3] };

// Strength on its way in the rays once they have met something, through time: how much flew (times seconds), how much was lost, and how much was no longer followed.
struct Flight {
    flown: Vec<f32>,
    lost: Vec<f32>,
    dropped: Vec<f32>,
}

impl Flight {
    fn new() -> Flight {
        Flight { flown: vec![0.0; STEPS], lost: vec![0.0; STEPS], dropped: vec![0.0; STEPS] }
    }

    fn clear(&mut self) {
        for k in 0..STEPS {
            self.flown[k] = 0.0;
            self.lost[k] = 0.0;
            self.dropped[k] = 0.0;
        }
    }

    fn fly(&mut self, from: f32, to: f32, e: f32) {
        let first = step_of(from);
        let last = step_of(to);
        for k in first..=last {
            let a = from.max(k as f32 * STEP);
            let b = to.min((k + 1) as f32 * STEP);
            if b > a {
                self.flown[k] += e * (b - a);
            }
        }
    }

    // Seconds to -60 dB. The loss of each moment is weighed against what was flying then, so that a ray no longer followed does not pass for silence.
    fn ringing(&self) -> f32 {
        let mut down = vec![0.0f32; STEPS]; // dB, by the end of each moment
        let mut used = 0usize;
        let mut first = STEPS;
        let mut db = 0.0f32;
        let mut gone = 0.0f32;
        for k in 0..STEPS {
            let flying = self.flown[k] / STEP;
            if first == STEPS {
                if !(flying > 1.0e-4) {
                    continue; // nothing has met a wall yet
                }
                first = k;
            }
            // With more dropped than still flying, what is left no longer stands for the whole.
            if !(flying > 1.0e-4) || gone > 4.0 * flying {
                break;
            }
            db += 4.3429 * (self.lost[k] / flying);
            down[k] = db;
            gone += self.dropped[k];
            used = k + 1;
            if db > 25.0 {
                break;
            }
        }
        if first == STEPS {
            return 0.0;
        }
        if used <= first || !(db > 0.01) {
            return 20.0;
        }
        // A straight line through the stretch from -5 to -25 dB, or through what there is of it.
        let from = if db >= 15.0 { 5.0 } else { db * 0.2 };
        let (mut n, mut st, mut sd, mut stt, mut std) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for k in first..used {
            if down[k] >= from && down[k] <= 25.0 {
                let t = (k + 1) as f32 * STEP;
                n += 1.0;
                st += t;
                sd += down[k];
                stt += t * t;
                std += t * down[k];
            }
        }
        let spread = n * stt - st * st;
        let slope = if n >= 3.0 && spread > 1.0e-6 { (n * std - st * sd) / spread } else { db / ((used - first) as f32 * STEP) };
        if slope > 3.0 {
            60.0 / slope
        } else {
            20.0
        }
    }
}

fn step_of(t: f32) -> usize {
    ((t / STEP).max(0.0) as usize).min(STEPS - 1)
}

// An even number between 0 and 1 that is always the same for the same ray, bounce and use.
fn draw(ray: u32, bounce: u32, what: u32) -> f32 {
    let mut h = ray.wrapping_mul(0x9E37_79B1) ^ bounce.wrapping_mul(0x85EB_CA6B) ^ what.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 / 16777216.0
}

// Point i of n spread evenly over a ball (a Fibonacci spiral).
fn around(i: usize, n: usize) -> [f32; 3] {
    let z = 1.0 - (2 * i + 1) as f32 / n as f32;
    let turn = (i as f32 * 0.381966).fract() * TWO_PI;
    let r = (1.0 - z * z).max(0.0).sqrt();
    [r * cos(turn), r * sin(turn), z]
}

fn unit(v: [f32; 3], otherwise: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1.0e-12 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        otherwise
    }
}

fn pitch(low: f32, high: f32) -> f32 {
    let share = if low > 0.0 { (high / low).max(0.0).min(1.0) } else { 1.0 };
    (500.0 * exp2(5.0 * share.sqrt())).min(16000.0)
}

pub struct Tracer {
    rays: usize,
    next: usize,
    looking: bool,
    ear: [f32; 3],
    bins: Vec<Bin>,
    low: Flight,
    high: Flight,
    seen: Vec<u8>, // for each wall the faces that a ray saw straight from the ear, one bit each
    sky: f32,      // strength gone to the sky
    lost: f32,     // strength lost, the sky's part too
    cut: f32,      // strength left in rays that were no longer followed
    last: Answer,
}

impl Tracer {
    pub fn new(rays: usize) -> Tracer {
        let rays = rays.max(1).min(MOST);
        Tracer { rays, next: 0, looking: false, ear: [0.0; 3], bins: vec![EMPTY; BINS], low: Flight::new(), high: Flight::new(), seen: Vec::new(), sky: 0.0, lost: 0.0, cut: 0.0, last: NONE }
    }

    // Starts a look from here. What the last one gave stays the answer until this one is complete.
    pub fn begin(&mut self, ear: [f32; 3]) {
        self.ear = ear;
        self.next = 0;
        self.looking = true;
        for k in 0..BINS {
            self.bins[k] = EMPTY;
        }
        self.low.clear();
        self.high.clear();
        self.seen.clear();
        self.sky = 0.0;
        self.lost = 0.0;
        self.cut = 0.0;
    }

    // Follows the next `rays` rays. True once the look is complete (or none was begun).
    pub fn step(&mut self, scene: &Scene, rays: usize) -> bool {
        if !self.looking {
            return true;
        }
        if !finite(self.ear) {
            self.last = NONE;
            self.looking = false;
            return true;
        }
        if self.seen.len() < scene.count() {
            self.seen.resize(scene.count(), 0u8);
        }
        let end = self.next + rays.min(self.rays - self.next);
        while self.next < end {
            self.ray(scene, self.next);
            self.next += 1;
        }
        if self.next < self.rays {
            return false;
        }
        self.mirrors(scene);
        self.last = self.sum_up();
        self.looking = false;
        true
    }

    pub fn answer(&self) -> Answer {
        self.last
    }

    fn arrive(&mut self, t: f32, low: f32, high: f32, from: [f32; 3]) {
        if !(t >= 0.0 && t < LAST && low > 0.0) {
            return;
        }
        let b = &mut self.bins[((t / BIN) as usize).min(BINS - 1)];
        b.low += low;
        b.high += high;
        b.when += low * t;
        for a in 0..3 {
            b.from[a] += from[a] * low;
        }
    }

    fn ray(&mut self, scene: &Scene, ray: usize) {
        let ear = self.ear;
        let each = 4.0 / self.rays as f32; // strength sent per ray (4 pi in all, so that it is 1 at 1 m), over the pi of the way back
        let mut at = ear;
        let mut dir = around(ray, self.rays);
        let mut path = 0.0f32;
        let (mut low, mut high) = (1.0f32, 1.0f32);
        for bounce in 0..BOUNCES {
            let t0 = path / SPEED;
            let m = match scene.first(at, dir, FAR) {
                Some(m) => m,
                None => {
                    // A ray that never met anything has nothing to do with the ringing.
                    if bounce > 0 {
                        let t1 = t0 + GONE / SPEED;
                        self.low.fly(t0, t1, low);
                        self.high.fly(t0, t1, high);
                        self.low.lost[step_of(t1)] += low;
                        self.high.lost[step_of(t1)] += high;
                    }
                    self.sky += low;
                    self.lost += low;
                    return;
                }
            };
            path += m.far;
            let t1 = path / SPEED;
            if bounce > 0 {
                self.low.fly(t0, t1.min(LAST), low);
                self.high.fly(t0, t1.min(LAST), high);
            }
            if t1 >= LAST {
                self.cut += low;
                return;
            }
            let ground = m.solid == usize::MAX;
            if bounce == 0 && !ground && m.solid < self.seen.len() {
                self.seen[m.solid] |= 1u8 << scene.face_of(m.solid, m.n);
            }
            let stuff = stuff_of(scene.stuff_met(&m));
            let new_low = low * (1.0 - SWALLOW_LOW[stuff]);
            let new_high = high * (1.0 - SWALLOW_HIGH[stuff]) * exp2(-AIR * m.far);
            if bounce > 0 {
                self.low.lost[step_of(t1)] += low - new_low;
                self.high.lost[step_of(t1)] += high - new_high;
            }
            self.lost += low - new_low;
            low = new_low;
            high = new_high;
            let p = [
                at[0] + dir[0] * m.far + m.n[0] * OFF,
                at[1] + dir[1] * m.far + m.n[1] * OFF,
                at[2] + dir[2] * m.far + m.n[2] * OFF,
            ];
            // What comes back from here. The ground straight from the ear is one's own feet and the soil round them: not heard.
            if !(ground && bounce == 0) {
                let v = [ear[0] - p[0], ear[1] - p[1], ear[2] - p[2]];
                let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let total = path + r;
                let facing = if r > 0.0 { (m.n[0] * v[0] + m.n[1] * v[1] + m.n[2] * v[2]) / r } else { 0.0 };
                if facing > 0.0 && total < LAST * SPEED && !(ground && total < 3.0) && !scene.blocked(ear, p) {
                    // Near by, one lucky ray would count for far too much; the more so off the ground, late in its way.
                    let d = if ground { r.max(3.0).max(0.5 * path) } else { r.max(1.0) };
                    // What a wall seen straight throws back as a mirror does is counted apart, in `mirrors`.
                    let share = if bounce == 0 { SCATTER[stuff] } else { 1.0 };
                    let k = each * share * facing / (d * d);
                    self.arrive(total / SPEED, low * k, high * k * exp2(-AIR * r), [-v[0] / r, -v[1] / r, -v[2] / r]);
                }
            }
            if low < 1.0e-5 && high < 1.0e-5 {
                return;
            }
            let along = dir[0] * m.n[0] + dir[1] * m.n[1] + dir[2] * m.n[2];
            let mirror = [dir[0] - 2.0 * along * m.n[0], dir[1] - 2.0 * along * m.n[1], dir[2] - 2.0 * along * m.n[2]];
            let (i, b) = (ray as u32, bounce as u32);
            dir = if draw(i, b, 0) < SCATTER[stuff] {
                // Scattered: more of it straight out than along the wall (Lambert).
                let z = 1.0 - 2.0 * draw(i, b, 1);
                let turn = draw(i, b, 2) * TWO_PI;
                let s = (1.0 - z * z).max(0.0).sqrt();
                unit([m.n[0] + s * cos(turn), m.n[1] + s * sin(turn), m.n[2] + z], mirror)
            } else {
                mirror
            };
            at = p;
        }
        self.cut += low;
        let k = step_of(path / SPEED);
        self.low.dropped[k] += low;
        self.high.dropped[k] += high;
    }

    // The walls that throw the sound straight back: where the line from the ear meets a face squarely, and nothing stands before it.
    fn mirrors(&mut self, scene: &Scene) {
        let ear = self.ear;
        for i in 0..self.seen.len() {
            for face in 0..6u8 {
                if self.seen[i] & (1u8 << face) == 0 {
                    continue;
                }
                if let Some((foot, n, away, stuff)) = scene.square_on(i, face, ear) {
                    let p = [foot[0] + n[0] * OFF, foot[1] + n[1] * OFF, foot[2] + n[2] * OFF];
                    if scene.blocked(ear, p) {
                        continue;
                    }
                    let s = stuff_of(stuff);
                    let d = 2.0 * away.max(0.5);
                    let k = (1.0 - SCATTER[s]) / (d * d);
                    let high = k * (1.0 - SWALLOW_HIGH[s]) * exp2(-AIR * d);
                    self.arrive(2.0 * away / SPEED, k * (1.0 - SWALLOW_LOW[s]), high, [-n[0], -n[1], -n[2]]);
                }
            }
        }
    }

    fn sum_up(&self) -> Answer {
        let mut a = NONE;
        let mut used = vec![false; BINS];   // bins that went into an echo
        let mut passed = vec![false; BINS]; // peaks too near a stronger one to be an echo of their own: they stay with the rest
        // The strongest peaks first.
        while a.count < ECHOES {
            let mut best = EARLY;
            let mut most = 1.0e-8f32;
            for k in 0..EARLY {
                let e = self.bins[k].low;
                if used[k] || passed[k] || !(e > most) || (k > 0 && self.bins[k - 1].low > e) || self.bins[k + 1].low > e {
                    continue;
                }
                best = k;
                most = e;
            }
            if best == EARLY {
                break;
            }
            let mut sum = EMPTY;
            for k in best.max(1) - 1..=best + 1 {
                if !used[k] {
                    let b = self.bins[k];
                    sum.low += b.low;
                    sum.high += b.high;
                    sum.when += b.when;
                    for c in 0..3 {
                        sum.from[c] += b.from[c];
                    }
                }
            }
            let late = sum.when / sum.low;
            let mut near = false;
            for j in 0..a.count {
                if (a.echoes[j].late - late).abs() < APART {
                    near = true;
                }
            }
            if near {
                passed[best] = true;
                continue;
            }
            for k in best.max(1) - 1..=best + 1 {
                used[k] = true;
            }
            a.echoes[a.count] = Echo { late, gain: sum.low.sqrt(), from: unit(sum.from, [0.0, 0.0, 1.0]), hz: pitch(sum.low, sum.high) };
            a.count += 1;
        }
        // In the order they arrive.
        for i in 1..a.count {
            let mut j = i;
            while j > 0 && a.echoes[j - 1].late > a.echoes[j].late {
                let t = a.echoes[j - 1];
                a.echoes[j - 1] = a.echoes[j];
                a.echoes[j] = t;
                j -= 1;
            }
        }
        // All that is in no echo.
        let mut rest = 0.0f32;
        let mut left = vec![0.0f32; BINS];
        for k in 0..BINS {
            if !used[k] {
                left[k] = self.bins[k].low;
                rest += left[k];
            }
        }
        if rest > 0.0 {
            let mut so_far = 0.0f32;
            for k in 0..BINS {
                so_far += left[k];
                if so_far >= 0.05 * rest {
                    a.after = k as f32 * BIN;
                    break;
                }
            }
        }
        // Rays that were no longer followed would still have given back, about as much for their strength as the others.
        let more = if self.lost > 0.0 { (1.0 + self.cut / self.lost).min(4.0) } else { 1.0 };
        a.rest = (rest * more).sqrt();
        let low = self.low.ringing();
        let high = self.high.ringing();
        a.long = low.max(0.08).min(4.0);
        let share = if low > 0.0 { (high / low).max(0.0).min(1.0) } else { 1.0 };
        a.damp = (500.0 * exp2(4.585 * share.sqrt())).max(500.0).min(12000.0);
        a.open = (self.sky / self.rays as f32).max(0.0).min(1.0);
        a
    }
}
