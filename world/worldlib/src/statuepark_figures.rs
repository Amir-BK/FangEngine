// statuepark_figures - the figures of the park (statuepark.rs): six pairs in stone beside the long pool, cast from the planar people's parts
// (statues.rs) in poses of their own (statuepark_poses.rs), with what is carved onto them, broken here and there, and in the square's basin a
// man who grows out of the rock. Forms of our own: nobody's sculpture is copied.

use crate::mats::{MAT_CONCRETE, MAT_ROCK};
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::planardata::*;
use crate::shapes::{boulder, link, quad_pts, tri_out};
use crate::obstacle::KIND_STAND;
use crate::statuepark::{close, face, holds, round_stop, stop, v, BASIN};
use crate::statuepark_poses::{a3, v as at, Arm, Hand, Leg, Rig, Spec, GRIP, KNEE_HAND, OPEN};
use crate::statues::{bone_name, Cast};

const PAIRS_O: f64 = 565.0; // the pairs' row, beside the pool
const PAIRS_A: f64 = 3720.0; // the first of them, and then every so far
const PAIRS_GAP: f64 = 292.0;
const PLINTH: f64 = 40.0;
const TOP_HALF: [f64; 2] = [130.0, 80.0]; // the top of a plinth, half as long and half as deep
// A pair stands in a frame of its own, in the artists' cm: +x against `a`, +z to the pool, y from its plinth's top. So many units is one cm.
const UNIT: f32 = 1.32;

// What is carved on a figure, holds or has lost.
pub(crate) const HELMET: u32 = 1;
pub(crate) const CAP: u32 = 2;
pub(crate) const BARE_HEAD: u32 = 4;
pub(crate) const SHAWL: u32 = 8;
pub(crate) const WOMAN: u32 = 16;
pub(crate) const BELT: u32 = 32;
pub(crate) const STRAPS: u32 = 64;
pub(crate) const HEADLESS: u32 = 128;
pub(crate) const ARMLESS: u32 = 256; // the left forearm is gone
pub(crate) const BEARD: u32 = 512;
pub(crate) const SHORN: u32 = 1024; // no hair under the helmet or cap (reliefs: too small to see)

pub(crate) const NOTHING: u8 = 0;
pub(crate) const RIFLE: u8 = 1; // grounded, a hand round it
pub(crate) const FLAG: u8 = 2;
pub(crate) const GRENADE: u8 = 3; // a stick grenade in the right hand
pub(crate) const DOFFED: u8 = 4; // his own cap in his hands
pub(crate) const POLE: u8 = 5;

pub(crate) struct Stone {
    pub rig: Rig,
    pub kit: u32,
    pub(crate) hem: f32, // how far over the ground the coat or the skirt ends; 0: none
    pub holds: u8,
    pub shaft: [f32; 3], // the foot of what it holds upright
    pub top: [f32; 3],
}

pub(crate) fn foot(x: f32, z: f32, turn: f32, heel: f32) -> Leg {
    let s = if x > 0.0 { 1.0 } else { -1.0 };
    Leg { kneels: false, ball: [x, 0.0, z], turn: turn, heel: heel, knee: [x + 2.0 * s, 55.0, z + 60.0] }
}

pub(crate) fn kneel(turn: f32) -> Leg {
    Leg { kneels: true, ball: [0.0; 3], turn: turn, heel: 1.25, knee: [0.0; 3] }
}

pub(crate) fn open(elbow: [f32; 3], wrist: [f32; 3], fingers: [f32; 3], back: [f32; 3], curl: f32) -> Arm {
    Arm { elbow: elbow, hand: Hand { kind: OPEN, at: wrist, fingers: fingers, back: back, curl: curl } }
}

pub(crate) fn grip(elbow: [f32; 3], centre: [f32; 3], fingers: [f32; 3], shaft: [f32; 3]) -> Arm {
    Arm { elbow: elbow, hand: Hand { kind: GRIP, at: centre, fingers: fingers, back: shaft, curl: 0.0 } }
}

// An arm that hangs.
pub(crate) fn hangs(s: f32, forward: f32) -> Arm {
    open([40.0 * s, 108.0, -16.0], [24.0 * s, 82.0, forward], [0.0, -1.0, 0.1], [s, 0.0, 0.1], 0.6)
}

// A forearm laid on the knee of its side.
pub(crate) fn on_knee(s: f32) -> Arm {
    Arm { elbow: [50.0 * s, 70.0, -20.0], hand: Hand { kind: KNEE_HAND, at: [1.0 * s, 8.5, -3.0], fingers: [-0.2 * s, -0.55, 1.0], back: [0.0, 1.0, 0.3], curl: 0.5 } }
}

// A point as the figure's frame has it: of its own trunk, or of another's.
pub(crate) fn on(rig: &Rig, x: f32, y: f32, z: f32) -> [f32; 3] {
    let q = rig.trunk(at(x, y, z));
    [q.x, q.y, q.z]
}

pub(crate) fn from(rig: &Rig, other: &Rig, p: Vec3) -> [f32; 3] {
    let q = rig.back(other.out(p));
    [q.x, q.y, q.z]
}

pub(crate) fn stone(spec: Spec, x: f32, z: f32, turn: f32, size: f32, kit: u32, hem: f32) -> Stone {
    Stone { rig: Rig::solve(spec, at(x, 0.0, z), turn, size), kit: kit, hem: hem, holds: NOTHING, shaft: [0.0; 3], top: [0.0; 3] }
}

// The trunk alone, to lay another's hand on before one's own is solved.
pub(crate) fn bare(pelvis: [f32; 3], chest: [f32; 3], x: f32, z: f32, turn: f32) -> Rig {
    let spec = Spec { pelvis: pelvis, chest: chest, hips_turn: 0.0, chest_turn: 0.0, look: [0.0; 3], legs: [foot(9.0, 12.0, 0.0, 0.0), foot(-9.0, 12.0, 0.0, 0.0)], arms: [hangs(1.0, 2.0), hangs(-1.0, 2.0)] };
    Rig::solve(spec, at(x, 0.0, z), turn, 1.0)
}

pub(crate) fn flag_bearer(x: f32) -> Stone {
    // the pole goes up through both fists
    let low = at(-12.0, 101.0, 32.0);
    let dir = at(-0.26, 1.0, -0.14).normalized();
    let along = |h: f32| {
        let q = low + dir * ((h - low.y) / dir.y);
        [q.x, q.y, q.z]
    };
    let spec = Spec {
        pelvis: [0.0, 81.0, 4.0], chest: [-1.0, 126.0, 10.0], hips_turn: -0.15, chest_turn: -0.3, look: [0.35, -0.12, 0.0],
        legs: [foot(13.0, 31.0, 0.12, 0.0), foot(-14.0, -8.0, -0.35, 0.0)],
        arms: [
            grip([48.0, 95.0, 8.0], along(105.0), [-1.0, 0.0, 0.25], [dir.x, dir.y, dir.z]),
            grip([-66.0, 112.0, -6.0], along(141.0), [1.0, 0.0, 0.3], [dir.x, dir.y, dir.z]),
        ],
    };
    let mut m = stone(spec, x, 0.0, 0.12, 1.02, HELMET | BELT | STRAPS, 0.0);
    m.holds = FLAG;
    m.shaft = along(52.0);
    m.top = along(236.0);
    m
}

