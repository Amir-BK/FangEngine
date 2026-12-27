// rabbit - a wild rabbit cut in flat planes, as the deer is (deer.rs). It sits on its long hind feet, noses in the grass and goes only
// by leaps: it pushes off with both hind feet, lands on the fore ones and swings the hind ones past them. Centimetres of a middling one.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::beast::{between, ease, joint, mix, rolled, Body, Ear, Gait, Leg, Turned, AROUND, CM};
use crate::shapes::{link, Local};
use crate::wildlife::Animal;

const COAT: Color = Color { r: 136, g: 117, b: 95 };
const BACK: Color = Color { r: 112, g: 96, b: 79 };
const FLANK: Color = Color { r: 150, g: 131, b: 108 };
const BELLY: Color = Color { r: 184, g: 172, b: 154 };
const NAPE: Color = Color { r: 142, g: 106, b: 76 };
const FOOT: Color = Color { r: 152, g: 134, b: 112 };
const SCUT: Color = Color { r: 214, g: 206, b: 192 };
const DARK: Color = Color { r: 30, g: 25, b: 24 };
const EAR: Color = Color { r: 170, g: 140, b: 122 };

pub const GAIT: Gait = Gait { long: [34.0, 140.0], stands: [0.42, 0.1], lift: [3.0, 6.0], speeds: [35.0, 130.0] };

// The trunk from the tail to the shoulders, round over the haunches: x, top, bottom, half the width.
const TRUNK: [[f32; 4]; 7] = [[-17.6, 10.0, 4.5, 1.8], [-16.2, 13.4, 2.8, 4.4], [-11.5, 16.6, 2.0, 6.3], [-5.0, 17.4, 2.6, 6.5], [1.5, 15.8, 3.8, 5.6], [6.5, 14.4, 4.8, 4.7], [9.0, 14.0, 5.6, 4.3]];
const NECK: [[f32; 4]; 3] = [[0.0, 4.0, 4.2, 3.9], [2.6, 3.6, 3.7, 3.4], [2.6, 3.2, 3.2, 3.1]];
const HEAD: [[f32; 4]; 6] = [[0.6, 3.3, -3.1, 3.0], [2.8, 3.6, -3.4, 3.35], [5.0, 3.0, -3.2, 2.9], [7.0, 1.9, -2.7, 2.2], [8.4, 0.9, -2.0, 1.5], [8.9, 0.3, -1.3, 0.9]];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let mut m = Body { b: batch, f: f, k: CM * a.size, seed: (a.size * 40000.0) as u32 };
    let graze = ease(a.graze);
    let moving = (a.speed / 20.0).min(1.0);
    let run = GAIT.run(a.speed);
    let still = 1.0 - moving;
    let breath = still * sin(a.idle * 2.0) * 0.15;
    // the leap: highest between the hind feet's push and the fore feet's landing
    let rise = 0.5 + 0.5 * sin(a.stride - 0.45);
    let leap = moving * mix(2.2, 7.0, run) * rise * rise;
    let tip = moving * mix(0.08, 0.15, run) * sin(a.stride - 0.13) + still * 0.24 * (1.0 - graze);
    // (it sits up from its haunches; in a run the body is carried higher and stretched)
    let pivot = -9.0;
    let trunk = Turned::new([pivot, 9.0 + leap + mix(1.6, 3.2, run) * moving], tip);
    let long = 1.0 + 0.16 * moving * run * sin(a.stride - 0.4);

    legs(&mut m, a, &trunk, moving, run, pivot, long);

    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let high = 9.0 + (r[1] - 9.0) * mix(1.0, 0.86, run);
        let ring = m.ring(&trunk, (r[0] - pivot) * long, high - 9.0 + breath, r[2] - 9.0, r[3] * mix(1.0, 0.9, run) + breath);
        if i == 0 {
            let inside = m.at(trunk.at(-5.0, 0.0), 0.0);
            m.cap(&ring, inside, &[COAT; 5]);
        } else {
            m.strip(&old, &ring, i as u32, &[BACK, COAT, COAT, FLANK, BELLY]);
        }
        old = ring;
    }

    let up = mix(mix(0.75, 0.5, run), -0.75, graze);
    let base = mix(0.2, -0.2, graze);
    let mut p = trunk.at((11.0 - pivot) * long, 1.0);
    let mut before = base;
    for (i, r) in NECK.iter().enumerate() {
        let after = mix(base, up, [0.5, 0.9, 1.0][i]) + tip;
        if i > 0 {
            p = [p[0] + r[0] * cos(before), p[1] + r[0] * sin(before)];
        }
        let ring = m.ring(&Turned::new(p, (before + after) * 0.5), 0.0, r[1], -r[2], r[3]);
        m.strip(&old, &ring, 10 + i as u32, &[NAPE, if i == 0 { COAT } else { NAPE }, COAT, FLANK, BELLY]);
        old = ring;
        before = after;
    }

    let look = mix(-0.22, -0.72, graze) + 0.04 * sin(a.idle) + 0.3 * tip * moving;
    let head = Turned::new(p, look);
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head, r[0], r[1], r[2], r[3]);
        let cols = if i == 5 { [EAR, EAR, EAR, BELLY, BELLY] } else if i > 2 { [COAT, COAT, FLANK, FLANK, BELLY] } else { [BACK, COAT, COAT, FLANK, BELLY] };
        m.strip(&old, &ring, 20 + i as u32, &cols);
        old = ring;
    }
    let inside = m.at(head.at(5.0, 0.0), 0.0);
    m.cap(&old, inside, &[EAR, EAR, EAR, BELLY, BELLY]);
    for s in [-1.0f32, 1.0] {
        m.eye(&head, s, &[[5.5, 0.7, 2.8], [4.5, 1.8, 3.0], [3.3, 1.3, 3.3], [4.3, 0.2, 3.25]], [4.4, 1.0, 3.6], DARK);
        // ears up and turning, each by itself; flat along the back in a run
        let turns = 0.14 * sin(a.idle * 2.0 + 1.7 * s) * (1.0 - run);
        let ear = Ear { root: [1.2, 2.5, 1.3], long: 8.8, wide: 1.9, base: 1.0, broad: 0.55, up: 0.95, out: 0.20, inner: EAR, outer: BACK };
        m.ear(&head, s, &ear, 0.32 + turns + 0.25 * graze + 0.75 * run);
    }

    // the scut, white underneath: it shows when the rabbit runs
    let root = trunk.at((-17.0 - pivot) * long, -1.0);
    let end = [root[0] - 1.9, root[1] + mix(1.6, 3.6, moving)];
    let (r, e) = (m.at(root, 0.0), m.at(end, 0.0));
    link(m.b, r, e, 2.0 * m.k, 1.2 * m.k, SCUT);
}

