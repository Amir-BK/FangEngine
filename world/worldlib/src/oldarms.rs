// oldarms - the arms that lie about (docs/design/bleak.md). A gun, a blade or a tool on the ground is the shape in the hand (survive_held.rs),
// only duller: a second, different gun would not be known again. Drawn here are the hunting rifle and the bat with nails in it, whose shapes in
// the hand do not fit the room that the loot's rules give them, and what is fitted to a gun, in about the colours it has on the gun.

use fang::batch::{Batch, MAT_ENAMEL, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use survival::item::{self, ItemId, Kind};

use crate::olditems::{bar, block, cut, swung};
use crate::shapes::{link, quad_pts, Local};

const BLACK: Color = Color { r: 52, g: 53, b: 56 };
const GUNMETAL: Color = Color { r: 70, g: 73, b: 78 };
const STEEL: Color = Color { r: 112, g: 114, b: 116 };

// Whether what is held is drawn lying here, and so is to be dulled.
pub fn arm(id: ItemId) -> bool {
    item::def(id).kind == Kind::Weapon
}

// A colour of a thing that has been handled and left: greyer and a little towards dirt, but still its own wood and metal.
pub fn dulled(c: Color) -> Color {
    let grey = ((c.r as u32 * 77 + c.g as u32 * 150 + c.b as u32 * 29) >> 8) as u8;
    c.mix(Color::rgb(grey, grey, grey), 0.24).mix(Color::rgb(112, 102, 88), 0.14)
}

// The new shape of one of these, at `f`; false: it has none.
pub fn draw(b: &mut Batch, f: &Local, id: ItemId) -> bool {
    match id {
        item::RIFLE => rifle(b, f),
        item::NAIL_BAT => nail_bat(b, f),
        item::SUPPRESSOR => suppressor(b, f),
        item::MUFFLER => muffler(b, f),
        item::RED_DOT => red_dot(b, f),
        item::SCOPE => scope(b, f),
        item::FOREGRIP => foregrip(b, f),
        item::BIPOD => bipod(b, f),
        item::BIG_MAGAZINE => magazine(b, f),
        _ => return false,
    }
    b.mat = MAT_PLAIN;
    true
}

// A round piece along the thing, from a0 to a1, its middle at height h and d to the side.
fn tube(b: &mut Batch, f: &Local, a0: f32, a1: f32, h: f32, d: f32, r0: f32, r1: f32, col: Color) {
    link(b, f.at(a0, h, d), f.at(a1, h, d), r0, r1, col);
}

// The hunting rifle on its belly, its telescope up. (As one holds it, it is wider than its room when it lies on its side.)
fn rifle(b: &mut Batch, f: &Local) {
    let wood = Color::rgb(118, 88, 64);
    let steel = Color::rgb(92, 94, 98);
    let black = Color::rgb(58, 58, 60);
    b.mat = MAT_PLAIN;
    bar(b, f, -17.8, -9.5, [0.0, 2.7, 0.75], [0.5, 2.0, 0.6], wood);
    bar(b, f, -9.5, -5.5, [0.5, 2.0, 0.6], [0.4, 2.3, 0.85], wood);
    bar(b, f, -5.5, 8.0, [0.4, 1.7, 0.9], [0.8, 1.7, 0.6], wood);
    bar(b, f, -5.8, 2.6, [1.7, 2.6, 0.7], [1.7, 2.5, 0.65], steel);
    link(b, f.at(2.4, 2.05, 0.0), f.at(18.8, 1.95, 0.0), 0.5, 0.36, black);
    link(b, f.at(-3.4, 2.3, 0.6), f.at(-4.0, 1.7, 1.8), 0.2, 0.32, steel);
    link(b, f.at(-4.6, 3.6, 0.0), f.at(3.0, 3.6, 0.0), 0.5, 0.5, black);
    link(b, f.at(3.0, 3.6, 0.0), f.at(5.2, 3.6, 0.0), 0.5, 0.75, black);
    for a in [-2.6f32, 1.4] {
        bar(b, f, a, a + 0.7, [2.5, 3.4, 0.3], [2.5, 3.4, 0.3], steel);
    }
}

// The bat of the hand, with its ash and its tape, and long rusty nails through the barrel.
fn nail_bat(b: &mut Batch, f: &Local) {
    let ash = dulled(Color::rgb(186, 142, 92));
    let tape = dulled(Color::rgb(58, 46, 40));
    let iron = Color::rgb(120, 100, 88);
    b.mat = MAT_PLAIN;
    let h = 1.38;
    tube(b, f, -13.9, -13.1, h, 0.0, 0.95, 0.95, ash);
    tube(b, f, -13.1, -3.0, h, 0.0, 0.65, 0.65, tape);
    tube(b, f, -3.0, 6.0, h, 0.0, 0.62, 1.2, ash);
    tube(b, f, 6.0, 14.6, h, 0.0, 1.25, 1.45, ash.scaled(1.04));
    tube(b, f, 14.6, 15.7, h, 0.0, 1.45, 0.8, ash.scaled(0.9));
    // (where each goes in, and where its two ends come out: along, up, to the side)
    for (p, q) in [([8.4f32, 1.3f32, -3.8f32], [8.8f32, 1.5f32, 3.8f32]), ([11.2, 1.0, -2.6], [10.6, 3.4, 1.5]), ([12.8, 3.2, -2.1], [13.4, 0.7, 3.0])] {
        let (p, q) = (f.at(p[0], p[1], p[2]), f.at(q[0], q[1], q[2]));
        link(b, p, q, 0.24, 0.24, iron);
        let along = (q - p).normalized();
        link(b, p - along * 0.003, p, 0.55, 0.55, iron.scaled(0.8));
    }
}

// A suppressor: a dark can with its thread.
fn suppressor(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    let h = 1.24;
    tube(b, f, -4.3, -3.4, h, 0.0, 1.22, 1.22, STEEL);
    tube(b, f, -3.4, 3.2, h, 0.0, 1.3, 1.3, BLACK);
    tube(b, f, 3.2, 4.1, h, 0.0, 1.18, 1.18, GUNMETAL);
    tube(b, f, 4.1, 5.5, h, 0.0, 0.7, 0.7, STEEL.scaled(0.85));
    for a in [4.4f32, 4.9] {
        tube(b, f, a, a + 0.25, h, 0.0, 0.82, 0.82, GUNMETAL);
    }
    // the hole at its mouth
    tube(b, f, -4.45, -4.3, h, 0.0, 0.5, 0.5, BLACK.scaled(0.55));
}

// One made at home: a tin, and a narrower one not quite in line with it, held by brown tape.
fn muffler(b: &mut Batch, f: &Local) {
    let tin = Color::rgb(128, 134, 112);
    let tape = Color::rgb(108, 84, 56);
    b.mat = MAT_ENAMEL;
    tube(b, f, -3.7, 0.3, 1.6, 0.0, 1.55, 1.45, tin);
    tube(b, f, 0.3, 3.7, 1.5, 0.15, 1.15, 1.25, tin.scaled(0.9));
    tube(b, f, 3.7, 3.95, 1.5, 0.15, 0.55, 0.55, BLACK.scaled(0.6));
    tube(b, f, -3.95, -3.7, 1.6, 0.0, 1.0, 1.0, Color::rgb(126, 92, 70));
    b.mat = MAT_PLAIN;
    tube(b, f, -2.7, -1.6, 1.62, 0.0, 1.7, 1.7, tape);
    tube(b, f, -0.2, 1.0, 1.6, 0.05, 1.62, 1.55, tape.scaled(0.86));
}

// A red dot: its foot with the clamp screw, and the window on it.
fn red_dot(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    block(b, f, [-2.4, 2.4], [-1.1, 1.1], [0.0, 0.8], GUNMETAL);
    block(b, f, [-1.3, 1.1], [-0.9, 0.9], [0.8, 1.4], BLACK);
    block(b, f, [-0.8, 0.4], [1.1, 1.45], [0.2, 1.0], STEEL);
    // the hood: eight sides about the line of sight
    let at = |a: f32, k: usize, r: f32| {
        let t = (k as f32 + 0.5) * 0.7853982;
        f.at(a, 2.42 + r * cos(t), r * sin(t))
    };
    for k in 0..8 {
        let (i, o) = (1.0, 1.42);
        let mid = at(0.0, k, 1.2).lerp(at(0.0, k + 1, 1.2), 0.5);
        let centre = f.at(0.0, 2.42, 0.0);
        let col = BLACK.scaled(if k == 7 || k == 0 { 1.3 } else { 1.0 });
        quad_pts(b, at(-1.0, k, o), at(-1.0, k + 1, o), at(1.0, k + 1, o), at(1.0, k, o), centre, col);
        quad_pts(b, at(-1.0, k, i), at(1.0, k, i), at(1.0, k + 1, i), at(-1.0, k + 1, i), at(0.0, k, 3.0), col.scaled(0.8));
        for a in [-1.0f32, 1.0] {
            quad_pts(b, at(a, k, i), at(a, k, o), at(a, k + 1, o), at(a, k + 1, i), mid - f.front * (a * 0.02), GUNMETAL);
        }
    }
    // the emitter and its dot
    block(b, f, [0.3, 0.8], [-0.35, 0.35], [1.4, 1.75], Color::rgb(156, 66, 52));
}

// A rifle scope: eyepiece, tube, the turret on it and the wide end with its glass.
fn scope(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    let h = 1.34;
    tube(b, f, -6.7, -4.2, h, 0.0, 1.15, 1.1, BLACK);
    tube(b, f, -4.2, -3.4, h, 0.0, 1.1, 0.75, BLACK);
    tube(b, f, -3.4, 3.2, h, 0.0, 0.85, 0.85, GUNMETAL);
    tube(b, f, 3.2, 5.0, h, 0.0, 0.75, 1.38, BLACK);
    tube(b, f, 5.0, 6.8, h, 0.0, 1.4, 1.4, BLACK.scaled(1.06));
    tube(b, f, 1.9, 2.6, h, 0.0, 0.98, 0.98, STEEL);
    block(b, f, [-2.5, -1.8], [-0.95, 0.95], [0.5, 2.2], STEEL);
    block(b, f, [-0.7, 0.6], [-0.65, 0.65], [1.9, 2.6], GUNMETAL);
    link(b, f.at(-0.05, 2.5, 0.0), f.at(-0.05, 3.3, 0.0), 0.55, 0.55, BLACK);
    block(b, f, [-0.5, 0.4], [0.7, 1.35], [0.9, 1.8], BLACK);
}

// A fore grip: the clamp for the rail, and the handle with its grooves, lying over.
fn foregrip(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    block(b, f, [-2.6, 2.6], [-0.95, 0.75], [0.0, 1.0], GUNMETAL);
    for a in [-1.9f32, 0.3] {
        block(b, f, [a, a + 1.2], [-0.8, 0.6], [1.0, 1.55], STEEL);
    }
    let p = |t: f32| f.at(0.2 + 1.0 * t, 0.86, 0.7 + 4.9 * t);
    link(b, p(0.0), p(0.9), 0.82, 0.9, BLACK);
    link(b, p(0.9), p(1.0), 0.9, 0.7, STEEL.scaled(0.8));
    for t in [0.28f32, 0.5, 0.72] {
        link(b, p(t), p(t + 0.07), 0.93, 0.93, GUNMETAL);
    }
}

// A bipod, folded half open: its head and two legs with rubber feet.
fn bipod(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    block(b, f, [-2.0, 0.2], [-1.3, 1.3], [0.0, 1.2], GUNMETAL);
    block(b, f, [-1.6, -0.3], [-0.7, 0.7], [1.2, 1.9], BLACK);
    for s in [-1.0f32, 1.0] {
        link(b, f.at(-0.2, 0.75, s * 0.9), f.at(4.2, 0.7, s * 1.65), 0.55, 0.55, STEEL);
        link(b, f.at(4.2, 0.7, s * 1.65), f.at(7.0, 0.65, s * 2.15), 0.38, 0.38, STEEL.scaled(1.1));
        block(b, &swung(f, 7.4, 0.0, s * 2.2, s * 0.17), [-0.6, 0.6], [-0.55, 0.55], [0.0, 1.15], BLACK);
    }
    link(b, f.at(2.0, 0.85, -0.9), f.at(2.0, 0.85, 0.9), 0.2, 0.2, BLACK);
}

// A longer magazine on its side, curved, with the first cartridge showing.
fn magazine(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    // (how far along, its two edges)
    let rows: [[f32; 3]; 4] = [[-4.5, -1.7, 0.7], [-1.6, -1.45, 0.95], [1.3, -0.85, 1.55], [3.9, 0.15, 2.55]];
    for k in 0..3 {
        let (p, q) = (rows[k], rows[k + 1]);
        cut(b, f, &[[p[0], p[1]], [q[0], q[1]], [q[0], q[2]], [p[0], p[2]]], 0.0, 1.3, 1.0, GUNMETAL.scaled(1.0 + 0.06 * k as f32), BLACK);
        // a rib pressed into it
        let mid = |r: [f32; 3], s: f32| f.at(r[0], 1.45, (r[1] + r[2]) * 0.5 + s);
        quad_pts(b, mid(p, -0.3), mid(q, -0.3), mid(q, 0.3), mid(p, 0.3), f.at(p[0], 0.0, 0.0), STEEL.scaled(0.85));
    }
    // the floor plate
    cut(b, f, &[[-5.05, -1.82], [-4.5, -1.85], [-4.5, 0.85], [-5.05, 0.82]], 0.0, 1.55, 1.0, BLACK.scaled(1.2), BLACK);
    let brass = Color::rgb(162, 136, 88);
    let along = Vec3::new(cos(0.35), 0.0, sin(0.35));
    let g = Local { origin: f.at(3.5, 0.0, 1.0), front: f.front * along.x + f.side * along.z, up: f.up, side: f.side * along.x - f.front * along.z };
    link(b, g.at(-0.4, 1.3, 0.0), g.at(0.7, 1.3, 0.0), 0.3, 0.3, brass);
    link(b, g.at(0.7, 1.3, 0.0), g.at(1.3, 1.3, 0.0), 0.3, 0.1, Color::rgb(150, 104, 76));
}