// On one knee (`s`: 1 the left, -1 the right), the rifle grounded on that side.
pub(crate) fn rifleman(s: f32, x: f32, turn: f32, look: [f32; 3], kit: u32) -> Stone {
    let knee = kneel(0.12 * s);
    let front = foot(-13.0 * s, 33.0, -0.1 * s, 0.0);
    let held = grip([62.0 * s, 62.0, -14.0], [32.0 * s, 80.0, 17.0], [-s, 0.0, 0.35], [0.0, 1.0, 0.0]);
    let rest = on_knee(-s);
    let (legs, arms) = if s > 0.0 { ([knee, front], [held, rest]) } else { ([front, knee], [rest, held]) };
    let spec = Spec { pelvis: [0.0, 41.5, -5.0], chest: [0.0, 87.0, 0.0], hips_turn: 0.1 * s, chest_turn: 0.18 * s, look: look, legs: legs, arms: arms };
    let mut m = stone(spec, x, -2.0, turn, 1.0, kit, 0.0);
    m.holds = RIFLE;
    m.shaft = [32.0 * s, 0.0, 17.0];
    m.top = [32.0 * s, 116.0, 17.0];
    m
}

pub(crate) fn sentinel(x: f32, turn: f32, look: [f32; 3], kit: u32) -> Stone {
    let spec = Spec {
        pelvis: [0.0, 84.0, -2.0], chest: [0.0, 130.0, -2.5], hips_turn: 0.0, chest_turn: -0.08, look: look,
        legs: [foot(13.0, 15.0, 0.22, 0.0), foot(-13.0, 12.0, -0.22, 0.0)],
        arms: [hangs(1.0, 1.0), grip([-55.0, 104.0, -24.0], [-29.0, 101.0, 16.0], [1.0, 0.0, 0.3], [0.0, 1.0, 0.0])],
    };
    let mut m = stone(spec, x, 0.0, turn, 1.04, kit | BELT | STRAPS, 34.0);
    m.holds = RIFLE;
    m.shaft = [-29.0, 0.0, 16.0];
    m.top = [-29.0, 119.0, 16.0];
    m
}

// The nurse bears him up: his arm over her shoulders, hers round his back.
pub(crate) fn helper_and_wounded() -> (Stone, Stone) {
    let (nurse_at, man_at) = ((23.0, -7.0, 0.05), (-16.0, 3.0, 0.1));
    let (np, nc) = ([0.0, 83.0, -2.0], [-4.0, 128.0, 2.0]);
    let (mp, mc) = ([-1.0, 67.0, -2.0], [8.0, 111.0, 4.0]);
    let nurse = bare(np, nc, nurse_at.0, nurse_at.1, nurse_at.2);
    let man = bare(mp, mc, man_at.0, man_at.1, man_at.2);
    let over = from(&man, &nurse, nurse.trunk(at(17.0, 134.0, 5.0)));
    let spec = Spec {
        pelvis: mp, chest: mc, hips_turn: 0.0, chest_turn: 0.1, look: [0.3, 0.5, 0.4],
        legs: [foot(9.0, 28.0, 0.05, 0.0), foot(-17.0, -19.0, -0.4, 1.2)],
        arms: [open(from(&man, &nurse, at(8.0, 152.0, -34.0)), over, [0.3, -0.7, 0.6], [0.2, 0.5, 0.8], 0.8), open([-48.0, 84.0, -8.0], [-25.0, 71.0, 12.0], [0.1, -1.0, 0.15], [-1.0, 0.0, 0.2], 0.7)],
    };
    let wounded = stone(spec, man_at.0, man_at.1, man_at.2, 1.0, BARE_HEAD | BELT, 0.0);
    let round = from(&nurse, &wounded.rig, wounded.rig.trunk(at(-18.0, 112.0, -8.0)));
    let wrist = wounded.rig.wrists[0];
    let held = from(&nurse, &wounded.rig, wrist + wounded.rig.dir(at(3.0, -1.0, 6.0)));
    let spec = Spec {
        pelvis: np, chest: nc, hips_turn: -0.1, chest_turn: -0.2, look: [-0.65, 0.2, -0.15],
        legs: [foot(17.0, 16.0, 0.3, 0.0), foot(-6.0, 22.0, -0.1, 0.0)],
        arms: [open([52.0, 100.0, 4.0], held, [-0.9, 0.2, -0.3], [0.2, 0.2, 1.0], 1.1), open([-20.0, 92.0, -55.0], round, [-0.8, -0.1, 0.55], [-0.2, 0.0, -1.0], 0.6)],
    };
    (stone(spec, nurse_at.0, nurse_at.1, nurse_at.2, 0.99, WOMAN | SHAWL | BELT, 30.0), wounded)
}

