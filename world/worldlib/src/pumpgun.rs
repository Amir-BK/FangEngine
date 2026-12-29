// pumpgun - the shotgun: a Winchester 1897 with the short barrel, the pump gun with the hammer outside. A stock of walnut with half a pistol grip, a
// receiver with the port on its right and the gate under it, the barrel over the tube with the shells, and round that the ribbed fore-end one pumps.
//
// In a gun's own space (survive_held.rs): u along the barrel from the middle of the right fist, w to the right, up; game units. The fist, the sights, the
// left hand and the muzzle are where survive_held.rs has them for all guns.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::solids::{face, loft, shell, tube, Here, TAU};

pub const STROKE: f64 = 2.1; // how far the fore-end goes back

const AXIS: f64 = 1.7; // the barrel's middle
const TUBE: f64 = 0.55; // and the magazine's

// A ring about the barrel's way at u: `up` high, `wide` to each side.
fn ring(g: &Here, u: f64, h: f64, up: f64, wide: f64, sides: usize) -> Vec<Vec3> {
    let mut out = Vec::new();
    for k in 0..sides {
        let t = (k as f32 + 0.5) * (TAU / sides as f32);
        out.push(g.at(u, wide * sin(t) as f64, h + up * cos(t) as f64));
    }
    out
}

// What is turned about a line along the barrel: (u, radius) from the back to the front.
fn turned(g: &Here, b: &mut Batch, h: f64, line: &[(f64, f64)], sides: usize, col: Color) {
    let mut rings = Vec::new();
    for &(u, r) in line {
        rings.push(ring(g, u, h, r, r, sides));
    }
    loft(b, &rings, true, col);
}

// A flat piece with this outline (u, h), `half` to each side of `w`, its edges broken by `bevel`.
fn cut(g: &Here, b: &mut Batch, line: &[(f64, f64)], w: f64, half: f64, bevel: f64, col: Color) {
    let n = line.len() as f64;
    let (mut mu, mut mh) = (0.0, 0.0);
    for &(u, h) in line {
        mu += u / n;
        mh += h / n;
    }
    let side = |at: f64, by: f64| {
        let mut out = Vec::new();
        for &(u, h) in line {
            let (du, dh) = (mu - u, mh - h);
            let d = (du * du + dh * dh).sqrt().max(0.01);
            out.push(g.at(u + du / d * by, w + at, h + dh / d * by));
        }
        out
    };
    shell(b, &vec![side(-half, bevel), side(-half + bevel, 0.0), side(half - bevel, 0.0), side(half, bevel)], true, true, col);
}

