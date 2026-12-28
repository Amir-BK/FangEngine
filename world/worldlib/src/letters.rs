// letters - solid capitals for film titles that stand in the landscape: a heavy geometric sans, drawn here in code.
//
// Cap height 1, baseline at y = 0; round letters and pointed ones reach a little past both lines. A glyph is one or more
// shapes, each an outline and its holes, made of straight lines and elliptical arcs. The shapes are cut into triangles by
// ear clipping and pulled out in z: a flat front, a narrow 45 degree bevel round it, straight walls and a flat back.
// Every corner is shared between the faces that meet there, so a glyph is closed, without cracks or faces in one plane.

use fang::batch::Batch;
use crate::mats::MAT_ENAMEL;
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, PI};

const STEM: f32 = 0.19; // an upright stroke
const THIN: f32 = 0.165; // a level one, a little less so that it looks as heavy
const SIDE: f32 = 0.2; // a round stroke at its widest
const OVER: f32 = 0.012; // how far round letters pass the baseline and the cap line
const BEVEL: f32 = 0.02;
const ROUND: f32 = OVER + 0.5; // the radius of the full round letters

// Spacing: what each side of a letter keeps free. Two letters are this far apart, the sum of the two sides.
const FLAT: f32 = 0.08; // an upright stroke
const BOWL: f32 = 0.045; // a round side
const OPEN: f32 = 0.035; // arms and terminals
const SLOPE: f32 = 0.012; // a slanted side
const SPACE: f32 = 0.34;

// Pairs that would look apart, and what is taken out between them.
const KERNS: [(char, char, f32); 38] = [
    ('A', 'T', -0.09), ('A', 'V', -0.1), ('A', 'W', -0.07), ('A', 'Y', -0.11), ('T', 'A', -0.09), ('V', 'A', -0.1),
    ('W', 'A', -0.07), ('Y', 'A', -0.11), ('L', 'T', -0.14), ('L', 'V', -0.11), ('L', 'W', -0.09), ('L', 'Y', -0.14),
    ('L', '\'', -0.12), ('F', 'A', -0.08), ('P', 'A', -0.09), ('F', '.', -0.14), ('F', ',', -0.14), ('P', '.', -0.15),
    ('P', ',', -0.15), ('T', '.', -0.11), ('T', ',', -0.11), ('V', '.', -0.11), ('V', ',', -0.11), ('Y', '.', -0.12),
    ('Y', ',', -0.12), ('T', 'O', -0.035), ('O', 'T', -0.035), ('T', 'C', -0.035), ('Y', 'O', -0.05), ('O', 'Y', -0.05),
    ('V', 'O', -0.035), ('O', 'V', -0.035), ('A', 'C', -0.02), ('A', 'G', -0.02), ('A', 'O', -0.02), ('O', 'A', -0.02),
    ('K', 'O', -0.035), ('R', 'T', -0.02),
];

type P = [f32; 2];

// A line being drawn: corners, and arcs given by their centre, radii and angles in degrees (anticlockwise if it grows).
struct Pen {
    p: Vec<P>,
}