pub(crate) fn thrower(x: f32) -> Stone {
    let spec = Spec {
        pelvis: [0.0, 77.0, 3.0], chest: [-3.0, 122.0, 8.0], hips_turn: -0.4, chest_turn: -0.75, look: [0.1, -0.1, 0.0],
        legs: [foot(15.0, 40.0, 0.0, 0.0), foot(-18.0, -23.0, -0.75, 0.7)],
        arms: [open([55.0, 112.0, -8.0], [38.0, 112.0, 30.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 0.0), grip([-66.0, 122.0, -20.0], [-38.0, 155.0, -27.0], [0.7, 0.3, 0.6], [0.2, 0.85, -0.45])],
    };
    let mut m = stone(spec, x, 0.0, 0.1, 1.03, HELMET | BELT | STRAPS | ARMLESS, 0.0);
    m.holds = GRENADE;
    m
}

// On his left knee, a hand to his chest, looking up at the thrower.
pub(crate) fn hurt(x: f32) -> Stone {
    let knee = bare([0.0, 41.5, -5.0], [1.0, 86.0, 6.0], x, 4.0, -0.2);
    let spec = Spec {
        pelvis: [0.0, 41.5, -5.0], chest: [1.0, 86.0, 6.0], hips_turn: 0.0, chest_turn: -0.1, look: [0.6, -0.25, 0.1],
        legs: [kneel(0.15), foot(-13.0, 33.0, -0.1, 0.0)],
        arms: [open([46.0, 55.0, 2.0], on(&knee, -3.0, 116.0, 14.0), [-1.0, 0.25, 0.1], [0.1, 0.1, 1.0], 0.5), on_knee(-1.0)],
    };
    stone(spec, x, 4.0, -0.2, 0.99, BARE_HEAD | BELT | STRAPS | BEARD, 0.0)
}

pub(crate) fn mother(x: f32) -> Stone {
    let (pelvis, chest) = ([0.0, 83.0, -3.0], [0.0, 126.0, 5.0]);
    let her = bare(pelvis, chest, x, 0.0, 0.1);
    let (l, r) = (on(&her, 6.0, 118.0, 19.0), on(&her, -6.0, 115.0, 20.0));
    let spec = Spec {
        pelvis: pelvis, chest: chest, hips_turn: 0.0, chest_turn: 0.0, look: [-0.15, 0.55, 0.15],
        legs: [foot(8.0, 13.0, 0.1, 0.0), foot(-8.0, 13.0, -0.1, 0.0)],
        arms: [open([42.0, 88.0, 2.0], l, [-0.85, 0.45, 0.2], [0.2, 0.1, 1.0], 1.4), open([-42.0, 88.0, 2.0], r, [0.85, 0.5, -0.05], [-0.2, 0.1, 1.0], 1.2)],
    };
    stone(spec, x, 0.0, 0.1, 0.99, WOMAN | SHAWL, 8.0)
}

pub(crate) fn old_man(x: f32) -> Stone {
    let spec = Spec {
        pelvis: [0.0, 83.0, -2.0], chest: [0.0, 128.0, 3.0], hips_turn: 0.0, chest_turn: 0.0, look: [0.1, 0.42, -0.1],
        legs: [foot(11.0, 15.0, 0.2, 0.0), foot(-12.0, 9.0, -0.25, 0.0)],
        arms: [
            open([48.0, 98.0, -6.0], [10.0, 101.0, 22.0], [-0.8, -0.15, 0.6], [0.2, 0.0, 1.0], 0.9),
            open([-48.0, 98.0, -6.0], [-10.0, 101.0, 22.0], [0.8, -0.15, 0.6], [-0.2, 0.0, 1.0], 0.9),
        ],
    };
    let mut m = stone(spec, x, 0.0, -0.18, 1.0, BARE_HEAD | BEARD, 36.0);
    m.holds = DOFFED;
    m
}

pub(crate) fn saluter(x: f32) -> Stone {
    let (pelvis, chest) = ([0.0, 83.0, 1.0], [0.0, 129.0, 3.0]);
    let him = bare(pelvis, chest, x, 2.0, -0.2);
    let heart = on(&him, 5.0, 117.0, 16.0);
    let spec = Spec {
        pelvis: pelvis, chest: chest, hips_turn: 0.1, chest_turn: 0.15, look: [-0.2, -0.18, 0.0],
        legs: [foot(12.0, 25.0, 0.2, 0.0), foot(-13.0, 1.0, -0.3, 0.0)],
        arms: [open([46.0, 100.0, 0.0], heart, [-1.0, 0.15, 0.1], [0.1, 0.1, 1.0], 0.4), open([-70.0, 150.0, 6.0], [-27.0, 174.0, 14.0], [0.45, 0.85, 0.0], [0.0, 0.1, -1.0], 2.3)],
    };
    stone(spec, x, 2.0, -0.2, 0.97, HELMET | BELT | STRAPS, 0.0)
}

// The two of pair `k`.
fn two(k: usize) -> (Stone, Stone) {
    match k {
        0 => (flag_bearer(46.0), rifleman(-1.0, -44.0, -0.15, [0.25, -0.2, 0.0], HELMET | BELT | STRAPS)),
        1 => helper_and_wounded(),
        2 => (thrower(44.0), hurt(-48.0)),
        3 => (mother(40.0), sentinel(-40.0, -0.1, [0.15, 0.0, 0.0], HELMET)),
        4 => (sentinel(43.0, 0.08, [0.0; 3], HEADLESS), saluter(-43.0)),
        _ => (old_man(40.0), rifleman(1.0, -46.0, 0.2, [-0.45, 0.3, 0.0], CAP | BELT)),
    }
}

// The stone's colour on a face at `q`, of the casting's material and tone: here and there the rain has left streaks, and moss grows low down.
pub(crate) fn weathered(cast: &Cast, mat: u16, tone: u16, q: Vec3) -> Color {
    // (buckles and seams less black than the sentry's: on a figure this near they would read as a chequer)
    let col = cast.tint(if mat == 15 { 29 } else { mat }, (tone + 200) / 3);
    let rel = q - cast.origin;
    let cell = |a: f32| (a * 9.0 + 40.0) as u32;
    let n = cell(rel.x).wrapping_mul(2654435761) ^ cell(rel.z).wrapping_mul(1103515245);
    let col = if (n >> 13) % 11 == 0 { col.scaled(0.92) } else { col };
    let low = (0.5 - rel.y).max(0.0) / 0.5;
    if ((n ^ cell(rel.y).wrapping_mul(40503)) >> 9) % 3 == 0 {
        col.mix(cast.shadow.mix(cast.base, 0.25), low * 0.5)
    } else {
        col.scaled(1.0 - low * 0.12)
    }
}

pub(crate) type Points = &'static [[i16; 8]];
pub(crate) type Faces = &'static [[u16; 6]];

// The parts that make `kit`: the body's head, hands and boots, clothes, hair.
pub(crate) fn parts(kit: u32) -> Vec<(Points, Faces)> {
    let her = kit & WOMAN != 0;
    let mut out: Vec<(Points, Faces)> = Vec::new();
    if her {
        out.push((&WOMAN_POINTS, &WOMAN_FACES));
        out.push((&WOMAN_JACKET_POINTS, &WOMAN_JACKET_FACES));
        out.push((&WOMAN_JEANS_POINTS, &WOMAN_JEANS_FACES));
        out.push((&WOMAN_TUCKED_BUN_POINTS, &WOMAN_TUCKED_BUN_FACES));
    } else {
        out.push((&MAN_POINTS, &MAN_FACES));
        out.push((&MAN_JACKET_POINTS, &MAN_JACKET_FACES));
        out.push((&MAN_JEANS_POINTS, &MAN_JEANS_FACES));
    }
    if kit & BELT != 0 {
        if her {
            out.push((&WOMAN_BELT_POINTS, &WOMAN_BELT_FACES));
        } else {
            out.push((&MAN_BELT_POINTS, &MAN_BELT_FACES));
        }
    }
    if kit & STRAPS != 0 {
        out.push((&MAN_STRAPS_JACKET_POINTS, &MAN_STRAPS_JACKET_FACES));
    }
    if kit & BARE_HEAD != 0 {
        out.push((&MAN_HAIR_SHORT_POINTS, &MAN_HAIR_SHORT_FACES));
    } else if kit & (HELMET | CAP) != 0 && kit & SHORN == 0 {
        out.push((&MAN_TUCKED_SHORT_POINTS, &MAN_TUCKED_SHORT_FACES));
    }
    if kit & CAP != 0 {
        out.push((&MAN_CAP_POINTS, &MAN_CAP_FACES));
    }
    if kit & BEARD != 0 {
        out.push((&MAN_BEARD_MOUSTACHE_POINTS, &MAN_BEARD_MOUSTACHE_FACES));
    }
    out
}

// Which of the head, the neck or the left forearm a face is of.
pub(crate) fn of_bone(points: Points, f: &[u16; 6], names: [&str; 2]) -> bool {
    (0..4).any(|i| {
        let name = bone_name(points[f[i] as usize][3]);
        name == names[0] || name == names[1]
    })
}

// A part that lies where `put` says, only the faces of two bones.
fn fallen(b: &mut Batch, cast: &Cast, parts: &[(Points, Faces)], names: [&str; 2], put: &dyn Fn(Vec3) -> Vec3) {
    for (points, faces) in parts.iter() {
        let drawn = |f: &[u16; 6]| points[f[0] as usize][3] != 31 && of_bone(points, f, names);
        let place = |p: Vec3, _bone: &str, _other: &str, _share: f32| {
            let q = put(p);
            at(q.x, q.y.max(0.0), q.z)
        };
        let paint = |mat: u16, tone: u16, q: Vec3| weathered(cast, mat, tone, q);
        cast.part_by(b, points, faces, &drawn, &place, &paint);
    }
}

// ---- what is carved onto them

// Rows of rings, from the first up (each counterclockwise seen from where the last is, as x to z), closed at both ends.
pub(crate) fn turned_shell(b: &mut Batch, cast: &Cast, rows: &[Vec<Vec3>], col: Color) {
    let n = rows[0].len();
    let base = b.positions.len() as u32;
    let mut mids: Vec<Vec3> = Vec::new();
    for r in rows.iter() {
        let mut sum = Vec3::ZERO;
        for q in r.iter() {
            let w = cast.at(*q);
            sum = sum + w;
            b.add_vertex(w);
        }
        mids.push(sum * (1.0 / n as f32));
    }
    let id = |j: usize, i: usize| base + (j * n + i % n) as u32;
    for j in 1..rows.len() {
        for i in 0..n {
            b.add_tri(id(j - 1, i), id(j, i), id(j, i + 1), col);
            b.add_tri(id(j - 1, i), id(j, i + 1), id(j - 1, i + 1), col);
        }
    }
    let last = rows.len() - 1;
    let (first, end) = (b.add_vertex(mids[0]), b.add_vertex(mids[last]));
    let inside = (mids[0] + mids[last]) * 0.5;
    for i in 0..n {
        tri_out(b, first, id(0, i), id(0, i + 1), inside, col);
        tri_out(b, end, id(last, i), id(last, i + 1), inside, col);
    }
}

// An upright ring round c.
fn ring(c: Vec3, rx: f32, rz: f32, n: usize) -> Vec<Vec3> {
    (0..n).map(|i| {
        let t = i as f32 * 6.2831853 / n as f32;
        c + at(rx * cos(t), 0.0, rz * sin(t))
    }).collect()
}

// A rod through `spine`, `sides`-cornered, so wide and so thick at each of its points (the width lies across `flat`).
pub(crate) fn rod(b: &mut Batch, cast: &Cast, spine: &[Vec3], wide: &[f32], thick: &[f32], flat: Vec3, sides: usize, col: Color) {
    let mut rows: Vec<Vec<Vec3>> = Vec::new();
    for j in 0..spine.len() {
        let next = spine[(j + 1).min(spine.len() - 1)];
        let prev = spine[if j > 0 { j - 1 } else { 0 }];
        let axis = (next - prev).normalized();
        let e1 = (flat - axis * flat.dot(axis)).normalized();
        let e2 = e1.cross(axis);
        rows.push((0..sides).map(|i| {
            let t = (i as f32 + 0.5) * 6.2831853 / sides as f32;
            spine[j] + e1 * (wide[j] * cos(t)) + e2 * (thick[j] * sin(t))
        }).collect());
    }
    turned_shell(b, cast, &rows, col);
}

// The steel helmet: its brim low over the brows and lower behind, a dome over it.
pub(crate) fn helmet(b: &mut Batch, cast: &Cast, rig: &Rig, col: Color) {
    // of each row: half as wide, half as deep, how high in front, and how much lower behind
    let profile: [[f32; 4]; 7] = [[9.0, 11.0, 162.5, 1.0], [12.6, 15.2, 159.6, 3.6], [12.9, 15.5, 160.6, 3.6], [11.2, 13.2, 162.6, 2.6], [10.8, 12.6, 167.5, 0.8], [8.4, 9.8, 172.4, 0.0], [4.2, 4.9, 175.0, 0.0]];
    let rows: Vec<Vec<Vec3>> = profile.iter().map(|r| {
        (0..14).map(|i| {
            let t = i as f32 * 6.2831853 / 14.0;
            let behind = (0.5 - 0.5 * sin(t)).max(0.0);
            rig.out(rig.head(at(r[0] * cos(t), r[2] - r[3] * behind, 1.2 + r[1] * sin(t))))
        }).collect()
    }).collect();
    turned_shell(b, cast, &rows, col);
}

// A sheet of cloth of given points (rows of `n`) with thickness: `back` is from a point of its face to the one behind.
pub(crate) fn cloth(b: &mut Batch, cast: &Cast, grid: &[Vec3], n: usize, back: &[Vec3], col: Color, inner: Color) {
    let m = grid.len() / n;
    let base = b.positions.len() as u32;
    for q in grid.iter() {
        b.add_vertex(cast.at(*q));
    }
    for i in 0..grid.len() {
        b.add_vertex(cast.at(grid[i] + back[i]));
    }
    let id = |j: usize, i: usize, deep: usize| base + (deep * grid.len() + j * n + i) as u32;
    let mid = |j: usize, i: usize| (grid[j * n + i] + grid[(j - 1) * n + i - 1]) * 0.5;
    let half = |j: usize, i: usize| (back[j * n + i] + back[(j - 1) * n + i - 1]) * 0.25;
    for j in 1..m {
        for i in 1..n {
            let (a, c, d, e) = (id(j - 1, i - 1, 0), id(j - 1, i, 0), id(j, i, 0), id(j, i - 1, 0));
            let inside = cast.at(mid(j, i) + half(j, i) * 4.0);
            crate::shapes::quad_out(b, a, c, d, e, inside, col);
            let g = grid.len() as u32;
            let inside = cast.at(mid(j, i) - half(j, i) * 4.0);
            crate::shapes::quad_out(b, a + g, c + g, d + g, e + g, inside, inner);
        }
    }
    // the four edges
    let mut rim: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        rim.push((0, i));
    }
    for j in 1..m {
        rim.push((j, n - 1));
    }
    for i in 1..n {
        rim.push((m - 1, n - 1 - i));
    }
    for j in 1..m {
        rim.push((m - 1 - j, 0));
    }
    let mut centre = Vec3::ZERO;
    for q in grid.iter() {
        centre = centre + *q * (1.0 / grid.len() as f32);
    }
    for k in 1..rim.len() {
        let (p, q) = (rim[k - 1], rim[k]);
        crate::shapes::quad_out(b, id(p.0, p.1, 0), id(q.0, q.1, 0), id(q.0, q.1, 1), id(p.0, p.1, 1), cast.at(centre), col);
    }
}