// `slide`: how far back the fore-end is, 0 to 1; `age`: seconds since the empty shell left the port (below 0: none does).
pub fn draw(b: &mut Batch, g: &Here, slide: f64, age: f64) {
    let walnut = Color::rgb(112, 66, 38);
    let blue = Color::rgb(58, 62, 70);
    let worn = Color::rgb(76, 80, 88);
    let dark = Color::rgb(30, 31, 35);
    let bright = Color::rgb(150, 154, 160);
    let back = STROKE * slide;

    // the stock: the wrist in the fist, half a pistol grip under it, the comb and the plate at the shoulder
    let mut rings = Vec::new();
    for (u, h, up, wide) in [(-9.0, -0.66, 1.58, 0.68), (-6.6, -0.42, 1.38, 0.68), (-4.6, -0.2, 1.14, 0.64), (-3.5, -0.14, 1.02, 0.6), (-2.5, -0.28, 1.1, 0.56), (-1.7, -0.12, 0.98, 0.54), (-0.7, 0.36, 0.86, 0.55), (0.3, 0.72, 0.86, 0.58)] {
        rings.push(ring(g, u, h, up, wide, 10));
    }
    loft(b, &rings, true, walnut);
    loft(b, &vec![ring(g, -9.28, -0.66, 1.52, 0.62, 10), ring(g, -8.98, -0.66, 1.61, 0.71, 10)], true, dark);
    // checkering on the wrist, as a darker panel on each side
    for s in [-1.0, 1.0] {
        let far = g.at(-1.4, 0.0, 0.0);
        face(b, [g.at(-2.4, s * 0.585, -0.75), g.at(-1.0, s * 0.575, -0.2), g.at(-0.9, s * 0.575, 0.45), g.at(-2.3, s * 0.585, 0.1)], far, walnut.scaled(0.72));
    }

    // the receiver, high and square, rounded down to the wrist behind
    cut(g, b, &[(-0.35, -0.1), (0.5, -0.5), (6.8, -0.5), (7.3, -0.2), (7.3, 1.95), (7.0, 2.2), (0.35, 2.2), (-0.15, 1.75), (-0.45, 1.0)], 0.0, 0.72, 0.16, blue);
    // the port with the bolt in it, which goes back with the fore-end; the plate of the gate underneath; pins and the button of the slide
    let mid = g.at(3.6, 0.0, 1.0);
    face(b, [g.at(2.9, 0.735, 0.95), g.at(5.9, 0.735, 0.95), g.at(5.9, 0.735, 1.85), g.at(2.9, 0.735, 1.85)], mid, dark);
    let shut = 5.75 - 2.5 * slide;
    if shut > 3.1 {
        face(b, [g.at(3.0, 0.75, 1.05), g.at(shut, 0.75, 1.05), g.at(shut, 0.75, 1.78), g.at(3.0, 0.75, 1.78)], mid, bright);
        face(b, [g.at(3.3, 0.765, 1.34), g.at(shut - 0.3, 0.765, 1.34), g.at(shut - 0.3, 0.765, 1.46), g.at(3.3, 0.765, 1.46)], mid, blue);
    }
    face(b, [g.at(3.3, -0.4, -0.515), g.at(6.5, -0.4, -0.515), g.at(6.5, 0.4, -0.515), g.at(3.3, 0.4, -0.515)], mid, worn);
    for s in [-1.0, 1.0] {
        for (u, h, r) in [(0.9, 0.5, 0.2), (2.0, -0.05, 0.16), (6.5, 0.15, 0.22)] {
            let dot = |k: usize| {
                let t = (k as f32 + 0.5) * (TAU / 6.0);
                g.at(u + r * cos(t) as f64, s * 0.735, h + r * sin(t) as f64)
            };
            face(b, [dot(0), dot(1), dot(2), dot(3)], mid, worn);
            face(b, [dot(3), dot(4), dot(5), dot(0)], mid, worn);
        }
    }
    // the hammer, cocked, with its spur; as the bolt comes back it is pushed down
    let low = 0.25 * slide;
    cut(g, b, &[(-0.1, 1.0), (0.25, 1.75), (-0.35, 1.95 - low), (-1.15, 2.05 - low), (-1.2, 1.88 - low), (-0.6, 1.6 - low)], 0.0, 0.2, 0.05, worn);
    // the guard and the trigger in it
    let at = |p: &[(f64, f64)]| -> Vec<Vec3> { p.iter().map(|&(u, h)| g.at(u, 0.0, h)).collect() };
    tube(b, &at(&[(0.1, -0.35), (-0.05, -1.0), (0.35, -1.5), (1.2, -1.72), (2.1, -1.62), (2.75, -1.2), (3.0, -0.45)]), &[0.17; 7], 5, blue);
    tube(b, &at(&[(1.6, -0.45), (1.5, -0.8), (1.6, -1.1), (1.85, -1.3)]), &[0.14, 0.13, 0.11, 0.09], 4, worn);

    // the barrel with its bore, in a collar where it comes off, over the tube with its cap; a clamp holds both
    let mut line = Vec::new();
    for (u, r) in [(7.2, 0.62), (8.1, 0.62), (8.2, 0.53), (15.0, 0.47), (24.0, 0.43), (24.0, 0.31), (23.0, 0.3)] {
        line.push(ring(g, u, AXIS, r, r, 10));
    }
    shell(b, &line, true, false, blue);
    face(b, [g.at(23.05, -0.3, AXIS - 0.3), g.at(23.05, 0.3, AXIS - 0.3), g.at(23.05, 0.3, AXIS + 0.3), g.at(23.05, -0.3, AXIS + 0.3)], g.at(20.0, 0.0, AXIS), Color::rgb(12, 12, 14));
    turned(g, b, TUBE, &[(7.2, 0.44), (20.0, 0.44)], 10, blue.scaled(0.86));
    turned(g, b, TUBE, &[(20.0, 0.5), (20.7, 0.5), (20.95, 0.36)], 10, worn);
    turned(g, b, AXIS, &[(18.7, 0.6), (19.5, 0.6)], 10, blue.scaled(0.8));
    turned(g, b, TUBE, &[(18.7, 0.56), (19.5, 0.56)], 10, blue.scaled(0.8));
    g.block(b, 18.75, 19.45, -0.26, 0.26, 0.9, 1.4, blue.scaled(0.8));

    // the fore-end, turned with ribs like an ear of maize, and the bar that works the bolt
    let (f0, f1) = (9.6 - back, 14.6 - back);
    let mut ribs = vec![(f0, 0.62), (f0 + 0.15, 0.84)];
    let n = 6;
    let one = (f1 - f0 - 0.7) / n as f64;
    for i in 0..n {
        let u = f0 + 0.35 + one * i as f64;
        ribs.push((u, 0.84));
        ribs.push((u + one * 0.3, 0.95));
        ribs.push((u + one * 0.7, 0.95));
    }
    ribs.push((f1 - 0.35, 0.84));
    ribs.push((f1 - 0.1, 0.82));
    ribs.push((f1, 0.6));
    turned(g, b, TUBE, &ribs, 10, walnut.scaled(1.08));
    g.block(b, 6.6 - back, f0 + 0.4, -0.86, -0.75, 0.5, 0.95, worn);

    // the empty shell: red paper and a foot of brass, turning over to the right
    if age >= 0.0 && age < 0.5 {
        let t = (13.0 * age) as f32;
        let (c, s) = (cos(t), sin(t));
        let o = Here { origin: g.at(4.4 - 7.0 * age, 1.0 + 28.0 * age, 1.6 + age * (36.0 - 140.0 * age)), u: g.u * c + g.up * s, w: g.w, up: g.up * c - g.u * s };
        turned(&o, b, 0.0, &[(-0.9, 0.36), (-0.45, 0.36)], 8, Color::rgb(190, 146, 70));
        turned(&o, b, 0.0, &[(-0.45, 0.33), (1.1, 0.33)], 8, Color::rgb(150, 40, 32));
    }
}