#[derive(Clone, Copy)]
struct Oval {
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Oval {
    Oval { x: x, y: y, rx: rx, ry: ry }
}

// An oval from its lowest to its highest point.
fn tall(x: f32, lo: f32, hi: f32, rx: f32) -> Oval {
    oval(x, (lo + hi) * 0.5, rx, (hi - lo) * 0.5)
}

impl Oval {
    fn at(&self, degrees: f32) -> P {
        let a = degrees * (PI / 180.0);
        [self.x + self.rx * cos(a), self.y + self.ry * sin(a)]
    }
    // The angle at which a point of the oval (or near it) is seen.
    fn angle(&self, p: P) -> f32 {
        atan2((p[1] - self.y) / self.ry, (p[0] - self.x) / self.rx) * (180.0 / PI)
    }
    // The angle at which a line from p, outside, just touches the oval: turned from the direction of p by `turn` (1 or -1).
    fn touch(&self, p: P, turn: f32) -> f32 {
        let x = (p[0] - self.x) / self.rx;
        let y = (p[1] - self.y) / self.ry;
        let d = x * x + y * y;
        (atan2(y, x) + turn * atan2((d - 1.0).max(0.0).sqrt(), 1.0)) * (180.0 / PI)
    }
    // Where the line through a and b crosses the oval, the one nearer to a first.
    fn cross(&self, a: P, b: P) -> (P, P) {
        let x = (a[0] - self.x) / self.rx;
        let y = (a[1] - self.y) / self.ry;
        let u = (b[0] - a[0]) / self.rx;
        let v = (b[1] - a[1]) / self.ry;
        let qa = u * u + v * v;
        let qb = x * u + y * v;
        let root = (qb * qb - qa * (x * x + y * y - 1.0)).max(0.0).sqrt();
        let t0 = (-qb - root) / qa;
        let t1 = (-qb + root) / qa;
        ([a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0], [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1])
    }
}

impl Pen {
    fn new() -> Pen {
        Pen { p: Vec::new() }
    }
    fn to(mut self, x: f32, y: f32) -> Pen {
        self.p.push([x, y]);
        self
    }
    fn pt(mut self, p: P) -> Pen {
        self.p.push(p);
        self
    }
    fn arc(mut self, o: Oval, from: f32, to: f32) -> Pen {
        let big = if o.rx > o.ry { o.rx } else { o.ry };
        let full = (20.0 + 100.0 * big).min(72.0); // corners in a whole turn
        let n = ((to - from).abs() / 360.0 * full) as u32 + 1;
        for i in 0..n + 1 {
            self.p.push(o.at(from + (to - from) * i as f32 / n as f32));
        }
        self
    }
    // A curve from the last point to `end`, drawn towards `c`, in `n` straight pieces. Next to a sharp corner a piece must
    // be longer than the bevel takes off it, or the front inside the bevel folds over.
    fn curve(mut self, c: P, end: P, n: u32) -> Pen {
        let a = self.p[self.p.len() - 1];
        for i in 1..n + 1 {
            let t = i as f32 / n as f32;
            let s = 1.0 - t;
            self.p.push([s * s * a[0] + 2.0 * s * t * c[0] + t * t * end[0], s * s * a[1] + 2.0 * s * t * c[1] + t * t * end[1]]);
        }
        self
    }
}

// Where the lines a-b and c-d meet.
fn meet(a: P, b: P, c: P, d: P) -> P {
    let u = [b[0] - a[0], b[1] - a[1]];
    let v = [d[0] - c[0], d[1] - c[1]];
    let t = ((c[0] - a[0]) * v[1] - (c[1] - a[1]) * v[0]) / (u[0] * v[1] - u[1] * v[0]);
    [a[0] + u[0] * t, a[1] + u[1] * t]
}

// The corner on the right where a round part stands on another with the same upright axis: at a height from `lo` to `hi`,
// the upper oval gets wider going up and the lower one narrower.
fn waist(under: Oval, over: Oval, lo: f32, hi: f32) -> P {
    let right = |o: Oval, y: f32| -> f32 {
        let t = (y - o.y) / o.ry;
        o.x + o.rx * (1.0 - t * t).max(0.0).sqrt()
    };
    let (mut a, mut b) = (lo, hi);
    for _ in 0..30 {
        let m = (a + b) * 0.5;
        if right(under, m) > right(over, m) {
            a = m;
        } else {
            b = m;
        }
    }
    [right(under, a), a]
}

struct Shape {
    outer: Vec<P>,
    holes: Vec<Vec<P>>,
}

struct Glyph {
    shapes: Vec<Shape>,
    left: f32,
    right: f32,
}

fn solid(pen: Pen) -> Shape {
    Shape { outer: pen.p, holes: Vec::new() }
}

fn holed(pen: Pen, holes: Vec<Pen>) -> Shape {
    let mut h = Vec::new();
    for hole in holes {
        h.push(hole.p);
    }
    Shape { outer: pen.p, holes: h }
}

fn glyph(left: f32, right: f32, shapes: Vec<Shape>) -> Glyph {
    Glyph { shapes: shapes, left: left, right: right }
}

fn one(left: f32, right: f32, pen: Pen) -> Glyph {
    glyph(left, right, vec![solid(pen)])
}

fn ring(x: f32, y: f32, rx: f32, ry: f32, wide: f32, high: f32) -> Shape {
    holed(Pen::new().arc(oval(x, y, rx, ry), 0.0, 360.0), vec![Pen::new().arc(oval(x, y, rx - wide, ry - high), 0.0, 360.0)])
}

fn dot(x: f32, y: f32) -> Shape {
    solid(Pen::new().arc(oval(x, y, 0.115, 0.115), 0.0, 360.0))
}

fn comma(x: f32, y: f32) -> Shape {
    let r = 0.115;
    let o = oval(x, y, r, r);
    let pen = Pen::new().arc(o, 0.0, 270.0).curve([x + 0.012, y - 0.205], [x - 0.088, y - 0.258], 10);
    solid(pen.to(x - 0.09, y - 0.286).to(x - 0.067, y - 0.299).to(x - 0.038, y - 0.296).curve([x + 0.125, y - 0.2], [x + r, y], 14))
}

fn tick(x: f32) -> Shape {
    solid(Pen::new().to(x, 1.0).to(x + 0.035, 0.65).to(x + 0.145, 0.65).to(x + 0.18, 1.0))
}

fn letter_b() -> Glyph {
    let under = tall(0.37, 0.0, 0.605, 0.305);
    let over = tall(0.35, 0.44, 1.0, 0.275);
    let w = waist(under, over, 0.44, 0.605);
    let pen = Pen::new().to(0.0, 0.0).arc(under, -90.0, under.angle(w)).arc(over, over.angle(w), 90.0).to(0.0, 1.0);
    let low = tall(under.x, THIN, 0.445, 0.115);
    let high = tall(over.x, 0.6, 1.0 - THIN, 0.09);
    let a = Pen::new().to(STEM, THIN).arc(low, -90.0, 90.0).to(STEM, 0.445);
    let b = Pen::new().to(STEM, 0.6).arc(high, -90.0, 90.0).to(STEM, 1.0 - THIN);
    glyph(FLAT, BOWL, vec![holed(pen, vec![a, b])])
}

// P, and R which is the same with a leg.
fn letter_p(leg: bool) -> Glyph {
    let base = 0.37;
    let bowl = tall(0.36, base, 1.0, 0.32);
    let hole = Pen::new().to(STEM, base + THIN).arc(tall(bowl.x, base + THIN, 1.0 - THIN, 0.135), -90.0, 90.0).to(STEM, 1.0 - THIN);
    let pen = Pen::new().to(0.0, 0.0).to(STEM, 0.0).to(STEM, base);
    if !leg {
        return glyph(FLAT, SLOPE + 0.015, vec![holed(pen.arc(bowl, -90.0, 90.0).to(0.0, 1.0), vec![hole])]);
    }
    let q = bowl.at(-58.0);
    let foot = 0.725;
    let wide = 0.21;
    let j = meet([foot - wide, 0.0], [q[0] - wide, q[1]], [0.0, base], [1.0, base]);
    let pen = pen.pt(j).to(foot - wide, 0.0).to(foot, 0.0).arc(bowl, -58.0, 90.0).to(0.0, 1.0);
    glyph(FLAT, SLOPE + 0.015, vec![holed(pen, vec![hole])])
}

// C, and G which has a bar.
fn letter_c(bar: bool) -> Glyph {
    let out = oval(ROUND - OVER, 0.5, 0.5, ROUND);
    let inner = oval(out.x, 0.5, 0.5 - SIDE - 0.005, ROUND - THIN - 0.008);
    if !bar {
        return one(BOWL, OPEN, Pen::new().arc(out, 40.0, 320.0).arc(inner, 320.0, 40.0));
    }
    let top = 0.53;
    let under = top - THIN;
    let right = 360.0 + out.angle([out.x + out.rx, top]);
    let t = (under - inner.y) / inner.ry;
    let at = 360.0 + atan2(t, (1.0 - t * t).sqrt()) * (180.0 / PI);
    let pen = Pen::new().arc(out, 40.0, right).to(out.x - 0.01, top).to(out.x - 0.01, under).arc(inner, at, 40.0);
    one(BOWL, BOWL, pen)
}

fn letter_s() -> Glyph {
    let spine = 0.515;
    let over = tall(0.345, spine - THIN * 0.5, 1.0 + OVER, 0.325);
    let over_in = tall(over.x, spine + THIN * 0.5, 1.0 + OVER - THIN, 0.14);
    let under = tall(0.352, -OVER, spine + THIN * 0.5, 0.35);
    let under_in = tall(under.x, -OVER + THIN, spine - THIN * 0.5, 0.155);
    let pen = Pen::new().arc(over, 32.0, 270.0).arc(under_in, 90.0, -148.0).arc(under, -148.0, 90.0).arc(over_in, 270.0, 32.0);
    one(OPEN, OPEN, pen)
}

fn figure_2() -> Glyph {
    let out = tall(0.34, 0.385, 1.0 + OVER, 0.325);
    let inner = tall(out.x, 0.385 + THIN, 1.0 + OVER - THIN, 0.135);
    let a = out.touch([0.285, THIN], 1.0);
    let b = inner.touch([0.015, THIN], 1.0);
    let pen = Pen::new().to(0.015, 0.0).to(0.67, 0.0).to(0.67, THIN).to(0.285, THIN).arc(out, a, 165.0).arc(inner, 165.0, b).to(0.015, THIN);
    one(OPEN, OPEN, pen)
}

fn figure_3() -> Glyph {
    let mid = 0.525;
    let over = tall(0.34, mid - THIN * 0.5, 1.0 + OVER, 0.305);
    let over_in = tall(over.x, mid + THIN * 0.5, 1.0 + OVER - THIN, 0.12);
    let under = tall(0.34, -OVER, mid + THIN * 0.5, 0.345);
    let under_in = tall(under.x, -OVER + THIN, mid - THIN * 0.5, 0.15);
    let w = waist(under, over, mid - THIN * 0.5, mid + THIN * 0.5);
    let end = 0.22;
    let pen = Pen::new().arc(under, -155.0, under.angle(w)).arc(over, over.angle(w), 155.0).arc(over_in, 155.0, -90.0).to(end, mid + THIN * 0.5).to(end, mid - THIN * 0.5).arc(under_in, 90.0, -155.0);
    one(OPEN, BOWL, pen)
}

fn figure_5() -> Glyph {
    let out = tall(0.335, -OVER, 0.675, 0.35);
    let inner = tall(out.x, -OVER + THIN, 0.675 - THIN, 0.155);
    // where the top of the bowl runs into the neck
    let c = (0.255 - out.x) / out.rx;
    let top = atan2((1.0 - c * c).sqrt(), c) * (180.0 / PI);
    let pen = Pen::new().arc(out, -153.0, top).to(0.29, 1.0 - THIN).to(0.63, 1.0 - THIN).to(0.63, 1.0).to(0.095, 1.0).to(0.052, 0.487).arc(inner, 96.0, -153.0);
    one(OPEN, BOWL, pen)
}

// The 6, or turned half round the 9.
fn figure_6(turned: bool) -> Glyph {
    let x = 0.355;
    let bowl = tall(x, -OVER, 0.665, 0.355);
    let hole = tall(x, -OVER + THIN, 0.665 - THIN, 0.16);
    let out = oval(x, 0.5, 0.355, ROUND);
    let inner = oval(x, 0.5, 0.16, ROUND - THIN);
    // where the inner edge of the tail meets the top of the bowl
    let (mut a, mut b) = (90.0f32, 180.0f32);
    for _ in 0..30 {
        let m = (a + b) * 0.5;
        let p = bowl.at(m);
        let u = (p[0] - inner.x) / inner.rx;
        let v = (p[1] - inner.y) / inner.ry;
        if u * u + v * v < 1.0 {
            a = m;
        } else {
            b = m;
        }
    }
    let pen = Pen::new().arc(out, 52.0, 180.0).arc(bowl, 180.0, 360.0 + a).arc(inner, inner.angle(bowl.at(a)), 62.0);
    let mut shape = holed(pen, vec![Pen::new().arc(hole, 0.0, 360.0)]);
    if turned {
        for p in shape.outer.iter_mut() {
            *p = [2.0 * x - p[0], 1.0 - p[1]];
        }
        for h in shape.holes.iter_mut() {
            for p in h.iter_mut() {
                *p = [2.0 * x - p[0], 1.0 - p[1]];
            }
        }
    }
    glyph(BOWL, BOWL, vec![shape])
}

fn figure_8() -> Glyph {
    let mid = 0.525;
    let under = tall(0.355, -OVER, mid + THIN * 0.5, 0.355);
    let over = tall(under.x, mid - THIN * 0.5, 1.0 + OVER, 0.315);
    let w = waist(under, over, mid - THIN * 0.5, mid + THIN * 0.5);
    let l = [2.0 * under.x - w[0], w[1]];
    let pen = Pen::new()
        .arc(under, under.angle(l), 360.0 + under.angle(w))
        .arc(over, over.angle(w), 360.0 + over.angle(l));
    let low = Pen::new().arc(tall(under.x, -OVER + THIN, mid - THIN * 0.5, 0.165), 0.0, 360.0);
    let high = Pen::new().arc(tall(under.x, mid + THIN * 0.5, 1.0 + OVER - THIN, 0.13), 0.0, 360.0);
    glyph(BOWL, BOWL, vec![holed(pen, vec![low, high])])
}

// The part of the oval on the side of the line a-b where `side` is, closed along the line.
fn cut(o: Oval, a: P, b: P, side: P) -> Pen {
    let (p, q) = o.cross(a, b);
    let (from, mut to) = (o.angle(p), o.angle(q));
    if to < from {
        to += 360.0;
    }
    let way = |m: P| -> bool { (b[0] - a[0]) * (m[1] - a[1]) - (b[1] - a[1]) * (m[0] - a[0]) > 0.0 };
    if way(o.at((from + to) * 0.5)) == way(side) {
        Pen::new().arc(o, from, to)
    } else {
        Pen::new().arc(o, to, from + 360.0)
    }
}

// The ampersand: two round parts, a leg that runs from the upper one to the baseline and an arm that rises from it.
fn ampersand() -> Glyph {
    let over = tall(0.375, 0.47, 1.0 + OVER, 0.28);
    let over_in = tall(over.x, 0.47 + 0.155, 1.0 + OVER - 0.155, 0.095);
    let under = tall(0.345, -OVER, 0.6, 0.345);
    let under_in = tall(under.x, -OVER + THIN, 0.6 - 0.15, 0.16);
    // the two edges of the leg: the lower one touches the upper round part
    let foot = 0.635;
    let wide = 0.25;
    let t = over.at(over.touch([foot, 0.0], -1.0));
    let low = [foot, 0.0];
    let high0 = [foot + wide, 0.0];
    let high1 = [t[0] + wide, t[1]];
    let (b, n) = under.cross(low, t);
    let (e, _) = over.cross(high0, high1);
    // the arm
    let (r0, r1) = ([0.945, 0.53], [0.66, 0.11]);
    let (l0, l1) = ([0.715, 0.53], [0.43, 0.11]);
    let c = meet(r0, r1, high0, high1);
    let d = meet(l0, l1, high0, high1);
    let to = over.angle(t);
    let from = over.angle(e);
    let to = if to < from { to + 360.0 } else { to };
    let start = under.angle(n);
    let end = under.angle(b);
    let end = if end < start { end + 360.0 } else { end };
    let pen = Pen::new().to(foot, 0.0).pt(high0).pt(c).pt(r0).pt(l0).pt(d).arc(over, from, to).arc(under, start, end);
    let a = cut(over_in, high0, high1, [over.x, 1.0]);
    let bowl = cut(under_in, low, t, [under.x - under.rx, 0.0]);
    glyph(OPEN, SLOPE, vec![holed(pen, vec![a, bowl])])
}

// The shape of a character, small letters as capitals; None is a space.
fn design(c: char) -> Option<Glyph> {
    let s = STEM;
    let h = THIN;
    Some(match c.to_ascii_uppercase() {
        'A' => {
            let (w, apex, leg) = (0.91, 0.2, 0.205);
            let k = (w - apex) * 0.5;
            let (lo, hi) = (0.2, 0.365);
            let pen = Pen::new().to(0.0, 0.0).to(leg, 0.0).to(leg + k * lo, lo).to(w - leg - k * lo, lo).to(w - leg, 0.0).to(w, 0.0).to(w - k, 1.0).to(k, 1.0);
            let hole = Pen::new().to(leg + k * hi, hi).to(w - leg - k * hi, hi).to(w * 0.5, (w * 0.5 - leg) / k);
            glyph(SLOPE, SLOPE, vec![holed(pen, vec![hole])])
        }
        'B' => letter_b(),
        'C' => letter_c(false),
        'D' => {
            let x = 0.31;
            let pen = Pen::new().to(0.0, 0.0).arc(oval(x, 0.5, 0.51, 0.5), -90.0, 90.0).to(0.0, 1.0);
            let hole = Pen::new().to(s, h).arc(oval(x, 0.5, 0.51 - SIDE, 0.5 - h), -90.0, 90.0).to(s, 1.0 - h);
            glyph(FLAT, BOWL, vec![holed(pen, vec![hole])])
        }
        'E' => {
            let (lo, hi) = (0.43, 0.43 + h);
            one(FLAT, OPEN, Pen::new().to(0.0, 0.0).to(0.6, 0.0).to(0.6, h).to(s, h).to(s, lo).to(0.54, lo).to(0.54, hi).to(s, hi).to(s, 1.0 - h).to(0.585, 1.0 - h).to(0.585, 1.0).to(0.0, 1.0))
        }
        'F' => {
            let (lo, hi) = (0.39, 0.39 + h);
            one(FLAT, SLOPE, Pen::new().to(0.0, 0.0).to(s, 0.0).to(s, lo).to(0.52, lo).to(0.52, hi).to(s, hi).to(s, 1.0 - h).to(0.57, 1.0 - h).to(0.57, 1.0).to(0.0, 1.0))
        }
        'G' => letter_c(true),
        'H' => {
            let w = 0.77;
            let (lo, hi) = (0.425, 0.425 + h);
            one(FLAT, FLAT, Pen::new().to(0.0, 0.0).to(s, 0.0).to(s, lo).to(w - s, lo).to(w - s, 0.0).to(w, 0.0).to(w, 1.0).to(w - s, 1.0).to(w - s, hi).to(s, hi).to(s, 1.0).to(0.0, 1.0))
        }
        'I' => one(FLAT, FLAT, Pen::new().to(0.0, 0.0).to(s, 0.0).to(s, 1.0).to(0.0, 1.0)),
        'J' => {
            let w = 0.57;
            let out = tall(w * 0.5, -OVER, 0.55, w * 0.5);
            let inner = tall(w * 0.5, -OVER + h, 0.55 - h, w * 0.5 - s);
            one(OPEN, FLAT, Pen::new().to(w - s, 1.0).arc(inner, 0.0, -180.0).arc(out, -180.0, 0.0).to(w, 1.0))
        }
        'K' => {
            // the arm's lower edge, from the stem to the top
            let (a, b) = ([s, 0.28], [0.755, 1.0]);
            let n = meet(a, b, [0.0, 0.62], [1.0, 0.62]);
            let foot = 0.79;
            let wide = 0.216;
            let j = meet(a, b, [foot - wide, 0.0], [n[0] - wide, n[1]]);
            let pen = Pen::new().to(0.0, 0.0).to(s, 0.0).pt(a).pt(j).to(foot - wide, 0.0).to(foot, 0.0).pt(n).pt(b).to(0.51, 1.0).to(s, 0.592).to(s, 1.0).to(0.0, 1.0);
            one(FLAT, SLOPE, pen)
        }
        'L' => one(FLAT, SLOPE, Pen::new().to(0.0, 0.0).to(0.555, 0.0).to(0.555, h).to(s, h).to(s, 1.0).to(0.0, 1.0)),
        'M' => {
            let (w, s) = (0.96, 0.18);
            let pen = Pen::new().to(0.0, 0.0).to(s, 0.0).to(s, 0.58).to(0.41, 0.12).to(w - 0.41, 0.12).to(w - s, 0.58).to(w - s, 0.0).to(w, 0.0).to(w, 1.0).to(w - 0.19, 1.0).to(w * 0.5, 0.42).to(0.19, 1.0).to(0.0, 1.0);
            one(FLAT, FLAT, pen)
        }
        'N' => {
            let (w, s) = (0.81, 0.18);
            let pen = Pen::new().to(0.0, 0.0).to(s, 0.0).to(s, 0.69).to(w - s - 0.04, 0.0).to(w, 0.0).to(w, 1.0).to(w - s, 1.0).to(w - s, 0.31).to(s + 0.04, 1.0).to(0.0, 1.0);
            one(FLAT, FLAT, pen)
        }
        'O' => glyph(BOWL, BOWL, vec![ring(ROUND, 0.5, ROUND, ROUND, SIDE + 0.005, h + 0.008)]),
        'P' => letter_p(false),
        'Q' => {
            let out = oval(ROUND, 0.5, ROUND, ROUND);
            let inner = oval(ROUND, 0.5, ROUND - SIDE - 0.005, ROUND - h - 0.008);
            // the tail: a slanted bar from inside the counter to below the ring
            let (a0, a1) = ([0.53, 0.33], [0.93, -0.07]);
            let (b0, b1) = ([0.665, 0.465], [1.065, 0.065]);
            let (_, ao) = out.cross(a0, a1);
            let (_, bo) = out.cross(b0, b1);
            let (_, ai2) = inner.cross(a0, a1);
            let (_, bi2) = inner.cross(b0, b1);
            let from = out.angle(bo);
            let to = out.angle(ao) + 360.0;
            let pen = Pen::new().arc(out, from, to).pt(a1).pt(b1);
            let hole = Pen::new().arc(inner, inner.angle(bi2), inner.angle(ai2) + 360.0).pt(a0).pt(b0);
            glyph(BOWL, SLOPE, vec![holed(pen, vec![hole])])
        }
        'R' => letter_p(true),
        'S' => letter_s(),
        'T' => {
            let w = 0.72;
            let (a, b) = ((w - s) * 0.5, (w + s) * 0.5);
            one(SLOPE, SLOPE, Pen::new().to(a, 0.0).to(b, 0.0).to(b, 1.0 - h).to(w, 1.0 - h).to(w, 1.0).to(0.0, 1.0).to(0.0, 1.0 - h).to(a, 1.0 - h))
        }
        'U' => {
            let w = 0.78;
            let out = tall(w * 0.5, -OVER, 0.79, w * 0.5);
            let inner = tall(w * 0.5, -OVER + h, 0.79 - h, w * 0.5 - s);
            let pen = Pen::new().to(0.0, 1.0).arc(out, 180.0, 360.0).to(w, 1.0).to(w - s, 1.0).arc(inner, 0.0, -180.0).to(s, 1.0);
            one(FLAT, FLAT, pen)
        }
        'V' => {
            let (w, foot, arm) = (0.89, 0.2, 0.202);
            let k = (w - foot) * 0.5;
            one(SLOPE, SLOPE, Pen::new().to(k, 0.0).to(w - k, 0.0).to(w, 1.0).to(w - arm, 1.0).to(w * 0.5, 1.0 - (w * 0.5 - arm) / k).to(arm, 1.0).to(0.0, 1.0))
        }
        'W' => {
            let (w, arm, x1, x2, m) = (1.32, 0.196, 0.23, 0.43, 0.1);
            let mid = w * 0.5;
            let notch = meet([x2, 0.0], [mid + m, 1.0], [w - x2, 0.0], [mid - m, 1.0]);
            let p = meet([arm, 1.0], [arm + x1, 0.0], [x1, 0.0], [mid - m, 1.0]);
            let pen = Pen::new().to(x1, 0.0).to(x2, 0.0).pt(notch).to(w - x2, 0.0).to(w - x1, 0.0).to(w, 1.0).to(w - arm, 1.0).to(w - p[0], p[1]).to(mid + m, 1.0).to(mid - m, 1.0).pt(p).to(arm, 1.0).to(0.0, 1.0);
            one(SLOPE, SLOPE, pen)
        }
        'X' => {
            let (w, arm, top) = (0.85, 0.222, 0.025);
            let (a0, a1) = ([0.0, 0.0], [w - top - arm, 1.0]); // rising, left edge
            let (b0, b1) = ([arm, 0.0], [w - top, 1.0]); // rising, right edge
            let (c0, c1) = ([w - arm, 0.0], [top, 1.0]); // falling, left edge
            let (d0, d1) = ([w, 0.0], [top + arm, 1.0]); // falling, right edge
            let pen = Pen::new().pt(a0).pt(b0).pt(meet(b0, b1, c0, c1)).pt(c0).pt(d0).pt(meet(b0, b1, d0, d1)).pt(b1).pt(a1).pt(meet(a0, a1, d0, d1)).pt(d1).pt(c1).pt(meet(a0, a1, c0, c1));
            one(SLOPE, SLOPE, pen)
        }
        'Y' => {
            let (w, arm, fork) = (0.84, 0.222, 0.44);
            let (a, b) = ((w - s) * 0.5, (w + s) * 0.5);
            let run = (w - b) / (1.0 - fork);
            let low = 1.0 - (w * 0.5 - arm) / run;
            one(SLOPE, SLOPE, Pen::new().to(a, 0.0).to(b, 0.0).to(b, fork).to(w, 1.0).to(w - arm, 1.0).to(w * 0.5, low).to(arm, 1.0).to(0.0, 1.0).to(a, fork))
        }
        'Z' => {
            let (w, bar) = (0.72, 0.232);
            one(OPEN, OPEN, Pen::new().to(0.0, 0.0).to(w, 0.0).to(w, h).to(bar, h).to(w - 0.02, 1.0 - h).to(w - 0.02, 1.0).to(0.03, 1.0).to(0.03, 1.0 - h).to(w - 0.02 - bar, 1.0 - h).to(0.0, h))
        }
        '0' => glyph(BOWL, BOWL, vec![ring(0.365, 0.5, 0.365, ROUND, SIDE, h)]),
        '1' => one(SLOPE, FLAT, Pen::new().to(0.23, 0.0).to(0.23 + s, 0.0).to(0.23 + s, 1.0).to(0.2, 1.0).to(0.0, 0.8).to(0.0, 0.615).to(0.23, 0.775)),
        '2' => figure_2(),
        '3' => figure_3(),
        '4' => {
            let (x, bar, top) = (0.455, 0.2, 0.385);
            let y = bar + h;
            let pen = Pen::new().to(x, 0.0).to(x + s, 0.0).to(x + s, bar).to(0.77, bar).to(0.77, y).to(x + s, y).to(x + s, 1.0).to(top, 1.0).to(0.0, y).to(0.0, bar).to(x, bar);
            let slope = (1.0 - y) / top;
            let tip = 0.215;
            let hole = Pen::new().to(x, y).to(x, y + (x - tip) * slope).to(tip, y);
            glyph(SLOPE, OPEN, vec![holed(pen, vec![hole])])
        }
        '5' => figure_5(),
        '6' => figure_6(false),
        '7' => one(SLOPE, SLOPE, Pen::new().to(0.11, 0.0).to(0.315, 0.0).to(0.67, 1.0 - h).to(0.67, 1.0).to(0.0, 1.0).to(0.0, 1.0 - h).to(0.67 - 0.205, 1.0 - h)),
        '8' => figure_8(),
        '9' => figure_6(true),
        '.' => glyph(BOWL, BOWL, vec![dot(0.115, 0.108)]),
        ',' => glyph(OPEN, OPEN, vec![comma(0.115, 0.108)]),
        ':' => glyph(BOWL + 0.015, BOWL + 0.015, vec![dot(0.115, 0.108), dot(0.115, 0.545)]),
        ';' => glyph(BOWL, BOWL, vec![comma(0.115, 0.108), dot(0.115, 0.545)]),
        '!' => glyph(FLAT, FLAT, vec![solid(Pen::new().to(0.0, 1.0).to(0.04, 0.3).to(0.19, 0.3).to(0.23, 1.0)), dot(0.115, 0.108)]),
        '?' => {
            let out = tall(0.31, 0.43, 1.0 + OVER, 0.31);
            let inner = tall(out.x, 0.43 + h, 1.0 + OVER - h, 0.12);
            let pen = Pen::new()
                .arc(out, 165.0, -48.0)
                .curve([0.385, 0.45], [0.385, 0.37], 8)
                .to(0.385, 0.3)
                .to(0.19, 0.3)
                .to(0.19, 0.39)
                .curve([0.19, 0.55], inner.at(-58.0), 8)
                .arc(inner, -58.0, 165.0);
            glyph(OPEN, BOWL, vec![solid(pen), dot(0.29, 0.108)])
        }
        '-' => one(FLAT, FLAT, Pen::new().to(0.0, 0.33).to(0.36, 0.33).to(0.36, 0.495).to(0.0, 0.495)),
        '+' => {
            let (w, t) = (0.6, 0.16);
            let (a, b, y) = ((w - t) * 0.5, (w + t) * 0.5, 0.47);
            let (lo, hi) = (y - t * 0.5, y + t * 0.5);
            one(FLAT, FLAT, Pen::new().to(a, y - 0.3).to(b, y - 0.3).to(b, lo).to(w, lo).to(w, hi).to(b, hi).to(b, y + 0.3).to(a, y + 0.3).to(a, hi).to(0.0, hi).to(0.0, lo).to(a, lo))
        }
        '/' => one(SLOPE, SLOPE, Pen::new().to(0.0, 0.0).to(0.19, 0.0).to(0.6, 1.0).to(0.41, 1.0)),
        '&' => ampersand(),
        '\'' => glyph(OPEN, OPEN, vec![tick(0.0)]),
        '"' => glyph(OPEN, OPEN, vec![tick(0.0), tick(0.25)]),
        '(' => one(OPEN + 0.02, OPEN, Pen::new().to(0.22, 1.08).curve([-0.22, 0.47], [0.22, -0.14], 16).to(0.38, -0.14).curve([0.04, 0.47], [0.38, 1.08], 16)),
        ')' => one(OPEN, OPEN + 0.02, Pen::new().to(0.16, 1.08).curve([0.6, 0.47], [0.16, -0.14], 16).to(0.0, -0.14).curve([0.34, 0.47], [0.0, 1.08], 16)),
        '%' => {
            let bar = Pen::new().to(0.21, 0.0).to(0.37, 0.0).to(0.8, 1.0).to(0.64, 1.0);
            glyph(OPEN, OPEN, vec![ring(0.21, 0.755, 0.21, 0.255, 0.125, 0.11), solid(bar), ring(0.8, 0.245, 0.21, 0.255, 0.125, 0.11)])
        }
        _ => return None,
    })
}

// ---- from outlines to triangles

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

// Twice the signed area of the triangle a-b-c: positive if anticlockwise.
fn turn(a: P, b: P, c: P) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn dist2(a: P, b: P) -> f32 {
    let d = sub(a, b);
    d[0] * d[0] + d[1] * d[1]
}

fn area(c: &[P]) -> f32 {
    let mut a = 0.0;
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1) % c.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a * 0.5
}

