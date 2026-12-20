// hrc - 2D global illumination by "reciprocal holographic radiance cascades".
//
// The algorithm is Orion Reed's (https://orionreed.github.io/radiance/reciprocal-hrc/); this file is an independent
// implementation written from his published description and 30-line PyTorch listing. Where his listing differentiates an
// energy with autograd, this one runs the transposed merge by hand ("the merge down is the merge up read backwards").
//
// Every cell has an emission (RGB) and an opacity. Rays run "down" the grid. A ray keeps three things: the light leaving its
// far end (a), the light leaving its near end (b) and its transmittance (t). Level 0 holds half-cell rays; each merge joins
// a ray over the even row with one over the odd row into a ray twice as long, for every slope D in -L..L, averaging the two
// ways of splitting D into two half slopes. The energy of a line is the light its first half sends forward times the light
// its second half sends back, weighted by the angle the slope stands for; the fluence of a cell is the derivative of the
// total energy by its emission, which the backward pass computes. `solve` handles lines within 45 degrees of "down"; calling
// it again on the transposed grid gives the rest.

use fang::math::atan;

struct Level {
    l: i32,       // slopes are -l..l
    rows: usize,
    a: Vec<f32>,  // light leaving the far end, 3 per ray
    b: Vec<f32>,  // light leaving the near end, 3 per ray
    t: Vec<f32>,  // transmittance
    ga: Vec<f32>, // derivative of the energy by a
    gb: Vec<f32>, // ... by b
}

impl Level {
    fn new(l: i32, rows: usize, w1: usize) -> Level {
        let n = ((2 * l + 1) as usize) * rows * w1;
        Level { l: l, rows: rows, a: vec![0.0; n * 3], b: vec![0.0; n * 3], t: vec![0.0; n], ga: vec![0.0; n * 3], gb: vec![0.0; n * 3] }
    }
}

pub struct Solver {
    pub h: usize, // rows; a power of two
    pub w: usize,
    w1: usize, // w + 1: one dark opaque column that the wrapped shifts run into
    levels: Vec<Level>,
    cone: Vec<Vec<f32>>, // cone[j][D + L] for the merge into level j
}

// The angle that slope D stands for at length l, halved (each slope is joined twice).
fn cone(l: i32, d: i32) -> f32 {
    let lf = l as f32;
    let hi = (((d as f32) + 0.5) / lf).min(1.0);
    let lo = (((d as f32) - 0.5) / lf).max(-1.0);
    (atan(hi) - atan(lo)) * 0.5
}

fn wrap(x: i32, n: i32) -> usize {
    let r = x % n;
    (if r < 0 { r + n } else { r }) as usize
}

// Joins a run of rays p (first half) with q (second half) into o, at half weight.
fn up(pa: &[f32], pb: &[f32], pt: &[f32], qa: &[f32], qb: &[f32], qt: &[f32], oa: &mut [f32], ob: &mut [f32], ot: &mut [f32]) {
    let n = pt.len();
    let pa = &pa[..n * 3];
    let pb = &pb[..n * 3];
    let qa = &qa[..n * 3];
    let qb = &qb[..n * 3];
    let qt = &qt[..n];
    let oa = &mut oa[..n * 3];
    let ob = &mut ob[..n * 3];
    let ot = &mut ot[..n];
    for i in 0..n {
        let tp = pt[i];
        let tq = qt[i];
        let k = i * 3;
        oa[k] += 0.5 * (qa[k] + tq * pa[k]);
        oa[k + 1] += 0.5 * (qa[k + 1] + tq * pa[k + 1]);
        oa[k + 2] += 0.5 * (qa[k + 2] + tq * pa[k + 2]);
        ob[k] += 0.5 * (pb[k] + tp * qb[k]);
        ob[k + 1] += 0.5 * (pb[k + 1] + tp * qb[k + 1]);
        ob[k + 2] += 0.5 * (pb[k + 2] + tp * qb[k + 2]);
        ot[i] += 0.5 * tp * tq;
    }
}

// The transpose of `up` for the same run, plus the energy term of the join (weight wd).
fn down(wd: f32, pa: &[f32], pt: &[f32], qb: &[f32], qt: &[f32], oga: &[f32], ogb: &[f32], gap: &mut [f32], gbp: &mut [f32], gaq: &mut [f32], gbq: &mut [f32]) {
    let n = pt.len();
    let pa = &pa[..n * 3];
    let qb = &qb[..n * 3];
    let qt = &qt[..n];
    let oga = &oga[..n * 3];
    let ogb = &ogb[..n * 3];
    let gap = &mut gap[..n * 3];
    let gbp = &mut gbp[..n * 3];
    let gaq = &mut gaq[..n * 3];
    let gbq = &mut gbq[..n * 3];
    for i in 0..n {
        let tp = pt[i];
        let tq = qt[i];
        for c in 0..3 {
            let k = i * 3 + c;
            let g0 = 0.5 * oga[k];
            let g1 = 0.5 * ogb[k];
            gap[k] += wd * qb[k] + g0 * tq;
            gbq[k] += wd * pa[k] + g1 * tp;
            gaq[k] += g0;
            gbp[k] += g1;
        }
    }
}