// A shawl over the head and down the shoulders, open in front of the face.
pub(crate) fn shawl(b: &mut Batch, cast: &Cast, rig: &Rig, col: Color) {
    // of each row: half as wide, half as deep, its middle's height and depth, how far round the front it reaches, and how much of it goes with
    // the head
    let rows: [[f32; 6]; 6] = [
        [3.0, 4.0, 173.5, -1.0, 0.95, 1.0], [10.5, 11.5, 169.5, 0.0, 0.72, 1.0], [12.0, 12.8, 160.0, -0.5, 0.5, 1.0],
        [11.6, 11.6, 149.0, -1.5, 0.45, 0.9], [20.0, 14.0, 137.0, -2.5, 0.55, 0.0], [22.5, 16.5, 122.0, -2.5, 0.42, 0.0],
    ];
    let n = 11;
    let (mut grid, mut back) = (Vec::new(), Vec::new());
    for r in rows.iter() {
        for i in 0..n {
            // from one front edge round the back to the other
            let t = -1.5707963 + (i as f32 / (n - 1) as f32 - 0.5) * 6.2831853 * r[4].min(0.9);
            let fold = if i % 2 == 0 { 1.0 } else { 0.9 };
            let spot = |k: f32| {
                let p = at(r[0] * k * cos(t), r[2], r[3] + r[1] * k * sin(t));
                rig.out(rig.head(p) * r[5] + rig.trunk(p) * (1.0 - r[5]))
            };
            grid.push(spot(1.07 * fold));
            back.push(spot(1.07 * fold - 0.14) - spot(1.07 * fold));
        }
    }
    cloth(b, cast, &grid, n, &back, col, col.scaled(0.6));
}

