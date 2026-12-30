// boar - a wild boar cut in flat planes, on beast.rs: heavy high shoulders, sloped hindquarters,
// dorsal bristle crest, wedge head with flat snout disc and curved lower tusks. Dark umber/charcoal.
// Centimetres of a middling one.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::beast::{between, ease, hind, joint, mix, rolled, Body, Ear, Gait, Leg, Turned, AROUND, CM};
use crate::shapes::{link, Local};
use crate::wildlife::Animal;

const COAT: Color = Color { r: 78, g: 64, b: 54 };
const BACK: Color = Color { r: 46, g: 38, b: 34 };
const BRISTLE: Color = Color { r: 38, g: 32, b: 28 };
const FLANK: Color = Color { r: 92, g: 76, b: 64 };
const BELLY: Color = Color { r: 108, g: 92, b: 78 };
const SNOUT: Color = Color { r: 132, g: 104, b: 96 };
const TUSK: Color = Color { r: 214, g: 204, b: 178 };
const HOOF: Color = Color { r: 34, g: 30, b: 28 };
const DARK: Color = Color { r: 24, g: 20, b: 20 };
const EAR: Color = Color { r: 96, g: 78, b: 66 };

pub const GAIT: Gait = Gait { long: [64.0, 175.0], stands: [0.60, 0.24], lift: [6.0, 14.0], speeds: [28.0, 140.0] };

// Heavy shoulders, sloped rump: x, top, bottom, half width.
const TRUNK: [[f32; 4]; 7] = [
    [-50.0, 56.0, 38.0, 5.5],
    [-44.0, 62.0, 33.0, 11.5],
    [-32.0, 65.0, 31.0, 14.5],
    [-14.0, 68.0, 31.0, 15.8],
    [4.0, 72.5, 30.0, 17.5],
    [20.0, 74.0, 30.5, 17.2],
    [30.0, 71.0, 33.0, 14.8],
];
// Short thick neck that blends straight into the wedge skull.
const NECK: [[f32; 4]; 3] = [
    [0.0, 16.5, 16.0, 13.8],
    [8.0, 14.2, 14.0, 12.2],
    [8.0, 12.4, 12.2, 10.6],
];
// Wedge head tapering to a broad flat snout.
const HEAD: [[f32; 4]; 6] = [
    [1.5, 9.8, -9.8, 10.4],
    [7.5, 9.6, -9.6, 10.2],
    [14.5, 6.8, -7.8, 7.6],
    [21.5, 4.4, -6.2, 5.8],
    [27.5, 3.2, -5.2, 5.0],
    [30.0, 2.8, -4.6, 4.6],
];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let mut m = Body { b: batch, f: f, k: CM * a.size, seed: (a.size * 40000.0) as u32 ^ 0xb0a2 };
    let root = ease(a.graze);
    let moving = (a.speed / 24.0).min(1.0);
    let run = GAIT.run(a.speed);
    let breath = (1.0 - moving) * sin(a.idle) * 0.25;
    let bob = moving * mix(0.6 * cos(a.stride * 2.0), 3.0 * sin(a.stride + 1.2), run);
    let tip = moving * run * 0.08 * sin(a.stride - 0.4) - 0.12 * root;
    let trunk = Turned::new([0.0, 48.0 + bob - 1.5 * root], tip);

    legs(&mut m, a, &trunk, moving, run);

    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let deep = if i > 2 { breath } else { 0.0 };
        let crest = if i >= 2 && i <= 5 { 3.2 + 1.5 * (i & 1) as f32 } else { 0.0 };
        let ring = m.ring(&trunk, r[0], r[1] - 48.0 + crest, r[2] - 48.0 - deep, r[3] + deep);
        if i == 0 {
            let inside = m.at(trunk.at(-36.0, 0.0), 0.0);
            m.cap(&ring, inside, &[COAT; 5]);
        } else {
            let cols = [BRISTLE, BACK, COAT, FLANK, BELLY];
            m.strip(&old, &ring, i as u32, &cols);
        }
        old = ring;
    }

    let alert = if a.alarm > 0.0 || a.anger > 0.0 { 1.0 } else { 0.0 };
    let up = mix(mix(0.20, 0.04, run), -0.68, root);
    let base = mix(0.08, -0.18, root);
    let mut p = trunk.at(32.0, 2.0);
    let mut before = base;
    for (i, r) in NECK.iter().enumerate() {
        let after = mix(base, up, [0.4, 0.85, 1.0][i]) + tip;
        if i > 0 {
            p = [p[0] + r[0] * cos(before), p[1] + r[0] * sin(before)];
        }
        let t = Turned::new(p, (before + after) * 0.5);
        let crest = if i < 2 { 3.5 } else { 1.5 };
        let ring = m.ring(&t, 0.0, r[1] + crest, -r[2], r[3]);
        m.strip(&old, &ring, 10 + i as u32, &[BRISTLE, BACK, COAT, FLANK, BELLY]);
        old = ring;
        before = after;
    }

    let look = mix(mix(-0.24, -0.14, a.anger.min(1.0) as f32), -0.88, root) + 0.02 * sin(a.idle) + 0.5 * tip;
    let head = Turned::new(p, look);
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head, r[0], r[1], r[2], r[3]);
        let cols = match i {
            5 => [SNOUT, SNOUT, SNOUT, SNOUT, SNOUT],
            4 => [BACK, COAT, SNOUT, SNOUT, FLANK],
            _ => [BRISTLE, BACK, COAT, FLANK, BELLY],
        };
        m.strip(&old, &ring, 20 + i as u32, &cols);
        old = ring;
    }
    let inside = m.at(head.at(16.0, 0.0), 0.0);
    m.cap(&old, inside, &[SNOUT; 5]);

    for s in [-1.0f32, 1.0] {
        m.eye(&head, s, &[[13.5, 2.2, 6.4], [11.6, 4.0, 7.6], [9.4, 3.6, 8.6], [11.2, 1.8, 8.0]], [11.5, 2.9, 8.6], DARK);
        let flick = (sin(a.idle * 2.8 + s) - 0.88).max(0.0) * 2.0 * (1.0 - alert);
        let ear = Ear { root: [4.2, 7.6, 6.4], long: 10.5, wide: 4.4, base: 3.4, broad: 0.35, up: 0.85, out: 0.42, inner: EAR, outer: BACK };
        m.ear(&head, s, &ear, 0.25 + flick + 0.55 * run);
        // curved lower tusk
        let t0 = m.at(head.at(21.5, -4.4), s * 4.4);
        let t1 = m.at(head.at(24.0, -2.0), s * 6.8);
        let t2 = m.at(head.at(22.6, 1.8), s * 7.6);
        link(m.b, t0, t1, 1.3 * m.k, 0.9 * m.k, TUSK);
        link(m.b, t1, t2, 0.9 * m.k, 0.25 * m.k, TUSK);
    }

    // short tufted tail
    let lift = if a.alarm > 0.0 || a.anger > 0.0 { 1.0 } else { 0.0 };
    let r0 = trunk.at(-49.0, 5.0);
    let r1 = [r0[0] - 6.0 - 4.0 * lift, r0[1] - 10.0 + 16.0 * lift];
    let r2 = [r1[0] - 3.5, r1[1] - 5.0 + 6.0 * lift];
    let sway = sin(a.idle * 2.4) * 1.4;
    let p0 = m.at(r0, 0.0);
    let p1 = m.at(r1, sway * 0.5);
    let p2 = m.at(r2, sway);
    link(m.b, p0, p1, 1.8 * m.k, 1.4 * m.k, BACK);
    link(m.b, p1, p2, 1.8 * m.k, 0.8 * m.k, BRISTLE);
}