fn legs(m: &mut Body, a: &Animal, trunk: &Turned, moving: f32, run: f32, pivot: f32, long: f32) {
    let turn = a.stride / TWO_PI;
    let coat = Leg { high: COAT, low: FOOT, from: 2.0, over: 2.0 };
    for k in 0..4 {
        let (side, back) = (if k & 1 == 0 { -1.0f32 } else { 1.0 }, k < 2);
        // the hind feet push together, the fore ones land one just after the other
        let step = GAIT.foot(turn + [0.0, 0.03, 0.52, 0.62][k], a.speed);
        if back {
            // `toe` is what stands; the heel rises behind it as it pushes, and the whole foot trails in the air
            const FOOT_LONG: f32 = 8.6;
            let tips = step.tips * 1.7 * moving;
            let roll = rolled([1.6, -0.85], tips);
            let mut toe = [mix(-3.4, -6.5, moving) + step.ahead * moving + roll[0], 0.9 + step.high * moving + roll[1]];
            let heel = Turned::new(toe, tips + step.hangs * 1.7 * moving);
            let mut hock = heel.at(-FOOT_LONG, 0.9);
            let was = hock;
            let hip = trunk.at((-10.0 - pivot) * long, 0.5);
            let mut knee = joint(hip, &mut hock, 8.4, 9.6);
            // (a folded leg's knee goes along the flank, not out through the back)
            let (dx, dy) = (knee[0] - trunk.x, knee[1] - trunk.y);
            let above = dy * trunk.c - dx * trunk.s - 0.5;
            if above > 0.0 {
                knee = [knee[0] + trunk.s * above, knee[1] - trunk.c * above];
            }
            toe = [toe[0] + hock[0] - was[0], toe[1] + hock[1] - was[1]];
            let out = 4.0;
            m.limb(&[([hip[0] - 0.8, hip[1] + 3.2], 3.6, 2.0, 3.6), (between(hip, knee, 0.4), mix(5.4, 4.4, run), 3.0, 4.2), (knee, 3.5, 2.6, 4.6), (between(knee, hock, 0.5), 2.3, 1.7, 4.3), (hock, 1.3, 1.2, out)], side, 40 + k as u32, &coat);
            m.paw(&Turned { x: toe[0], y: toe[1], c: heel.c, s: heel.s }, side * out, -FOOT_LONG - 0.8, 1.6, 0.85, 1.35, FOOT);
        } else {
            let ahead = step.ahead * moving + [0.0, 0.0, 0.5, -0.5][k] * (1.0 - moving);
            let roll = rolled([2.3, -1.05], step.tips * moving);
            let mut foot = [mix(8.2, 7.4, moving) + ahead + roll[0], 1.1 + step.high * moving + roll[1]];
            let shoulder = trunk.at((6.5 - pivot) * long, -1.0);
            let elbow = Turned::new(shoulder, (foot[0] - 8.0) * 0.08).at(-1.0, -2.0);
            let knee = joint(elbow, &mut foot, 6.8, 5.8);
            let out = 2.3;
            m.limb(&[([shoulder[0], shoulder[1] + 1.5], 2.6, 1.6, 2.7), (elbow, 2.0, 1.5, 2.7), (knee, 1.15, 1.05, 2.4), (foot, 1.0, 1.0, out)], side, 40 + k as u32, &coat);
            m.paw(&Turned::new(foot, (step.tips + step.hangs) * moving), side * out, -1.0, 2.3, 1.05, 1.15, FOOT);
        }
    }
}