// Where a leg is at a height (cm): on the thigh or the shin.
fn leg_at(rig: &Rig, i: usize, h: f32) -> Vec3 {
    let (hip, knee, ankle) = (rig.hips[i], rig.knees[i], rig.ankles[i]);
    let (from, to) = if h > knee.y { (hip, knee) } else { (knee, ankle) };
    let t = ((from.y - h) / (from.y - to.y).max(1.0)).max(0.0).min(1.0);
    from.lerp(to, t)
}

// The skirt of a coat or a dress, from the waist round both legs down to `hem` over the ground, in folds.
fn skirt(b: &mut Batch, cast: &Cast, rig: &Rig, hem: f32, col: Color) {
    let waist = rig.trunk(at(0.0, 100.0, -2.0));
    let turn = rig.spec.hips_turn;
    let side = crate::statuepark_poses::turned(at(1.0, 0.0, 0.0), turn);
    let front = crate::statuepark_poses::turned(at(0.0, 0.0, 1.0), turn);
    let n = 18;
    let mut rows: Vec<Vec<Vec3>> = Vec::new();
    for j in 0..5 {
        let t = 1.0 - j as f32 / 4.0; // the hem first
        let h = waist.y + (hem - waist.y) * t;
        let (l, r) = (leg_at(rig, 0, h), leg_at(rig, 1, h));
        let legs = at((l.x + r.x) * 0.5, h, (l.z + r.z) * 0.5);
        let c = at(waist.x, h, waist.z).lerp(legs, (t * 2.0).min(1.0));
        let between = l - r;
        let wide = 18.0 + t * 3.0 + (between.dot(side).abs() * 0.5 + 9.0 - 18.0).max(0.0) * (t * 2.0).min(1.0);
        let deep = 14.0 + t * 4.0 + between.dot(front).abs() * 0.5 * (t * 2.0).min(1.0);
        rows.push((0..n).map(|i| {
            let a = i as f32 * 6.2831853 / n as f32 + t * 0.25;
            let k = if i % 2 == 0 { 1.0 + 0.06 * t } else { 1.0 - 0.1 * t };
            let lift = if j == 0 && i % 4 == 1 { 3.0 } else { 0.0 };
            rig.out(c + side * (wide * k * cos(a)) + front * (deep * k * sin(a)) + at(0.0, lift, 0.0))
        }).collect());
    }
    turned_shell(b, cast, &rows, col);
}

// A rough break: a closed lump round c, ragged along `axis`, `r` thick.
fn broken(b: &mut Batch, cast: &Cast, c: Vec3, axis: Vec3, r: f32, long: f32, col: Color) {
    let e1 = if axis.y.abs() < 0.9 { at(0.0, 1.0, 0.0).cross(axis).normalized() } else { at(1.0, 0.0, 0.0) };
    let e2 = e1.cross(axis);
    let row = |along: f32, k: f32, ragged: f32| -> Vec<Vec3> {
        (0..8).map(|i| {
            let t = i as f32 * 6.2831853 / 8.0;
            let jag = [0.0, 1.0, 0.2, 0.7, -0.2, 0.9, 0.1, 0.5][i];
            let p = c + axis * (along + jag * ragged) + (e1 * cos(t) + e2 * sin(t)) * (r * k * (0.9 + 0.1 * jag));
            at(p.x, p.y.max(0.0), p.z)
        }).collect()
    };
    let rows = [row(-long, 1.0, 0.0), row(0.0, 1.0, long * 0.5), row(long * 0.7, 0.5, long)];
    turned_shell(b, cast, &rows, col);
}

pub(crate) fn rifle(b: &mut Batch, cast: &Cast, rig: &Rig, foot: Vec3, top: Vec3, col: Color, dark: Color) {
    let up = (top - foot).normalized();
    let fwd = rig.dir(at(0.0, 0.0, 1.0));
    let across = rig.dir(at(1.0, 0.0, 0.0));
    let long = (top - foot).length();
    let p = |h: f32, f: f32| foot + up * h + fwd * f;
    // the stock: butt, wrist, and the fore-end under the barrel
    rod(b, cast, &[p(0.0, -1.0), p(5.0, -1.2), p(26.0, -0.6), p(35.0, 0.0)], &[2.4, 2.5, 1.8, 2.0], &[6.0, 6.0, 2.6, 2.6], across, 4, col);
    rod(b, cast, &[p(57.0, 0.2), p(80.0, 0.2)], &[2.5, 2.3], &[2.6, 2.4], across, 4, col);
    rod(b, cast, &[p(34.0, 1.2), p(58.0, 1.2)], &[2.3, 2.3], &[2.4, 2.4], across, 6, dark); // the action
    rod(b, cast, &[p(56.0, 1.0), p(long, 0.6)], &[1.4, 1.2], &[1.4, 1.2], across, 6, dark); // the barrel
    rod(b, cast, &[p(40.0, 1.2), p(40.0, 1.2) - across * 6.0 - up * 1.5], &[1.0, 1.4], &[1.0, 1.4], fwd, 4, dark); // the bolt
    rod(b, cast, &[p(long - 7.0, 1.6), p(long - 4.0, 1.6)], &[0.5, 0.5], &[2.2, 0.6], across, 4, dark); // the foresight
}