// Without repeated points and points in the middle of a straight edge; anticlockwise for an outline, clockwise for a
// hole, so that the letter is always on the left of its edges.
fn clean(c: &[P], hole: bool) -> Vec<P> {
    let mut v: Vec<P> = Vec::new();
    for p in c.iter() {
        if v.is_empty() || dist2(v[v.len() - 1], *p) > 0.000016 {
            v.push(*p);
        }
    }
    while v.len() > 3 && dist2(v[v.len() - 1], v[0]) <= 0.000016 {
        v.pop();
    }
    let mut i = 0;
    while i < v.len() && v.len() > 3 {
        let n = v.len();
        let (a, b, d) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        let t = turn(a, b, d);
        let ahead = (b[0] - a[0]) * (d[0] - b[0]) + (b[1] - a[1]) * (d[1] - b[1]);
        if ahead > 0.0 && t * t <= 0.000001 * dist2(a, b) * dist2(b, d) {
            v.remove(i);
        } else {
            i += 1;
        }
    }
    if (area(&v) > 0.0) == hole {
        let mut back = Vec::new();
        for i in 0..v.len() {
            back.push(v[v.len() - 1 - i]);
        }
        return back;
    }
    v
}

// The contour moved into the letter by `by`, one point for each point.
fn inset(c: &[P], by: f32) -> Vec<P> {
    let n = c.len();
    let inward = |a: P, b: P| -> P {
        let d = sub(b, a);
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        [-d[1] / l, d[0] / l]
    };
    let mut out = Vec::new();
    for i in 0..n {
        let p = c[i];
        let a = inward(c[(i + n - 1) % n], p);
        let b = inward(p, c[(i + 1) % n]);
        let k = by / (1.0 + a[0] * b[0] + a[1] * b[1]).max(0.15);
        out.push([p[0] + (a[0] + b[0]) * k, p[1] + (a[1] + b[1]) * k]);
    }
    out
}