fn legs(m: &mut Body, a: &Animal, trunk: &Turned, moving: f32, run: f32) {
    let turn = a.stride / TWO_PI;
    let coat = Leg { high: COAT, low: HOOF, from: 3.0, over: 1.8 };
    for k in 0..4 {
        let (side, back) = (if k & 1 == 0 { -1.0f32 } else { 1.0 }, k < 2);
        let phase = turn + mix([0.0, 0.5, 0.5, 0.0][k], [0.0, 0.14, 0.5, 0.64][k], run);
        let step = GAIT.foot(phase, a.speed);
        let (hang, roll) = (step.tips + step.hangs, rolled([5.2, -4.0], step.tips * moving));
        let ahead = step.ahead * moving + [-1.5, 1.8, 1.5, -1.5][k] * (1.0 - moving);
        let mut foot = [(if back { -37.0 } else { 20.0 }) + ahead + roll[0], 4.1 + step.high * moving + roll[1]];
        let wanted = foot[1];
        let out = 7.4;
        let low;
        if back {
            let hip = trunk.at(-35.0, -3.0);
            let (knee, hock) = hind(hip, &mut foot, 19.0, 22.0, 16.0);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.06);
            m.limb(
                &[
                    ([hip[0] - 0.5, hip[1] + 6.0], 9.0, 3.8, 7.6),
                    (between(hip, knee, 0.5), 9.6, 5.0, 8.8),
                    (knee, 6.2, 4.0, 8.6),
                    (between(knee, hock, 0.45), 4.2, 3.0, 8.0),
                    (hock, 3.2, 2.3, 7.6),
                    (between(hock, foot, 0.45), 2.5, 2.1, out),
                    (foot, 2.6, 2.3, out),
                ],
                side,
                40 + k as u32,
                &coat,
            );
        } else {
            let shoulder = trunk.at(21.0, -6.0);
            let elbow = Turned::new(shoulder, (foot[0] - 20.0) * 0.03).at(-4.0, -6.0);
            let knee = joint(elbow, &mut foot, 23.0, 21.0);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.06);
            m.limb(
                &[
                    (trunk.at(18.0, 4.0), 8.2, 3.8, 7.8),
                    (shoulder, 8.6, 4.8, 8.8),
                    (elbow, 5.6, 3.9, 8.2),
                    (between(elbow, knee, 0.45), 3.6, 2.8, 7.8),
                    (knee, 2.9, 2.4, 7.5),
                    (between(knee, foot, 0.5), 2.5, 2.1, out),
                    (foot, 2.6, 2.3, out),
                ],
                side,
                40 + k as u32,
                &coat,
            );
        }
        m.paw(&low, side * out, -2.5, 5.2, 4.0, 2.2, HOOF);
    }
}