pub(crate) fn flag(b: &mut Batch, cast: &Cast, rig: &Rig, foot: Vec3, top: Vec3, col: Color, dark: Color) {
    let up = (top - foot).normalized();
    let fwd = rig.dir(at(0.0, 0.0, 1.0));
    rod(b, cast, &[foot, top], &[2.3, 2.0], &[2.3, 2.0], fwd, 6, dark);
    rod(b, cast, &[top, top + up * 4.0, top + up * 11.0], &[1.5, 3.4, 0.2], &[1.5, 1.6, 0.2], fwd.cross(up), 4, dark);
    // the cloth hangs from the top of the pole out over the other's head, in deep folds, and sags towards its far end
    let fly = rig.dir(at(-1.0, 0.0, -0.12)).normalized();
    let (n, m) = (9, 6);
    let (mut grid, mut back) = (Vec::new(), Vec::new());
    for j in 0..m {
        let h = j as f32 / (m - 1) as f32;
        let hoist = top - up * (3.0 + (1.0 - h) * 46.0);
        for i in 0..n {
            let u = i as f32 / (n - 1) as f32;
            let wave = sin(u * 10.0 + h * 2.2) * 8.0 * u.min(0.5) * 2.0;
            let sag = u * u * (30.0 + (1.0 - h) * 12.0) + u * (1.0 - h) * 8.0;
            grid.push(hoist + fly * (u * 72.0) + fwd * wave - at(0.0, sag, 0.0));
            back.push(fwd * -1.8);
        }
    }
    cloth(b, cast, &grid, n, &back, col, col.scaled(0.82));
}

// ---- a figure

pub(crate) fn carve(b: &mut Batch, cast: &Cast, m: &Stone) {
    carve_with(b, cast, m, false);
}

// The same; `dressed` leaves out what of the body itself lies under the clothes: only the head, the hands and the feet are drawn of it
// (for reliefs, where every vertex counts and nothing is seen from below).
pub(crate) fn carve_with(b: &mut Batch, cast: &Cast, m: &Stone, dressed: bool) {
    let (rig, kit) = (&m.rig, m.kit);
    let stone = cast.base.mix(cast.shadow, 0.2);
    let deep = cast.base.mix(cast.shadow, 0.5);
    let dark = cast.base.mix(cast.shadow, 0.68);
    for (n, (points, faces)) in parts(kit).iter().enumerate() {
        let drawn = |f: &[u16; 6]| {
            if points[f[0] as usize][3] == 31 {
                return false; // stone never blinks
            }
            let seen = |q: &[i16; 8]| q[1] >= 13500 && q[0].abs() < 1800 || q[1] < 1600 || q[0].abs() > 6200;
            if dressed && n == 0 && !(0..4).any(|i| seen(&points[f[i] as usize])) {
                return false;
            }
            if kit & HEADLESS != 0 && of_bone(points, f, ["Head", "Neck"]) {
                return false;
            }
            !(kit & ARMLESS != 0 && (0..4).any(|i| points[f[i] as usize][0] > 4500))
        };
        let place = |p: Vec3, bone: &str, other: &str, share: f32| rig.place(p, bone, other, share);
        let paint = |mat: u16, tone: u16, q: Vec3| weathered(cast, mat, tone, q);
        cast.part_by(b, points, faces, &drawn, &place, &paint);
    }
    if kit & HELMET != 0 {
        helmet(b, cast, rig, stone);
    }
    if kit & SHAWL != 0 {
        shawl(b, cast, rig, stone);
    }
    if m.hem > 0.0 {
        skirt(b, cast, rig, m.hem, if kit & WOMAN != 0 { stone } else { deep });
    }
    if kit & HEADLESS != 0 {
        let c = rig.out(rig.trunk(at(0.0, 140.5, -2.0)));
        broken(b, cast, c, at(0.0, 1.0, 0.0), 9.4, 4.5, cast.base);
    }
    if kit & ARMLESS != 0 {
        let c = rig.out(rig.elbows[0]);
        let axis = rig.dir(rig.elbows[0] - rig.shoulders[0]).normalized();
        broken(b, cast, c, axis, 6.6, 4.5, cast.base);
    }
    if m.holds == RIFLE {
        rifle(b, cast, rig, rig.out(a3(m.shaft)), rig.out(a3(m.top)), deep, dark);
    } else if m.holds == FLAG {
        flag(b, cast, rig, rig.out(a3(m.shaft)), rig.out(a3(m.top)), stone, dark);
    } else if m.holds == POLE {
        rod(b, cast, &[rig.out(a3(m.shaft)), rig.out(a3(m.top))], &[2.3, 2.0], &[2.3, 2.0], rig.dir(at(0.0, 0.0, 1.0)), 6, dark);
    } else if m.holds == GRENADE {
        let c = rig.wrists[1];
        let hand = &rig.spec.arms[1].hand;
        let d = rig.dir(a3(hand.back)).normalized();
        let c = rig.out(a3(hand.at) + (c - rig.wrists[1]));
        rod(b, cast, &[c - d * 10.0, c + d * 9.0], &[2.0, 2.0], &[2.0, 2.0], at(1.0, 0.0, 0.0), 6, deep);
        rod(b, cast, &[c + d * 9.0, c + d * 19.0], &[4.6, 4.6], &[4.6, 4.6], at(1.0, 0.0, 0.0), 8, dark);
    } else if m.holds == DOFFED {
        // the cap between his hands, its crown forward
        let between = (rig.wrists[0] + rig.wrists[1]) * 0.5 + at(0.0, -2.0, 8.0);
        let put = |p: Vec3| {
            let d = p - at(0.0, 164.0, 3.0);
            rig.out(between + at(d.x, d.z * 0.5 - d.y * 0.6, d.y * 0.8 + d.z * 0.5))
        };
        fallen(b, cast, &[(&MAN_CAP_POINTS, &MAN_CAP_FACES)], ["Head", "Head"], &put);
    }
}

