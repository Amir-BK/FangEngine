// stagepath - the curves of a scene (docs/design/scenes.md): a smooth line through its points, measured, so that one can go along it at an even pace.
// Centripetal Catmull-Rom: it goes through every point and makes no loops where two lie close together. Pure: numbers in, numbers out, game units.

const FINE: usize = 24; // straight pieces between two points
const SAME: f64 = 0.01; // points nearer to each other than this are one

pub struct Path {
    pub closed: bool,
    dots: Vec<[f64; 3]>, // the curve as short straight pieces,
    far: Vec<f64>,       // and how far along each of them is
    knots: Vec<usize>,   // which of them are the points it was made through
}

pub fn between(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

pub fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

// The point k (0..1) of the way from b to c, with a before and d after them.
fn curve(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3], k: f64) -> [f64; 3] {
    let t1 = apart(a, b).sqrt().max(1.0e-3);
    let t2 = t1 + apart(b, c).sqrt().max(1.0e-3);
    let t3 = t2 + apart(c, d).sqrt().max(1.0e-3);
    let t = t1 + (t2 - t1) * k;
    let ab = between(a, b, t / t1);
    let bc = between(b, c, (t - t1) / (t2 - t1));
    let cd = between(c, d, (t - t2) / (t3 - t2));
    let abc = between(ab, bc, t / t2);
    let bcd = between(bc, cd, (t - t1) / (t3 - t1));
    between(abc, bcd, (t - t1) / (t2 - t1))
}

impl Path {
    pub fn through(points: &[[f64; 3]], closed: bool) -> Path {
        let mut p: Vec<[f64; 3]> = Vec::new();
        for q in points.iter() {
            if p.last().map_or(true, |l| apart(*l, *q) > SAME) {
                p.push(*q);
            }
        }
        if closed && p.len() > 2 && apart(p[0], p[p.len() - 1]) <= SAME {
            p.pop();
        }
        let n = p.len();
        let closed = closed && n > 2;
        let mut dots: Vec<[f64; 3]> = Vec::new();
        let mut knots: Vec<usize> = Vec::new();
        if n > 0 {
            knots.push(0);
            dots.push(p[0]);
        }
        let legs = if closed { n } else if n > 0 { n - 1 } else { 0 };
        for i in 0..legs {
            let (b, c) = (p[i], p[(i + 1) % n]);
            // beyond an open end the line goes straight on
            let a = if i > 0 { p[i - 1] } else if closed { p[n - 1] } else { between(b, c, -1.0) };
            let d = if i + 2 < n { p[i + 2] } else if closed { p[(i + 2) % n] } else { between(b, c, 2.0) };
            for k in 1..(FINE + 1) {
                dots.push(if k == FINE { c } else { curve(a, b, c, d, (k as f64) / (FINE as f64)) });
            }
            knots.push(dots.len() - 1);
        }
        Path::along(dots, knots, closed)
    }

    fn along(dots: Vec<[f64; 3]>, knots: Vec<usize>, closed: bool) -> Path {
        let mut far: Vec<f64> = Vec::new();
        let mut sum = 0.0;
        for i in 0..dots.len() {
            if i > 0 {
                sum += apart(dots[i - 1], dots[i]);
            }
            far.push(sum);
        }
        Path { closed: closed, dots: dots, far: far, knots: knots }
    }

    // How far along each of its points is.
    pub fn knots(&self) -> Vec<f64> {
        self.knots.iter().map(|k| self.far[*k]).collect()
    }

    // The same way over the ground, higher by `lift`, whose values stand for places at even distances from its beginning to its end.
    pub fn raised(&self, lift: &[f64]) -> Path {
        let n = lift.len().max(2) - 1;
        let mut dots = Vec::new();
        for i in 0..(n + 1) {
            let mut p = self.at(self.length() * (i as f64) / (n as f64) - if self.closed && i == n { 1.0e-6 } else { 0.0 });
            p[2] += lift.get(i).map_or(0.0, |l| *l);
            dots.push(p);
        }
        Path::along(dots, Vec::new(), self.closed)
    }

    // Which way it goes at a dot, of length one.
    fn heads(&self, i: usize) -> [f64; 3] {
        let last = self.dots.len() - 1;
        let (a, b) = if self.closed && (i == 0 || i == last) { (last - 1, 1) } else { (i.max(1) - 1, (i + 1).min(last)) };
        let (p, q) = (self.dots[a], self.dots[b]);
        let l = apart(p, q).max(1.0e-9);
        [(q[0] - p[0]) / l, (q[1] - p[1]) / l, (q[2] - p[2]) / l]
    }

    pub fn length(&self) -> f64 {
        self.far.last().map_or(0.0, |l| *l)
    }

    // The point so far along: before the beginning and after the end it is those, and on a closed one it goes round.
    pub fn at(&self, s: f64) -> [f64; 3] {
        let n = self.dots.len();
        if n == 0 {
            return [0.0; 3];
        }
        let whole = self.length();
        let mut s = s;
        if self.closed && whole > 0.0 {
            s = s - (s / whole).floor() * whole;
        }
        if n == 1 || !(s > 0.0) {
            return self.dots[0];
        }
        if s >= whole {
            return self.dots[n - 1];
        }
        let (mut lo, mut hi) = (0usize, n - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.far[mid] <= s {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let leg = self.far[hi] - self.far[lo];
        if !(leg > 0.0) {
            return self.dots[lo];
        }
        // (rounded between the dots too: a straight piece after another gives a camera a small knock at each)
        let k = (s - self.far[lo]) / leg;
        let (a, b, u, v) = (self.dots[lo], self.dots[hi], self.heads(lo), self.heads(hi));
        let (k2, k3) = (k * k, k * k * k);
        let (ha, hu, hb, hv) = (2.0 * k3 - 3.0 * k2 + 1.0, (k3 - 2.0 * k2 + k) * leg, 3.0 * k2 - 2.0 * k3, (k3 - k2) * leg);
        [a[0] * ha + u[0] * hu + b[0] * hb + v[0] * hv, a[1] * ha + u[1] * hu + b[1] * hb + v[1] * hv, a[2] * ha + u[2] * hu + b[2] * hb + v[2] * hv]
    }

    // Which way it goes there, not of length one: looked at over `reach` to each side, so that the short straight pieces do not show.
    pub fn way(&self, s: f64, reach: f64) -> [f64; 3] {
        let (mut from, mut to) = (s - reach, s + reach);
        if !self.closed {
            let whole = self.length();
            let r = reach.min(whole * 0.5);
            from = from.max(0.0).min(whole - r);
            to = to.min(whole).max(r);
        }
        let (a, b) = (self.at(from), self.at(to));
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    }

    // How far along the point nearest to p is, over the ground.
    pub fn nearest(&self, p: [f64; 3]) -> f64 {
        let mut best = (1.0e300, 0.0);
        for i in 0..self.dots.len() {
            let q = self.dots[i];
            let d = (q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]);
            if d < best.0 {
                best = (d, self.far[i]);
            }
        }
        best.1
    }
}
