// wolf - a timber wolf cut in flat planes, on beast.rs: deep chest, thick neck ruff, broad muzzle,
// erect ears and a straight bushy tail. Worn grey/charcoal/buff tones. Centimetres of a middling one.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::beast::{between, ease, hind, joint, mix, rolled, Body, Ear, Gait, Leg, Turned, AROUND, CM};
use crate::shapes::Local;
use crate::wildlife::Animal;

const COAT: Color = Color { r: 118, g: 114, b: 108 };
const BACK: Color = Color { r: 68, g: 66, b: 64 };
const FLANK: Color = Color { r: 138, g: 132, b: 122 };
const BELLY: Color = Color { r: 174, g: 168, b: 156 };
const RUFF: Color = Color { r: 150, g: 145, b: 136 };
const MUZZLE: Color = Color { r: 184, g: 178, b: 166 };
const PAW: Color = Color { r: 84, g: 79, b: 74 };
const DARK: Color = Color { r: 28, g: 26, b: 26 };
const AMBER: Color = Color { r: 182, g: 142, b: 54 };
const EAR: Color = Color { r: 142, g: 132, b: 120 };

pub const GAIT: Gait = Gait { long: [78.0, 225.0], stands: [0.58, 0.22], lift: [7.0, 17.0], speeds: [36.0, 165.0] };

// The trunk from the tail base to the withers: x, top, bottom, half the width.
const TRUNK: [[f32; 4]; 7] = [
    [-54.0, 66.0, 52.0, 4.0],
    [-48.0, 71.0, 45.0, 8.5],
    [-36.0, 73.0, 44.0, 10.5],
    [-20.0, 71.0, 45.0, 10.2],
    [-2.0, 71.5, 41.0, 12.2],
    [14.0, 74.5, 39.5, 13.0],
    [26.0, 75.0, 41.0, 11.8],
];
// The neck with a thick ruff: how far from the last, half height above and below, half width.
const NECK: [[f32; 4]; 4] = [
    [0.0, 15.5, 16.5, 11.2],
    [9.0, 13.8, 15.2, 10.6],
    [10.0, 11.2, 12.2, 9.2],
    [8.0, 9.2, 9.8, 8.2],
];
// The head from skull to nose: along it, top, bottom, half width.
const HEAD: [[f32; 4]; 7] = [
    [1.5, 7.6, -7.8, 8.4],
    [5.8, 8.2, -8.2, 9.8],
    [11.0, 6.4, -7.0, 7.6],
    [15.6, 3.8, -5.8, 5.2],
    [21.4, 2.6, -4.8, 4.1],
    [25.8, 1.8, -4.0, 3.4],
    [27.8, 1.0, -3.2, 2.4],
];
// Straight bushy tail: how far from the last, hang angle, half height, half width.
const TAIL: [[f32; 4]; 6] = [
    [0.0, 0.90, 3.6, 3.2],
    [8.5, 1.00, 4.8, 4.2],
    [11.0, 0.96, 5.6, 4.9],
    [12.0, 0.86, 5.4, 4.7],
    [10.5, 0.72, 4.0, 3.4],
    [7.5, 0.62, 1.2, 1.1],
];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let mut m = Body { b: batch, f: f, k: CM * a.size, seed: (a.size * 40000.0) as u32 ^ 0x5701f };
    let sniff = ease(a.graze);
    let moving = (a.speed / 28.0).min(1.0);
    let run = GAIT.run(a.speed);
    let breath = (1.0 - moving) * sin(a.idle) * 0.3;
    let bob = moving * mix(0.8 * cos(a.stride * 2.0), 3.8 * sin(a.stride + 1.2), run);
    let tip = moving * run * 0.11 * sin(a.stride - 0.4) - 0.08 * sniff;
    let trunk = Turned::new([0.0, 56.0 + bob - 2.0 * sniff], tip);

    legs(&mut m, a, &trunk, moving, run);

    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let deep = if i > 2 { breath } else { 0.0 };
        let ring = m.ring(&trunk, r[0], r[1] - 56.0, r[2] - 56.0 - deep, r[3] + deep);
        if i == 0 {
            let inside = m.at(trunk.at(-40.0, 0.0), 0.0);
            m.cap(&ring, inside, &[COAT; 5]);
        } else {
            let cols = if i >= 5 {
                [BACK, COAT, RUFF, FLANK, BELLY]
            } else {
                [BACK, COAT, COAT, FLANK, if i < 3 { FLANK } else { BELLY }]
            };
            m.strip(&old, &ring, i as u32, &cols);
        }
        old = ring;
    }

    let alert = if a.alarm > 0.0 || a.anger > 0.0 { 1.0 } else { 0.0 };
    let up = mix(mix(mix(0.82, 0.44, moving), 0.16, run), -0.95, sniff);
    let base = mix(mix(0.24, 0.06, run), -0.22, sniff);
    let mut p = trunk.at(30.0, -1.0);
    let mut before = base;
    for (i, r) in NECK.iter().enumerate() {
        let after = mix(base, up, [0.45, 0.85, 1.0, 1.0][i]) + tip;
        if i > 0 {
            p = [p[0] + r[0] * cos(before), p[1] + r[0] * sin(before)];
        }
        let t = Turned::new(p, if i == 0 { mix(base, after, 0.3) } else { (before + after) * 0.5 });
        let ring = m.ring(&t, 0.0, r[1], -r[2], r[3]);
        m.strip(&old, &ring, 10 + i as u32, &[BACK, COAT, RUFF, RUFF, BELLY]);
        old = ring;
        before = after;
    }

    let look = mix(mix(-0.18, -0.26, moving), -1.05, sniff) + 0.03 * sin(a.idle) + 0.5 * tip;
    let head = Turned::new(p, look);
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head, r[0], r[1], r[2], r[3]);
        let cols = match i {
            6 => [DARK, DARK, DARK, DARK, MUZZLE],
            4 | 5 => [BACK, COAT, MUZZLE, MUZZLE, BELLY],
            3 => [BACK, COAT, COAT, MUZZLE, BELLY],
            _ => [BACK, COAT, RUFF, RUFF, BELLY],
        };
        m.strip(&old, &ring, 20 + i as u32, &cols);
        old = ring;
    }
    let inside = m.at(head.at(16.0, 0.0), 0.0);
    m.cap(&old, inside, &[DARK; 5]);
    for s in [-1.0f32, 1.0] {
        m.eye(&head, s, &[[14.2, 0.8, 4.9], [11.8, 3.2, 6.4], [9.0, 3.0, 7.8], [11.3, 0.7, 7.1]], [11.7, 1.9, 7.4], DARK);
        m.eye(&head, s, &[[12.8, 1.4, 6.3], [11.8, 2.5, 6.8], [10.4, 2.2, 7.5], [11.4, 1.2, 7.3]], [11.7, 1.9, 7.65], AMBER);
        let flick = (sin(a.idle * 2.6 + s) - 0.86).max(0.0) * 2.2 * (1.0 - alert);
        let ear = Ear { root: [2.2, 6.0, 4.8], long: 13.0, wide: 4.5, base: 3.6, broad: 0.30, up: 0.94, out: 0.22, inner: EAR, outer: BACK };
        m.ear(&head, s, &ear, 0.14 + flick + 0.65 * run);
    }

    // tail: straight down at rest, streaming behind at a run, higher when aggressive
    let mut p = trunk.at(-52.0, 5.0);
    let lift = if a.anger > 0.0 { 0.45 } else { 1.0 };
    for (i, r) in TAIL.iter().enumerate() {
        let hang = r[1] * lift * mix(mix(1.0, 0.68, moving), 0.18, run) - 0.4 * tip;
        p = [p[0] - r[0] * cos(hang), p[1] - r[0] * sin(hang)];
        let out = (i * i) as f32 * 0.18 * sin(a.idle + moving * 0.7 * sin(a.stride - 0.35 * i as f32));
        let ring = m.ring_beside(&Turned::new(p, hang), r[2], -r[2], r[3], out);
        if i > 0 {
            let cols = if i >= 4 { [DARK, BACK, BACK, COAT, COAT] } else { [BACK, COAT, COAT, FLANK, BELLY] };
            m.strip(&old, &ring, 30 + i as u32, &cols);
        }
        old = ring;
    }
}