// Two runs of one array that do not overlap, both mutable: v[a..a + n] and v[b..b + n].
fn two(v: &mut [f32], a: usize, b: usize, n: usize) -> (&mut [f32], &mut [f32]) {
    if a < b {
        let (lo, hi) = v.split_at_mut(b);
        (&mut lo[a..a + n], &mut hi[..n])
    } else {
        let (lo, hi) = v.split_at_mut(a);
        let second = &mut lo[b..b + n];
        (&mut hi[..n], second)
    }
}

impl Solver {
    pub fn new(h: usize, w: usize) -> Solver {
        let w1 = w + 1;
        let mut levels: Vec<Level> = Vec::new();
        let mut cones: Vec<Vec<f32>> = Vec::new();
        levels.push(Level::new(1, 2 * h, w1));
        cones.push(Vec::new());
        let mut l: usize = 1;
        while l <= h {
            levels.push(Level::new(l as i32, h / l, w1));
            let mut c: Vec<f32> = Vec::new();
            for d in -(l as i32)..(l as i32 + 1) {
                c.push(cone(l as i32, d));
            }
            cones.push(c);
            l *= 2;
        }
        Solver { h: h, w: w, w1: w1, levels: levels, cone: cones }
    }

    // emission: h * w * 3, opacity: h * w (0..1), row-major. Adds each cell's fluence from lines within 45 degrees of the
    // row-to-row direction to `out` (h * w * 3).
    pub fn solve(&mut self, emission: &[f32], opacity: &[f32], out: &mut [f32]) {
        let h = self.h;
        let w = self.w;
        let w1 = self.w1;
        let n = self.levels.len();
        // level 0: the two halves of every cell row, for slopes -1, 0, 1 (the second half is the cell one step along)
        {
            let lv = &mut self.levels[0];
            for r in 0..3usize {
                let shift = (r as i32) - 1;
                for y in 0..h {
                    for half in 0..2usize {
                        let base = (r * lv.rows + 2 * y + half) * w1;
                        for x in 0..w1 {
                            let sx = if half == 0 { x } else { wrap((x as i32) + shift, w1 as i32) };
                            let i = base + x;
                            if sx < w {
                                let c = y * w + sx;
                                lv.a[i * 3] = emission[c * 3];
                                lv.a[i * 3 + 1] = emission[c * 3 + 1];
                                lv.a[i * 3 + 2] = emission[c * 3 + 2];
                                lv.t[i] = 1.0 - opacity[c];
                            } else {
                                lv.a[i * 3] = 0.0;
                                lv.a[i * 3 + 1] = 0.0;
                                lv.a[i * 3 + 2] = 0.0;
                                lv.t[i] = 0.0;
                            }
                            lv.b[i * 3] = lv.a[i * 3];
                            lv.b[i * 3 + 1] = lv.a[i * 3 + 1];
                            lv.b[i * 3 + 2] = lv.a[i * 3 + 2];
                        }
                    }
                }
            }
        }
        // merge up
        for j in 1..n {
            let (lo, hi) = self.levels.split_at_mut(j);
            let src = &lo[j - 1];
            let dst = &mut hi[0];
            for v in dst.a.iter_mut() {
                *v = 0.0;
            }
            for v in dst.b.iter_mut() {
                *v = 0.0;
            }
            for v in dst.t.iter_mut() {
                *v = 0.0;
            }
            let l = dst.l;
            for d in -l..(l + 1) {
                for which in 0..2 {
                    let a_s = if which == 0 { d >> 1 } else { (d + 1) >> 1 };
                    let b_s = d - a_s;
                    let pd = (a_s + src.l) as usize;
                    let qd = (b_s + src.l) as usize;
                    let dd = (d + l) as usize;
                    for k in 0..dst.rows {
                        let pb = (pd * src.rows + 2 * k) * w1;
                        let qb = (qd * src.rows + 2 * k + 1) * w1;
                        let ob = (dd * dst.rows + k) * w1;
                        // the second half starts a_s cells along, wrapping at the dark column: two straight runs
                        let x0 = wrap(a_s, w1 as i32);
                        let n1 = w1 - x0;
                        up(&src.a[pb * 3..(pb + n1) * 3], &src.b[pb * 3..(pb + n1) * 3], &src.t[pb..pb + n1], &src.a[(qb + x0) * 3..(qb + w1) * 3], &src.b[(qb + x0) * 3..(qb + w1) * 3], &src.t[qb + x0..qb + w1], &mut dst.a[ob * 3..(ob + n1) * 3], &mut dst.b[ob * 3..(ob + n1) * 3], &mut dst.t[ob..ob + n1]);
                        if x0 > 0 {
                            up(&src.a[(pb + n1) * 3..(pb + w1) * 3], &src.b[(pb + n1) * 3..(pb + w1) * 3], &src.t[pb + n1..pb + w1], &src.a[qb * 3..(qb + x0) * 3], &src.b[qb * 3..(qb + x0) * 3], &src.t[qb..qb + x0], &mut dst.a[(ob + n1) * 3..(ob + w1) * 3], &mut dst.b[(ob + n1) * 3..(ob + w1) * 3], &mut dst.t[ob + n1..ob + w1]);
                        }
                    }
                }
            }
        }
        // merge down: the same joins, transposed
        for v in self.levels[n - 1].ga.iter_mut() {
            *v = 0.0;
        }
        for v in self.levels[n - 1].gb.iter_mut() {
            *v = 0.0;
        }
        let mut j = n - 1;
        while j >= 1 {
            let (lo, hi) = self.levels.split_at_mut(j);
            let src = &mut lo[j - 1];
            let dst = &hi[0];
            for v in src.ga.iter_mut() {
                *v = 0.0;
            }
            for v in src.gb.iter_mut() {
                *v = 0.0;
            }
            let l = dst.l;
            for d in -l..(l + 1) {
                let wd = self.cone[j][(d + l) as usize];
                for which in 0..2 {
                    let a_s = if which == 0 { d >> 1 } else { (d + 1) >> 1 };
                    let b_s = d - a_s;
                    let pd = (a_s + src.l) as usize;
                    let qd = (b_s + src.l) as usize;
                    let dd = (d + l) as usize;
                    for k in 0..dst.rows {
                        let pb = (pd * src.rows + 2 * k) * w1;
                        let qb = (qd * src.rows + 2 * k + 1) * w1;
                        let ob = (dd * dst.rows + k) * w1;
                        let x0 = wrap(a_s, w1 as i32);
                        let n1 = w1 - x0;
                        {
                            let (gap, gaq) = two(&mut src.ga, pb * 3, (qb + x0) * 3, n1 * 3);
                            let (gbp, gbq) = two(&mut src.gb, pb * 3, (qb + x0) * 3, n1 * 3);
                            down(wd, &src.a[pb * 3..(pb + n1) * 3], &src.t[pb..pb + n1], &src.b[(qb + x0) * 3..(qb + w1) * 3], &src.t[qb + x0..qb + w1], &dst.ga[ob * 3..(ob + n1) * 3], &dst.gb[ob * 3..(ob + n1) * 3], gap, gbp, gaq, gbq);
                        }
                        if x0 > 0 {
                            let (gap, gaq) = two(&mut src.ga, (pb + n1) * 3, qb * 3, x0 * 3);
                            let (gbp, gbq) = two(&mut src.gb, (pb + n1) * 3, qb * 3, x0 * 3);
                            down(wd, &src.a[(pb + n1) * 3..(pb + w1) * 3], &src.t[pb + n1..pb + w1], &src.b[qb * 3..(qb + x0) * 3], &src.t[qb..qb + x0], &dst.ga[(ob + n1) * 3..(ob + w1) * 3], &dst.gb[(ob + n1) * 3..(ob + w1) * 3], gap, gbp, gaq, gbq);
                        }
                    }
                }
            }
            j -= 1;
        }
        // level 0 back to the cells; half of the derivative is the fluence
        let lv = &self.levels[0];
        for r in 0..3usize {
            let shift = (r as i32) - 1;
            for y in 0..h {
                for half in 0..2usize {
                    let base = (r * lv.rows + 2 * y + half) * w1;
                    for x in 0..w1 {
                        let sx = if half == 0 { x } else { wrap((x as i32) + shift, w1 as i32) };
                        if sx < w {
                            let i = base + x;
                            let c = y * w + sx;
                            out[c * 3] += 0.5 * (lv.ga[i * 3] + lv.gb[i * 3]);
                            out[c * 3 + 1] += 0.5 * (lv.ga[i * 3 + 1] + lv.gb[i * 3 + 1]);
                            out[c * 3 + 2] += 0.5 * (lv.ga[i * 3 + 2] + lv.gb[i * 3 + 2]);
                        }
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    // The energy of the scene (the quantity `solve` differentiates), red channel only; for checking `solve`.
    pub fn energy(&self) -> f64 {
        let w1 = self.w1;
        let mut total = 0.0f64;
        for j in 1..self.levels.len() {
            let src = &self.levels[j - 1];
            let dst = &self.levels[j];
            let l = dst.l;
            for d in -l..(l + 1) {
                let wd = self.cone[j][(d + l) as usize] as f64;
                for which in 0..2 {
                    let a_s = if which == 0 { d >> 1 } else { (d + 1) >> 1 };
                    let b_s = d - a_s;
                    let pd = (a_s + src.l) as usize;
                    let qd = (b_s + src.l) as usize;
                    for k in 0..dst.rows {
                        let pb = (pd * src.rows + 2 * k) * w1;
                        let qb = (qd * src.rows + 2 * k + 1) * w1;
                        for x in 0..w1 {
                            let q = qb + wrap((x as i32) + a_s, w1 as i32);
                            total += wd * (src.a[(pb + x) * 3] as f64) * (src.b[q * 3] as f64);
                        }
                    }
                }
            }
        }
        total
    }
}
