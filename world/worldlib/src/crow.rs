// crow - a planar crow/raven: compact charcoal body, fanned wedge tail, pointed beak,
// thin legs when perched or hopping, and animated dihedral wings driven by `stride` in flight.
// Centimetres of a middling one.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::beast::{ease, mix, Body, Turned, AROUND, CM};
use crate::shapes::{link, quad_pts, tri_pts, Local};
use crate::wildlife::Animal;

const BODY_COL: Color = Color { r: 28, g: 30, b: 34 };
const WING_COL: Color = Color { r: 36, g: 40, b: 48 };
const DARK: Color = Color { r: 18, g: 19, b: 22 };
const BEAK: Color = Color { r: 46, g: 46, b: 48 };
const LEG: Color = Color { r: 42, g: 38, b: 36 };

const TRUNK: [[f32; 4]; 5] = [
    [-16.0, 18.0, 14.0, 2.2],
    [-10.0, 22.0, 10.0, 5.6],
    [-1.0, 24.5, 9.5, 6.8],
    [8.0, 23.0, 11.0, 6.2],
    [13.5, 20.5, 13.5, 4.5],
];
const HEAD: [[f32; 4]; 4] = [
    [0.0, 4.2, -3.8, 4.2],
    [4.5, 4.6, -4.0, 4.4],
    [8.5, 2.8, -2.6, 2.9],
    [13.0, 1.2, -1.6, 1.4],
];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let mut m = Body { b: batch, f: f, k: CM * a.size, seed: (a.size * 40000.0) as u32 ^ 0xc203 };
    let flying = a.altitude > 1.0;
    let peck = if flying { 0.0 } else { ease(a.graze) };
    let pitch = if flying { -0.05 + 0.06 * sin(a.stride) } else { 0.24 - 0.85 * peck };
    let y0 = if flying { 12.0 + 2.5 * sin(a.stride) } else { 15.0 - 4.0 * peck };
    let trunk = Turned::new([0.0, y0], pitch);

    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let ring = m.ring(&trunk, r[0], r[1] - 16.0, r[2] - 16.0, r[3]);
        if i == 0 {
            let inside = m.at(trunk.at(-6.0, 0.0), 0.0);
            m.cap(&ring, inside, &[DARK; 5]);
        } else {
            m.strip(&old, &ring, i as u32, &[DARK, BODY_COL, BODY_COL, BODY_COL, DARK]);
        }
        old = ring;
    }

    // head and pointed beak
    let neck = trunk.at(14.0, 3.0);
    let head_turn = Turned::new(neck, pitch + if flying { 0.05 } else { -0.15 - 0.35 * peck + 0.06 * sin(a.idle * 2.0) });
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head_turn, r[0], r[1], r[2], r[3]);
        let cols = if i >= 2 { [BEAK; 5] } else { [DARK, BODY_COL, BODY_COL, BODY_COL, BODY_COL] };
        m.strip(&old, &ring, 10 + i as u32, &cols);
        old = ring;
    }
    let beak_tip = m.at(head_turn.at(21.5, -0.4), 0.0);
    let inside = m.at(head_turn.at(8.0, 0.0), 0.0);
    for i in 0..AROUND {
        tri_pts(m.b, old[i], old[(i + 1) % AROUND], beak_tip, inside, BEAK);
    }

    // fanned wedge tail
    let t_root = trunk.at(-15.0, 0.0);
    let t_mid = trunk.at(-28.0, -1.0);
    let t_l = m.at(trunk.at(-31.0, -1.5), -6.5);
    let t_r = m.at(trunk.at(-31.0, -1.5), 6.5);
    let t_c0 = m.at(t_root, -2.2);
    let t_c1 = m.at(t_root, 2.2);
    let t_m = m.at(t_mid, 0.0);
    let below = m.at(t_root, 0.0) - Vec3::new(0.0, 0.2, 0.0);
    let above = m.at(t_root, 0.0) + Vec3::new(0.0, 0.2, 0.0);
    quad_pts(m.b, t_c0, t_c1, t_r, t_l, below, DARK);
    quad_pts(m.b, t_c1, t_c0, t_l, t_r, above, DARK);
    tri_pts(m.b, t_l, t_m, t_r, below, BODY_COL);

    // wings: folded against sides on ground, flapping dihedral planes in flight
    let flap = if flying {
        let glide = if a.alarm > 0.0 { 1.0 } else { 0.65 };
        sin(a.stride) * 0.72 * glide + 0.14
    } else {
        0.0
    };
    let fold = if flying { 0.0 } else { 1.0 };
    for s in [-1.0f32, 1.0] {
        let sh_f = m.at(trunk.at(8.0, 2.0), s * 5.2);
        let sh_b = m.at(trunk.at(-8.0, 1.0), s * 5.0);
        if fold > 0.5 {
            let tip = m.at(trunk.at(-20.0, -2.0), s * 3.8);
            let belly = m.at(trunk.at(-4.0, -5.0), 0.0);
            tri_pts(m.b, sh_f, sh_b, tip, belly, WING_COL);
            tri_pts(m.b, sh_b, sh_f, tip, sh_f + Vec3::new(0.0, 0.0, 0.0) + m.f.side * (s * 0.2), DARK);
        } else {
            let span1 = 22.0;
            let span2 = 42.0;
            let y1 = span1 * sin(flap);
            let z1 = s * (5.2 + span1 * cos(flap));
            let y2 = y1 + (span2 - span1) * sin(flap - 0.18);
            let z2 = s * (5.2 + span1 * cos(flap) + (span2 - span1) * cos(flap - 0.18));
            let mid_f = m.at(trunk.at(9.5, 2.0 + y1), z1);
            let mid_b = m.at(trunk.at(-7.5, 1.0 + y1), z1);
            let tip = m.at(trunk.at(-3.0, 0.5 + y2), z2);
            let down = m.at(trunk.at(0.0, -20.0), 0.0);
            let up = m.at(trunk.at(0.0, 20.0), 0.0);
            // double-sided planar wing
            quad_pts(m.b, sh_f, mid_f, mid_b, sh_b, down, WING_COL);
            quad_pts(m.b, mid_f, sh_f, sh_b, mid_b, up, DARK);
            tri_pts(m.b, mid_f, tip, mid_b, down, WING_COL);
            tri_pts(m.b, tip, mid_f, mid_b, up, DARK);
        }
    }

    // perched legs
    if !flying {
        for s in [-1.0f32, 1.0] {
            let hop = mix(0.0, 2.0 * (sin(a.stride)).max(0.0), (a.speed / 12.0).min(1.0));
            let hip = m.at([-2.0, 11.0], s * 2.8);
            let foot = m.at([-1.0, 0.8 + hop], s * 3.0);
            let toe = m.at([4.5, 0.6 + hop], s * 3.0);
            link(m.b, hip, foot, 0.9 * m.k, 0.6 * m.k, LEG);
            link(m.b, foot, toe, 0.6 * m.k, 0.35 * m.k, LEG);
        }
    }
}