// From afar: the same pose in a few tapered limbs.
pub(crate) fn afar(b: &mut Batch, cast: &Cast, m: &Stone) {
    let (rig, kit) = (&m.rig, m.kit);
    let stone = cast.base.mix(cast.shadow, 0.2);
    let mut limb = |from: Vec3, to: Vec3, r: f32, tip: f32| {
        let (u, w) = (cast.at(from), cast.at(to));
        let k = cast.scale * 100.0;
        link(b, u, w, r * k, tip * k, stone);
    };
    let pelvis = rig.out(rig.trunk(at(0.0, 84.0, -2.0)));
    let neck = rig.out(rig.trunk(at(0.0, 137.0, -2.0)));
    for i in 0..2 {
        if m.hem <= 0.0 {
            limb(rig.out(rig.hips[i]), rig.out(rig.knees[i]), 8.5, 6.0);
            limb(rig.out(rig.knees[i]), rig.out(rig.ankles[i] - at(0.0, 7.0, 0.0)), 6.0, 5.0);
        } else {
            limb(rig.out(rig.knees[i]), rig.out(rig.ankles[i] - at(0.0, 7.0, 0.0)), 6.0, 5.0);
        }
        limb(rig.out(rig.shoulders[i]), rig.out(rig.elbows[i]), 6.5, 4.8);
        if !(kit & ARMLESS != 0 && i == 0) {
            limb(rig.out(rig.elbows[i]), rig.out(rig.wrists[i]), 4.8, 3.6);
        }
    }
    if m.hem > 0.0 {
        limb(at(pelvis.x, rig.out(at(0.0, m.hem, 0.0)).y, pelvis.z), pelvis, 21.0, 16.0);
    }
    limb(pelvis, neck, 14.0, 18.0);
    if kit & HEADLESS == 0 {
        let big = if kit & (HELMET | SHAWL) != 0 { 12.0 } else { 9.0 };
        limb(neck, rig.out(rig.head(at(0.0, 169.0, 0.0))), 7.0, big);
    }
    if m.holds == RIFLE || m.holds == FLAG {
        limb(rig.out(a3(m.shaft)), rig.out(a3(m.top)), 3.0, 2.0);
    }
    if m.holds == FLAG {
        let top = rig.out(a3(m.top));
        let fly = rig.dir(at(-1.0, 0.0, -0.12)).normalized();
        let q = [top - at(0.0, 3.0, 0.0), top + fly * 72.0 - at(0.0, 30.0, 0.0), top + fly * 72.0 - at(0.0, 80.0, 0.0), top - at(0.0, 50.0, 0.0)];
        let fwd = rig.dir(at(0.0, 0.0, 1.0));
        for s in [-1.0, 1.0] {
            let w = |p: Vec3| cast.at(p + fwd * s);
            quad_pts(b, w(q[0]), w(q[1]), w(q[2]), w(q[3]), cast.at((q[0] + q[2]) * 0.5 - fwd * (s * 30.0)), stone);
        }
    }
}

// Plinths carry, besides the figures, what has fallen from them: a forearm before the thrower, a head before the man who lost it.
fn rubble(b: &mut Batch, cast: &Cast, k: usize, detail: bool) {
    if !detail {
        return;
    }
    if k == 2 {
        // the left forearm and its hand, on their side
        let put = |p: Vec3| at(6.0 + (p.x - 60.0) * 0.94 - (p.z + 6.0) * 0.34, 4.2 + (p.y - 132.8), 40.0 + (p.x - 60.0) * 0.34 + (p.z + 6.0) * 0.94);
        fallen(b, cast, &parts(0), ["LeftForeArm", "LeftHand"], &put);
        // the sleeve from the break to its cuff
        rod(b, cast, &[put(at(46.0, 132.8, -6.0)), put(at(61.0, 132.8, -6.0))], &[5.6, 4.6], &[5.6, 4.6], at(0.0, 1.0, 0.0), 8, cast.base.mix(cast.shadow, 0.3));
        broken(b, cast, put(at(46.0, 132.8, -6.0)), at(-0.94, 0.0, -0.34), 5.4, 3.0, cast.base);
    } else if k == 4 {
        // the head, on its cheek
        let lie = |p: Vec3| {
            let d = p - at(0.0, 156.0, 1.0);
            let q = at(d.x * 0.17 - d.y * 0.985, d.y * 0.17 + d.x * 0.985, d.z);
            at(14.0, 8.6, 37.0) + crate::statuepark_poses::turned(q, 0.5)
        };
        fallen(b, cast, &parts(HELMET), ["Head", "Head"], &lie);
        broken(b, cast, lie(at(0.0, 147.0, -1.0)), lie(at(0.0, 146.0, -1.0)) - lie(at(0.0, 147.0, -1.0)), 6.4, 2.6, cast.base);
    }
}

fn casting(origin: Vec3, front: Vec3, base: Color, shadow: Color) -> Cast {
    Cast { pose: crate::statues::WORKER, origin: origin, front: front, scale: UNIT * 0.01, base: base, shadow: shadow }
}

// Where the pairs stand in the park's frame, for the check's budget.
pub fn pair_spots() -> Vec<[f64; 2]> {
    (0..6).map(|k| [PAIRS_A + PAIRS_GAP * (k as f64), PAIRS_O]).collect()
}

// What the check (survivalcheck places) is told of a figure, in game units: its vertices, how far off the plinth's top the worst of the places
// is that should rest on it (its feet, a knee on the ground, a rifle's butt), how far the worst of what is low reaches over the edge that is
// left 6 units inside the plinth's, and how far a leg or an arm falls short of where it should be.
pub struct Measure {
    pub pair: usize,
    pub vertices: usize,
    pub off: f32,
    pub over: f32,
    pub short: f32,
}

pub fn survey() -> Vec<Measure> {
    let grey = Color { r: 180, g: 178, b: 168 };
    let mut out = Vec::new();
    for k in 0..6 {
        let (x, y) = two(k);
        for m in [x, y] {
            let cast = casting(Vec3::ZERO, at(0.0, 0.0, 1.0), grey, grey);
            let mut b = Batch::new();
            carve(&mut b, &cast, &m);
            let mut rest: Vec<Vec3> = Vec::new();
            for i in 0..2 {
                rest.push(m.rig.out(m.rig.balls[i]));
                if m.rig.spec.legs[i].kneels {
                    rest.push(m.rig.out(m.rig.knees[i]));
                }
            }
            if m.holds == RIFLE {
                rest.push(m.rig.out(a3(m.shaft)));
            }
            let mut off: f32 = 0.0;
            for c in rest.iter() {
                let mut low: f32 = 1.0e9;
                for q in b.positions.iter() {
                    let (dx, dz) = (q.x * 100.0 - c.x * UNIT, q.z * 100.0 - c.z * UNIT);
                    if dx * dx + dz * dz < 144.0 {
                        low = low.min(q.y * 100.0);
                    }
                }
                off = off.max(low.abs());
            }
            let mut over: f32 = -1.0e9;
            for q in b.positions.iter() {
                off = off.max(-q.y * 100.0);
                if q.y * 100.0 < 25.0 {
                    over = over.max(q.x.abs() * 100.0 - (TOP_HALF[0] as f32 - 6.0)).max(q.z.abs() * 100.0 - (TOP_HALF[1] as f32 - 6.0));
                }
            }
            out.push(Measure { pair: k, vertices: b.positions.len(), off: off, over: over, short: m.rig.short * UNIT });
        }
    }
    out
}

