// fox - a red fox cut in flat planes, as the deer is (deer.rs): black stockings, a white throat and a brush with a white tip. It trots with
// its head low, runs stretched out and noses along the ground. Centimetres of a middling one.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::beast::{between, ease, hind, joint, mix, rolled, Body, Ear, Gait, Leg, Turned, AROUND, CM};
use crate::shapes::Local;
use crate::wildlife::Animal;

const COAT: Color = Color { r: 152, g: 102, b: 70 };
const BACK: Color = Color { r: 124, g: 83, b: 60 };
const FLANK: Color = Color { r: 162, g: 121, b: 88 };
const BELLY: Color = Color { r: 176, g: 158, b: 138 };
const WHITE: Color = Color { r: 206, g: 196, b: 180 };
const SOCK: Color = Color { r: 58, g: 48, b: 43 };
const DARK: Color = Color { r: 30, g: 25, b: 24 };
const AMBER: Color = Color { r: 150, g: 104, b: 44 };
const EAR: Color = Color { r: 160, g: 134, b: 112 };

pub const GAIT: Gait = Gait { long: [44.0, 140.0], stands: [0.58, 0.2], lift: [4.0, 10.0], speeds: [30.0, 115.0] };

// The trunk from the tail to the withers: x, top, bottom, half the width.
const TRUNK: [[f32; 4]; 7] = [[-31.0, 34.5, 28.5, 2.2], [-28.0, 37.0, 24.0, 4.7], [-22.0, 38.2, 22.0, 6.0], [-12.0, 37.6, 22.5, 6.0], [-1.0, 36.6, 20.0, 6.7], [9.0, 37.2, 18.0, 6.8], [14.5, 37.6, 18.6, 6.3]];
// The neck: how far from the last, half its height above and below the middle, half the width.
const NECK: [[f32; 4]; 4] = [[0.0, 9.0, 9.6, 6.0], [5.0, 7.6, 8.4, 5.6], [6.0, 6.2, 7.2, 5.2], [5.0, 5.2, 5.8, 4.9]];
// The head from the skull to the nose: along it, top, bottom, half the width. The third is the cheeks, the fifth where the muzzle begins.
const HEAD: [[f32; 4]; 7] = [[0.8, 4.4, -4.8, 5.0], [3.2, 4.8, -5.0, 6.1], [6.2, 4.0, -4.2, 5.0], [8.4, 2.1, -3.5, 2.9], [11.6, 1.2, -2.8, 2.0], [14.0, 0.8, -2.2, 1.5], [15.0, 0.4, -1.6, 0.9]];
// The brush: how far from the last, how it hangs there when the fox stands, half its height, half its width.
const BRUSH: [[f32; 4]; 7] = [[0.0, 0.85, 2.3, 2.1], [5.0, 0.95, 3.3, 3.1], [8.0, 0.88, 4.7, 4.5], [9.0, 0.70, 5.4, 5.1], [9.0, 0.50, 4.8, 4.5], [6.0, 0.36, 3.2, 3.0], [5.0, 0.30, 0.5, 0.5]];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let mut m = Body { b: batch, f: f, k: CM * a.size, seed: (a.size * 40000.0) as u32 };
    let sniff = ease(a.graze);
    let moving = (a.speed / 20.0).min(1.0);
    let run = GAIT.run(a.speed);
    let breath = (1.0 - moving) * sin(a.idle) * 0.2;
    let bob = moving * mix(0.5 * cos(a.stride * 2.0), 2.4 * sin(a.stride + 1.2), run);
    let tip = moving * run * 0.13 * sin(a.stride - 0.4) - 0.10 * sniff;
    let trunk = Turned::new([0.0, 29.0 + bob - 1.0 * sniff], tip);

    legs(&mut m, a, &trunk, moving, run);

    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let deep = if i > 2 { breath } else { 0.0 };
        let ring = m.ring(&trunk, r[0], r[1] - 29.0, r[2] - 29.0 - deep, r[3] + deep);
        if i == 0 {
            let inside = m.at(trunk.at(-24.0, 0.0), 0.0);
            m.cap(&ring, inside, &[COAT; 5]);
        } else {
            m.strip(&old, &ring, i as u32, &[BACK, COAT, COAT, FLANK, if i < 3 { FLANK } else { BELLY }]);
        }
        old = ring;
    }

    // the neck, short and thick with fur, and white from the throat to the breast
    let alert = if a.alarm > 0.0 { 1.0 } else { 0.0 };
    let up = mix(mix(mix(0.85, 0.42, moving), 0.12, run), -1.05, sniff);
    let base = mix(mix(0.25, 0.05, run), -0.25, sniff);
    let mut p = trunk.at(19.0, 0.0);
    let mut before = base;
    for (i, r) in NECK.iter().enumerate() {
        let after = mix(base, up, [0.45, 0.85, 1.0, 1.0][i]) + tip;
        if i > 0 {
            p = [p[0] + r[0] * cos(before), p[1] + r[0] * sin(before)];
        }
        let t = Turned::new(p, if i == 0 { mix(base, after, 0.3) } else { (before + after) * 0.5 });
        let ring = m.ring(&t, 0.0, r[1], -r[2], r[3]);
        m.strip(&old, &ring, 10 + i as u32, &[BACK, COAT, COAT, if i > 0 { WHITE } else { FLANK }, WHITE]);
        old = ring;
        before = after;
    }

    let look = mix(mix(-0.16, -0.24, moving), -1.12, sniff) + 0.03 * sin(a.idle) + 0.5 * tip;
    let head = Turned::new(p, look);
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head, r[0], r[1], r[2], r[3]);
        let cols = match i {
            6 => [DARK, DARK, DARK, DARK, WHITE],
            4 | 5 => [COAT, COAT, WHITE, WHITE, WHITE],
            3 => [COAT, COAT, COAT, WHITE, WHITE],
            _ => [BACK, COAT, COAT, WHITE, WHITE],
        };
        m.strip(&old, &ring, 20 + i as u32, &cols);
        old = ring;
    }
    let inside = m.at(head.at(10.0, 0.0), 0.0);
    m.cap(&old, inside, &[DARK; 5]);
    for s in [-1.0f32, 1.0] {
        // a slanting eye: a dark rim, and amber in it
        m.eye(&head, s, &[[8.7, 0.1, 2.75], [7.2, 1.9, 4.0], [5.5, 1.8, 5.1], [6.9, 0.1, 4.5]], [7.1, 1.0, 4.55], DARK);
        m.eye(&head, s, &[[7.8, 0.7, 3.95], [7.2, 1.45, 4.3], [6.4, 1.2, 4.8], [7.0, 0.55, 4.6]], [7.1, 1.0, 4.75], AMBER);
        let flick = (sin(a.idle * 3.0 + s) - 0.86).max(0.0) * 2.5 * (1.0 - alert);
        let ear = Ear { root: [1.0, 3.2, 3.2], long: 9.4, wide: 3.1, base: 2.7, broad: 0.32, up: 0.92, out: 0.24, inner: EAR, outer: SOCK };
        m.ear(&head, s, &ear, 0.12 + flick + 0.75 * run);
    }

    // the brush hangs from a fox that stands, streams behind one that runs and sways a little either way
    let mut p = trunk.at(-29.5, 2.6);
    for (i, r) in BRUSH.iter().enumerate() {
        let hang = r[1] * mix(mix(1.0, 0.72, moving), 0.16, run) - 0.5 * tip;
        p = [p[0] - r[0] * cos(hang), p[1] - r[0] * sin(hang)];
        let out = (i * i) as f32 * 0.16 * sin(a.idle + moving * 0.8 * sin(a.stride - 0.3 * i as f32));
        let ring = m.ring_beside(&Turned::new(p, hang), r[2], -r[2], r[3], out);
        if i > 0 {
            let cols = if i > 4 { [WHITE; 5] } else if i == 4 { [BACK, COAT, COAT, WHITE, WHITE] } else { [BACK, COAT, COAT, FLANK, FLANK] };
            m.strip(&old, &ring, 30 + i as u32, &cols);
        }
        old = ring;
    }
}