// Do the segments a-b and c-d cross or touch?
fn hits(a: P, b: P, c: P, d: P) -> bool {
    let e = 0.0000001;
    let (s, t) = (turn(a, b, c), turn(a, b, d));
    let (u, v) = (turn(c, d, a), turn(c, d, b));
    !((s > e && t > e) || (s < -e && t < -e) || (u > e && v > e) || (u < -e && v < -e))
}

fn inside(p: P, rings: &[Vec<usize>], pts: &[P]) -> bool {
    let mut odd = false;
    for r in rings.iter() {
        for i in 0..r.len() {
            let a = pts[r[i]];
            let b = pts[r[(i + 1) % r.len()]];
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
                odd = !odd;
            }
        }
    }
    odd
}

// The triangles of an outline with holes: rings[0] is the outline, the rest are holes. Each hole is first joined to the
// outline by the shortest free cut, there and back; then ears are cut off, the best shaped first.
fn triangles(rings: &[Vec<usize>], pts: &[P]) -> Vec<[usize; 3]> {
    let mut line: Vec<usize> = rings[0].clone();
    let mut joined: Vec<bool> = vec![false; rings.len()];
    for _ in 1..rings.len() {
        let mut best = 1.0e9;
        let (mut at, mut hole, mut from) = (0, 0, 0);
        for h in 1..rings.len() {
            if joined[h] {
                continue;
            }
            for j in 0..rings[h].len() {
                let q = pts[rings[h][j]];
                for i in 0..line.len() {
                    let p = pts[line[i]];
                    let d = dist2(p, q);
                    if d >= best {
                        continue;
                    }
                    // the cut must leave the outline on its inner side (a point of a former cut is there twice)
                    let before = pts[line[(i + line.len() - 1) % line.len()]];
                    let after = pts[line[(i + 1) % line.len()]];
                    let ahead = if turn(before, p, after) >= 0.0 { turn(before, p, q) > 0.0 && turn(p, after, q) > 0.0 } else { turn(before, p, q) > 0.0 || turn(p, after, q) > 0.0 };
                    if !ahead || !inside([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5], rings, pts) {
                        continue;
                    }
                    let mut free = true;
                    for r in rings.iter() {
                        for k in 0..r.len() {
                            let (a, b) = (r[k], r[(k + 1) % r.len()]);
                            if a != line[i] && b != line[i] && a != rings[h][j] && b != rings[h][j] && hits(p, q, pts[a], pts[b]) {
                                free = false;
                            }
                        }
                    }
                    for k in 0..line.len() {
                        let (a, b) = (line[k], line[(k + 1) % line.len()]);
                        if a != line[i] && b != line[i] && a != rings[h][j] && b != rings[h][j] && hits(p, q, pts[a], pts[b]) {
                            free = false;
                        }
                    }
                    if free {
                        best = d;
                        at = i;
                        hole = h;
                        from = j;
                    }
                }
            }
        }
        if hole == 0 {
            break;
        }
        let mut next = Vec::new();
        for i in 0..at + 1 {
            next.push(line[i]);
        }
        let n = rings[hole].len();
        for k in 0..n + 1 {
            next.push(rings[hole][(from + k) % n]);
        }
        for i in at..line.len() {
            next.push(line[i]);
        }
        line = next;
        joined[hole] = true;
    }
    let mut out = Vec::new();
    while line.len() > 2 {
        let n = line.len();
        let mut best = 0.0;
        let mut ear = n;
        for i in 0..n {
            let (ia, ib, ic) = (line[(i + n - 1) % n], line[i], line[(i + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let t = turn(a, b, c);
            if t <= 0.0000001 {
                continue;
            }
            let shape = t / (dist2(a, b) + dist2(b, c) + dist2(c, a));
            if shape <= best {
                continue;
            }
            let mut empty = true;
            for k in line.iter() {
                if *k != ia && *k != ib && *k != ic {
                    let p = pts[*k];
                    if turn(a, b, p) >= -0.0000001 && turn(b, c, p) >= -0.0000001 && turn(c, a, p) >= -0.0000001 {
                        empty = false;
                        break;
                    }
                }
            }
            if empty {
                best = shape;
                ear = i;
            }
        }
        if ear == n {
            break;
        }
        out.push([line[(ear + n - 1) % n], line[ear], line[(ear + 1) % n]]);
        line.remove(ear);
    }
    out
}

// One shape, pulled out in z, its left edge of the design's x = 0 moved to `x`.
fn extrude(m: &mut Batch, shape: &Shape, x: f32, depth: f32, face: Color, side: Color) {
    let bevel = BEVEL.min(depth * 0.4);
    let (front, back) = (depth * 0.5, -depth * 0.5);
    let mut contours = vec![clean(&shape.outer, false)];
    for h in shape.holes.iter() {
        contours.push(clean(h, true));
    }
    let mut pts: Vec<P> = Vec::new();
    let mut small: Vec<P> = Vec::new(); // the front, inside the bevel
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for c in contours.iter() {
        let mut r = Vec::new();
        for i in 0..c.len() {
            r.push(pts.len() + i);
        }
        for p in c.iter() {
            pts.push(*p);
        }
        for p in inset(c, bevel).iter() {
            small.push(*p);
        }
        rings.push(r);
    }
    let base = m.positions.len() as u32;
    let n = pts.len() as u32;
    // three rows of corners: the front, the foot of the bevel, the back
    for p in small.iter() {
        m.add_vertex(Vec3::new(x + p[0], p[1], front));
    }
    for p in pts.iter() {
        m.add_vertex(Vec3::new(x + p[0], p[1], front - bevel));
    }
    for p in pts.iter() {
        m.add_vertex(Vec3::new(x + p[0], p[1], back));
    }
    for t in triangles(&rings, &small).iter() {
        m.add_tri(base + t[0] as u32, base + t[1] as u32, base + t[2] as u32, face);
    }
    let edge = face.mix(Color::WHITE, 0.35);
    for r in rings.iter() {
        for i in 0..r.len() {
            let p = base + r[i] as u32;
            let q = base + r[(i + 1) % r.len()] as u32;
            m.add_quad(p, p + n, q + n, q, edge);
            m.add_quad(p + n, p + n + n, q + n + n, q + n, side);
        }
    }
    for t in triangles(&rings, &pts).iter() {
        m.add_tri(base + n + n + t[0] as u32, base + n + n + t[2] as u32, base + n + n + t[1] as u32, side);
    }
}

fn kern(a: char, b: char) -> f32 {
    let (a, b) = (a.to_ascii_uppercase(), b.to_ascii_uppercase());
    for k in KERNS.iter() {
        if k.0 == a && k.1 == b {
            return k.2;
        }
    }
    0.0
}

// Each character's shape and where its left edge stands, where the line begins and how wide it is: from the first letter's
// edge to the last one's, and with the spaces before and after.
fn layout(text: &str) -> (Vec<(Glyph, f32)>, f32, f32) {
    let mut out = Vec::new();
    let mut pen = 0.0f32;
    let mut start = 0.0f32;
    let mut last = 0.0f32;
    let mut before = ' ';
    let mut begun = false;
    for c in text.chars() {
        match design(c) {
            None => {
                pen += SPACE;
                last = 0.0;
                before = ' ';
            }
            Some(mut g) => {
                // the shapes are moved so that the glyph begins at x = 0
                let (mut lo, mut hi) = (1.0e9f32, -1.0e9f32);
                for s in g.shapes.iter() {
                    for p in s.outer.iter() {
                        lo = lo.min(p[0]);
                        hi = hi.max(p[0]);
                    }
                }
                for s in g.shapes.iter_mut() {
                    for p in s.outer.iter_mut() {
                        p[0] -= lo;
                    }
                    for h in s.holes.iter_mut() {
                        for p in h.iter_mut() {
                            p[0] -= lo;
                        }
                    }
                }
                if !begun {
                    start = if pen == 0.0 { g.left } else { 0.0 };
                    begun = true;
                }
                pen += g.left + kern(before, c);
                let next = pen + (hi - lo) + g.right;
                last = g.right;
                before = c;
                out.push((g, pen));
                pen = next;
            }
        }
    }
    (out, start, pen - start - last)
}

// The width of a line set in these letters, with cap height 1.
pub fn width(text: &str) -> f32 {
    layout(text).2
}

// One letter of a line, for whoever moves them one by one: its solid round the middle of its box, half the box, and where that middle is in the line.
pub struct Letter {
    pub solid: Batch,
    pub half: [f32; 3],
    pub mid: [f32; 3],
}

pub fn letters(text: &str, depth: f32, face: Color, side: Color) -> Vec<Letter> {
    let (glyphs, start, wide) = layout(text);
    let mut out = Vec::new();
    for (g, at) in glyphs.iter() {
        let mut m = Batch::new();
        m.mat = MAT_ENAMEL;
        for s in g.shapes.iter() {
            extrude(&mut m, s, at - start - wide * 0.5, depth, face, side);
        }
        m.finish();
        if m.positions.is_empty() {
            continue;
        }
        let (mut lo, mut hi) = (m.positions[0], m.positions[0]);
        for p in m.positions.iter() {
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let mid = (lo + hi) * 0.5;
        for p in m.positions.iter_mut() {
            *p = *p - mid;
        }
        out.push(Letter { solid: m, half: [(hi.x - lo.x) * 0.5, (hi.y - lo.y) * 0.5, (hi.z - lo.z) * 0.5], mid: [mid.x, mid.y, mid.z] });
    }
    out
}

// The line as solid letters: centred on x = 0, the baseline at y = 0, the front at z = depth / 2 looking along +z.
pub fn text_batch(text: &str, depth: f32, face: Color, side: Color) -> Batch {
    let (glyphs, start, wide) = layout(text);
    let mut m = Batch::new();
    m.mat = MAT_ENAMEL;
    for (g, at) in glyphs.iter() {
        for s in g.shapes.iter() {
            extrude(&mut m, s, at - start - wide * 0.5, depth, face, side);
        }
    }
    m.finish();
    m
}