// A block of a plinth between two heights, its faces leaning in from `low` to `high` (half as long and half as deep).
fn step(p: &mut Patch, park: &Park, a: f64, low: [f64; 2], high: [f64; 2], z0: f64, z1: f64, col: Color) {
    let mid = [a, PAIRS_O, (z0 + z1) * 0.5];
    let q = |s: f64, t: f64, h: [f64; 2], z: f64| [a + s * h[0], PAIRS_O + t * h[1], z];
    face(p, park, [q(-1.0, -1.0, high, z1), q(1.0, -1.0, high, z1), q(1.0, 1.0, high, z1), q(-1.0, 1.0, high, z1)], mid, col);
    for t in [-1.0, 1.0] {
        face(p, park, [q(-1.0, t, low, z0), q(1.0, t, low, z0), q(1.0, t, high, z1), q(-1.0, t, high, z1)], mid, col);
        face(p, park, [q(t, -1.0, low, z0), q(t, 1.0, low, z0), q(t, 1.0, high, z1), q(t, -1.0, high, z1)], mid, col);
    }
}

// The six pairs, on their plinths, looking at the pool.
fn pairs(p: &mut Patch, park: &Park) {
    let pal = p.pal;
    let z = park.terraces[1].z;
    let base = pal.hex(0x8e8679);
    let cap = pal.hex(0xa9a193);
    for k in 0..6 {
        let a = PAIRS_A + PAIRS_GAP * (k as f64);
        if !holds(p, park, a, PAIRS_O) {
            continue;
        }
        p.b.mat = MAT_CONCRETE;
        step(p, park, a, [136.0, 87.0], [136.0, 87.0], z - 5.0, z + 7.0, base);
        step(p, park, a, [136.0, 87.0], [128.0, 79.0], z + 7.0, z + 12.0, base);
        step(p, park, a, [127.0, 78.0], [127.0, 78.0], z + 12.0, z + 30.0, base);
        step(p, park, a, [127.0, 78.0], [134.0, 84.0], z + 30.0, z + 34.0, cap);
        step(p, park, a, [134.0, 84.0], TOP_HALF, z + 34.0, z + PLINTH, cap);
        // (in two halves: what stops is only looked for so far outside its chunk)
        for half in [-67.0, 67.0] {
            stop(p, park, KIND_STAND, a + half - 67.0, a + half + 67.0, PAIRS_O - 84.0, PAIRS_O + 84.0, z - 5.0, z + PLINTH);
        }
        p.b.mat = MAT_CONCRETE;
        // the figure's front is to the pool, so its left is against `a`
        let front = Vec3::new(park.at.uy as f32, 0.0, -park.at.ux as f32);
        let cast = casting(v(p, park, a, PAIRS_O, z + PLINTH), front, pal.hex(0xd8d2c2), pal.hex(0x746f60));
        let (x, y) = two(k);
        for m in [x, y] {
            // shots and aircraft end at the body (walkers already at the plinth)
            let body = m.rig.out(m.rig.trunk(at(0.0, 110.0, -2.0)));
            let tall = m.rig.out(m.rig.head(at(0.0, 168.0, 0.0))).y;
            let (ca, co) = (a - (body.x * UNIT) as f64, PAIRS_O - (body.z * UNIT) as f64);
            stop(p, park, KIND_STAND, ca - 27.0, ca + 27.0, co - 27.0, co + 27.0, z + PLINTH, z + PLINTH + (tall * UNIT) as f64);
            if p.detail {
                carve(p.b, &cast, &m);
            } else {
                afar(p.b, &cast, &m);
            }
        }
        rubble(p.b, &cast, k, p.detail);
    }
}

// The man of the square: the rock of the basin goes up into a chest, shoulders and a head, one arm holds a rifle's barrel, one the rock.
fn rising(p: &mut Patch, park: &Park) {
    let a = BASIN[0];
    if !holds(p, park, a, 0.0) {
        return;
    }
    let pal = p.pal;
    let rock = pal.hex(0x8b8376);
    let z = park.terraces[2].z;
    let (x, y) = park.at.at(a, 0.0);
    let (lx, ly) = (x - p.ox(), y - p.oy());
    p.b.mat = MAT_ROCK;
    boulder(p.b, lx, ly, z + 30.0, 74.0, 78.0, 74.0, 911, rock.scaled(0.86));
    boulder(p.b, lx + 8.0, ly - 6.0, z + 90.0, 56.0, 66.0, 56.0, 415, rock);
    // The sentry rises out of the rock, looking down the steps. Only the
    // upper body shows. The rifle stands in the crook of his right hand.
    let guard = crate::statues::Cast {
        pose: crate::statues::GUARD, origin: v(p,park,a,0.0,z+2.0),
        front: Vec3::new(park.at.ux as f32,0.0,park.at.uy as f32), scale: 0.0168,
        base: pal.hex(0xbeb7a7), shadow: pal.hex(0x595447),
    };
    if p.detail {
        guard.draw(p.b);
    } else {
        // from afar: a body, a neck and a head, and the arms bent as the casting's are (statues.rs)
        let (coat, skin) = (guard.base.mix(guard.shadow, 0.26), guard.base);
        let mut limb = |from: [f32; 3], to: [f32; 3], r: f32, tip: f32, col: Color| {
            link(p.b, guard.at(Vec3::new(from[0], from[1], from[2])), guard.at(Vec3::new(to[0], to[1], to[2])), r, tip, col);
        };
        limb([0.0, 78.0, 0.0], [-1.0, 139.0, -3.0], 27.0, 31.0, coat);
        limb([0.0, 137.0, -2.0], [0.0, 152.0, 4.0], 11.0, 12.0, skin);
        limb([0.0, 149.0, 4.0], [0.0, 171.0, 4.0], 17.0, 14.0, guard.base.mix(guard.shadow, 0.3));
        for (elbow, hand) in [([-40.0, 110.0, 10.0], [-28.0, 119.0, 30.0]), ([36.0, 106.0, 1.0], [31.0, 79.0, 9.0])] {
            let shoulder = [if elbow[0] < 0.0 { -19.0 } else { 18.0 }, 133.0, -4.0];
            limb(shoulder, elbow, 13.0, 10.0, coat);
            limb(elbow, hand, 10.0, 7.0, coat);
        }
    }
    // Sink the stock and the lower edge of the jacket into the broken stone.
    boulder(p.b, lx, ly, z + 127.0, 51.0, 31.0, 49.0, 749, rock);
    let rifle = |h: f32| guard.at(Vec3::new(-27.0,h,34.0+(h-119.0)*0.13));
    let metal = pal.hex(0x756f63);
    link(p.b,rifle(30.0),rifle(92.0),10.0,6.0,metal);
    link(p.b,rifle(90.0),rifle(113.0),7.0,5.0,metal);
    link(p.b,rifle(112.0),rifle(144.0),4.0,3.6,metal);
    link(p.b,rifle(144.0),rifle(174.0),2.8,2.6,metal);
    link(p.b,rifle(168.0),rifle(171.0),4.1,4.1,rock);
    round_stop(p, park, a, 0.0, 84.0, z - 5.0, z + 290.0);
}

pub fn add(p: &mut Patch, park: &Park) {
    if close(p, park, PAIRS_A + PAIRS_GAP * 2.5, PAIRS_O, 900.0) {
        pairs(p, park);
    }
    if close(p, park, BASIN[0], 0.0, 300.0) {
        rising(p, park);
    }
}