fn legs(m: &mut Body, a: &Animal, trunk: &Turned, moving: f32, run: f32) {
    let turn = a.stride / TWO_PI;
    for k in 0..4 {
        let (side, back) = (if k & 1 == 0 { -1.0f32 } else { 1.0 }, k < 2);
        // a trot sets down two paws across from each other; a gallop the hind ones, then the fore ones
        let phase = turn + mix([0.0, 0.5, 0.5, 0.0][k], [0.0, 0.1, 0.48, 0.6][k], run);
        let step = GAIT.foot(phase, a.speed);
        let (hang, roll) = (step.tips + step.hangs, rolled([3.9, -2.55], step.tips * moving));
        let ahead = step.ahead * moving + [-1.4, 1.6, 1.2, -1.4][k] * (1.0 - moving);
        let mut foot = [(if back { -22.5 } else { 11.5 }) + ahead + roll[0], 2.6 + step.high * moving + roll[1]];
        let wanted = foot[1];
        let out = 3.4;
        let low;
        if back {
            let hip = trunk.at(-20.5, 1.0);
            let (knee, hock) = hind(hip, &mut foot, 11.0, 13.0, 9.6);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.1);
            m.limb(&[([hip[0] - 0.5, hip[1] + 3.5], 5.0, 2.0, 3.2), (between(hip, knee, 0.5), 5.9, 2.9, 4.1), (knee, 3.8, 2.4, 4.2), (between(knee, hock, 0.45), 2.4, 1.7, 3.9),
                (hock, 1.8, 1.2, 3.6), (between(hock, foot, 0.4), 1.25, 1.05, out), (foot, 1.4, 1.3, out)], side, 40 + k as u32, &Leg { high: COAT, low: SOCK, from: 3.0, over: 1.6 });
        } else {
            let shoulder = trunk.at(13.0, -4.0);
            let elbow = Turned::new(shoulder, (foot[0] - 11.5) * 0.045).at(-3.6, -5.2);
            let knee = joint(elbow, &mut foot, 10.2, 7.4);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.1);
            m.limb(&[(trunk.at(11.0, 2.0), 4.0, 2.0, 3.4), (shoulder, 4.6, 2.6, 4.0), (elbow, 3.0, 2.1, 3.9), (between(elbow, knee, 0.45), 1.9, 1.5, 3.6),
                (knee, 1.5, 1.3, 3.5), (between(knee, foot, 0.5), 1.2, 1.1, out), (foot, 1.4, 1.3, out)], side, 40 + k as u32, &Leg { high: COAT, low: SOCK, from: 2.0, over: 1.8 });
        }
        m.paw(&low, side * out, -1.5, 3.9, 2.55, 1.75, SOCK);
    }
}