fn legs(m: &mut Body, a: &Animal, trunk: &Turned, moving: f32, run: f32) {
    let turn = a.stride / TWO_PI;
    let coat = Leg { high: COAT, low: PAW, from: 3.0, over: 2.2 };
    for k in 0..4 {
        let (side, back) = (if k & 1 == 0 { -1.0f32 } else { 1.0 }, k < 2);
        let phase = turn + mix([0.0, 0.5, 0.5, 0.0][k], [0.0, 0.12, 0.5, 0.62][k], run);
        let step = GAIT.foot(phase, a.speed);
        let (hang, roll) = (step.tips + step.hangs, rolled([6.2, -3.9], step.tips * moving));
        let ahead = step.ahead * moving + [-2.0, 2.5, 2.0, -2.0][k] * (1.0 - moving);
        let mut foot = [(if back { -42.0 } else { 20.0 }) + ahead + roll[0], 4.0 + step.high * moving + roll[1]];
        let wanted = foot[1];
        let out = 6.2;
        let low;
        if back {
            let hip = trunk.at(-38.0, -2.0);
            let (knee, hock) = hind(hip, &mut foot, 21.0, 26.0, 20.0);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.06);
            m.limb(
                &[
                    ([hip[0] - 1.0, hip[1] + 5.5], 8.8, 3.4, 6.2),
                    (between(hip, knee, 0.5), 9.6, 4.8, 7.6),
                    (knee, 6.0, 3.8, 7.5),
                    (between(knee, hock, 0.45), 3.9, 2.7, 6.8),
                    (hock, 3.0, 2.0, 6.4),
                    (between(hock, foot, 0.45), 2.1, 1.8, out),
                    (foot, 2.4, 2.1, out),
                ],
                side,
                40 + k as u32,
                &coat,
            );
        } else {
            let shoulder = trunk.at(21.0, -4.0);
            let elbow = Turned::new(shoulder, (foot[0] - 20.0) * 0.032).at(-4.0, -7.0);
            let knee = joint(elbow, &mut foot, 26.0, 23.0);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.06);
            m.limb(
                &[
                    (trunk.at(18.0, 3.5), 7.4, 3.2, 6.4),
                    (shoulder, 8.2, 4.4, 7.4),
                    (elbow, 5.2, 3.6, 7.0),
                    (between(elbow, knee, 0.45), 3.3, 2.5, 6.6),
                    (knee, 2.6, 2.1, 6.3),
                    (between(knee, foot, 0.5), 2.1, 1.8, out),
                    (foot, 2.4, 2.1, out),
                ],
                side,
                40 + k as u32,
                &coat,
            );
        }
        m.paw(&low, side * out, -2.5, 6.2, 3.9, 2.6, PAW);
    }
}
