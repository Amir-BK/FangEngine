// skypose - a dive as it is seen (docs/design/vehicles.md, V1; the rules are skydive.rs): the figure's postures in free fall, under the
// canopy and before the ground, the parachute pack on its back, and what `Game` hands to the canopy's mesh (chute.rs) and the camera. Nothing
// here is read by any rule.
//
// The postures are made in the figure's model space (+Y up, +Z forward, +X its left, metres) and turned about the hips: flat and head down
// are the same figure lying forward.

use fang::anim::{Pose, Skeleton};
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{clamp, sin, Mat4, Quat, Vec3, PI};
use fang::skin::SkinMesh;

use crate::character::Character;
use crate::chute::{self, Canopy, Fallen};
use crate::flight::GU;
use crate::game::Game;
use crate::rigdata;
use crate::skydive::{self, Diving, Landed};
use crate::survive_held::{self, Reach};
use crate::survive_rounds;

const SPINE0: usize = 1;
const SPINE1: usize = 2;
const SPINE2: usize = 3;
const NECK: usize = 4;
const HEAD: usize = 5;

// The camera's extra length, game units: in free fall, and under the canopy, so that its front edge is seen.
const CAM_FALL: f32 = 110.0;
const CAM_CANOPY: f32 = 330.0;

// What the posture is made of, each blended between two steps of the dive.
#[derive(Clone, Copy)]
pub struct Falling {
    pub tip: f32,
    pub open: f32,
    pub brakes: f32,
    pub turn: f32,
    pub legs: f32,   // forward for the landing, 0 to 1
    pub buffet: f32, // how hard the air shakes the limbs, 0 to 1
    pub time: f32,   // seconds
}

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

fn between(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

// The posture one of three ways (spread out, flat, head down) by `tip`, -1 to 1.
fn by_tip(spread: Vec3, flat: Vec3, head: Vec3, tip: f32) -> Vec3 {
    if tip < 0.0 { between(flat, spread, -tip) } else { between(flat, head, tip) }
}

// A point of one side from the left one's (`s` 1 left, -1 right).
fn sided(v: Vec3, s: f32) -> Vec3 {
    Vec3::new(v.x * s, v.y, v.z)
}

impl Character {
    // The pose out of an aircraft, and the matrix that puts the hips where the rules have them.
    pub(crate) fn pose_air(&mut self, f: Falling, ox: f64, oy: f64) -> Mat4 {
        let mut p = Pose::new(rigdata::BONES);
        p.copy_from(&self.anim.pose);
        self.held = None;
        let h = chute::hang(f.open);
        let free = 1.0 - h;
        let x = Vec3::new(1.0, 0.0, 0.0);
        // arched in the air, the chin up; under the canopy a little leant back
        for b in [SPINE0, SPINE1, SPINE2] {
            survive_held::turn(&self.skel, &mut p, b, Quat::from_axis_angle(x, -0.13 * free * (1.0 - 0.6 * f.tip.max(0.0)) - 0.02 * h));
        }
        survive_held::turn(&self.skel, &mut p, NECK, Quat::from_axis_angle(x, -0.28 * free + 0.05 * h));
        survive_held::turn(&self.skel, &mut p, HEAD, Quat::from_axis_angle(x, -0.3 * free - 0.05 * h));
        let hips = p.root;
        let middle = survive_held::shoulders(&self.skel, &p);
        for i in 0..2 {
            let s = if i == 0 { 1.0 } else { -1.0 };
            let shake = |k: f32| -> Vec3 {
                let a = 0.017 * f.buffet * free;
                Vec3::new(sin(f.time * 31.0 + k), sin(f.time * 37.0 + 2.0 * k), sin(f.time * 43.0 + 3.0 * k)) * a
            };
            // a leg
            let ankle_free = by_tip(Vec3::new(0.40, -0.72, -0.26), Vec3::new(0.26, -0.66, -0.38), Vec3::new(0.13, -0.86, -0.10), f.tip);
            let swing = 0.05 * sin(f.time * 2.1 + if i == 0 { 0.0 } else { 2.4 });
            let ankle_hang = between(Vec3::new(0.12, -0.84, 0.05 + swing), Vec3::new(0.13, -0.62, 0.50), f.legs);
            let ankle = hips + sided(between(ankle_free, ankle_hang, h), s) + shake(1.7 + i as f32) * 1.5;
            let toes = sided(between(Vec3::new(0.1, -0.75, -0.65), Vec3::new(0.05, -0.45, 1.0), h), s);
            let knee = sided(between(Vec3::new(0.4, -0.1, 1.0), Vec3::new(0.1, 0.1, 1.0), h), s);
            self.put_leg(&mut p, i, ankle, toes, knee);
        }
        let mut reach: [Option<Reach>; 2] = [None, None];
        for i in 0..2 {
            let s = if i == 0 { 1.0 } else { -1.0 };
            // the toggle of this side is down by the brakes, and by a turn to this side
            let pull = f.brakes.max(if i == 0 { -f.turn } else { f.turn }).max(0.0);
            let k = 0.6 + 2.0 * i as f32;
            let shake = Vec3::new(sin(f.time * 29.0 + k), sin(f.time * 41.0 + 2.0 * k), sin(f.time * 33.0 + 3.0 * k)) * (0.02 * f.buffet * free);
            let grip_free = by_tip(Vec3::new(0.66, 0.10, -0.14), Vec3::new(0.50, 0.24, -0.18), Vec3::new(0.30, -0.54, -0.14), f.tip);
            let grip_hang = Vec3::new(0.27 + 0.02 * pull, 0.40 - 0.74 * pull, 0.08 + 0.05 * pull);
            let hand_free = by_tip(Vec3::new(1.0, 0.25, -0.1), Vec3::new(0.15, 1.0, -0.15), Vec3::new(0.1, -1.0, -0.1), f.tip);
            let pole_free = by_tip(Vec3::new(0.2, -1.0, 0.0), Vec3::new(1.0, -0.35, 0.0), Vec3::new(0.7, 0.0, -1.0), f.tip);
            let grip = middle + sided(between(grip_free, grip_hang, h), s) + shake;
            let hand = sided(between(hand_free, Vec3::new(0.0, 1.0, 0.1), h), s);
            let pole = sided(between(pole_free, Vec3::new(1.0, -0.5, -0.25), h), s);
            reach[i] = Some(Reach { grip: grip, hand: hand, pole: pole, palm: Vec3::ZERO });
        }
        self.put_arms(&mut p, reach[0], reach[1]);
        self.skel.world(&p, &mut self.mats);
        let k = 0.01 * self.units_per_metre;
        let q = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.yaw + PI).mul(chute::body(f.open, f.tip, f.turn, f.brakes));
        let at = Vec3::new(((self.x - ox) * 0.01) as f32, ((self.z + chute::HIP_HIGH) * 0.01) as f32, ((self.y - oy) * 0.01) as f32);
        Mat4::trs(at - q.rotate(hips * k), q, k)
    }
}

// A box bound to one bone, its corners in the rest pose: x, y and z from the lower to the higher.
fn block(m: &mut SkinMesh, skel: &Skeleton, bone: usize, lo: Vec3, hi: Vec3, colour: Color) {
    let mut v = [0u32; 8];
    for i in 0..8 {
        let p = Vec3::new(if i & 1 != 0 { hi.x } else { lo.x }, if i & 2 != 0 { hi.y } else { lo.y }, if i & 4 != 0 { hi.z } else { lo.z });
        v[i] = m.add_vertex(skel, bone, p);
    }
    // each face counter-clockwise from outside
    const FACES: [[usize; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    for f in FACES {
        m.add_tri(v[f[0]], v[f[1]], v[f[2]], colour);
        m.add_tri(v[f[0]], v[f[2]], v[f[3]], colour);
    }
}

// The parachute's pack and harness, to be drawn with the figure's bones.
pub(crate) fn pack(skel: &Skeleton) -> SkinMesh {
    let mut m = SkinMesh::new();
    let at = |bone: usize| -> Vec3 { skel.inverse_bind(bone).inverse_rigid().transform_point(Vec3::ZERO) };
    let s = at(SPINE2);
    let low = at(SPINE0);
    let canvas = Color::rgb(92, 98, 74);
    let flap = Color::rgb(70, 76, 58);
    let strap = Color::rgb(30, 32, 34);
    let buckle = Color::rgb(170, 170, 160);
    // the container: broad at the shoulders, its lid and the pilot chute's pouch under it
    block(&mut m, skel, SPINE2, Vec3::new(-0.17, s.y - 0.20, s.z - 0.27), Vec3::new(0.17, s.y + 0.12, s.z - 0.12), canvas);
    block(&mut m, skel, SPINE2, Vec3::new(-0.14, s.y + 0.12, s.z - 0.24), Vec3::new(0.14, s.y + 0.18, s.z - 0.12), flap);
    block(&mut m, skel, SPINE2, Vec3::new(-0.12, s.y - 0.12, s.z - 0.30), Vec3::new(0.12, s.y + 0.06, s.z - 0.27), flap);
    block(&mut m, skel, SPINE1, Vec3::new(-0.14, s.y - 0.34, s.z - 0.23), Vec3::new(0.14, s.y - 0.20, s.z - 0.11), flap);
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.075, side * 0.135);
        let (x0, x1) = (a.min(b), a.max(b));
        // over the shoulder and down the chest
        block(&mut m, skel, SPINE2, Vec3::new(x0, s.y + 0.10, s.z - 0.14), Vec3::new(x1, s.y + 0.15, s.z + 0.14), strap);
        block(&mut m, skel, SPINE2, Vec3::new(x0, s.y - 0.18, s.z + 0.12), Vec3::new(x1, s.y + 0.14, s.z + 0.16), strap);
        block(&mut m, skel, SPINE1, Vec3::new(x0, low.y - 0.06, s.z + 0.10), Vec3::new(x1, s.y - 0.18, s.z + 0.14), strap);
    }
    // across the chest
    block(&mut m, skel, SPINE2, Vec3::new(-0.11, s.y - 0.08, s.z + 0.13), Vec3::new(0.11, s.y - 0.04, s.z + 0.17), strap);
    block(&mut m, skel, SPINE2, Vec3::new(-0.03, s.y - 0.09, s.z + 0.16), Vec3::new(0.03, s.y - 0.03, s.z + 0.18), buckle);
    m
}

impl Game {
    // The posture of the figure in the dive, between its last two steps.
    pub(crate) fn falling(&self, d: &Diving) -> Falling {
        let t = d.between();
        let lerp = |a: f32, b: f32| -> f32 { a + (b - a) * t };
        let (a, b) = (&d.before, &d.now);
        let open = lerp(a.open, b.open);
        let legs = if b.state == skydive::FALLS { 0.0 } else { smooth((5.0 - b.height(&self.world) as f32) / 3.5) * chute::hang(open) };
        let air = ((b.vx * b.vx + b.vy * b.vy + b.vz * b.vz).sqrt() / 55.0) as f32;
        Falling { tip: lerp(a.tip, b.tip), open: open, brakes: lerp(a.brakes, b.brakes), turn: lerp(a.turn, b.turn), legs: legs, buffet: clamp(air, 0.0, 1.0), time: self.seconds as f32 }
    }

    // What is heard of a dive: the rush past the ears (m/s, as wind.patch has it), how loose the canopy's cloth is, the speed of the air
    // past it, and how the one who dives moves (renderer's axes, m/s).
    pub(crate) fn air_sound(&self) -> Option<(f32, f32, f32, Vec3)> {
        let d = self.dive.as_ref()?;
        let n = &d.now;
        let speed = (n.vx * n.vx + n.vy * n.vy + n.vz * n.vz).sqrt() as f32;
        let rush = speed * (1.0 - 0.45 * chute::hang(n.open));
        let flap = if n.state == skydive::OPENS { 0.35 + 0.65 * (1.0 - n.open) } else if n.state == skydive::GLIDES { 0.16 + 0.2 * n.brakes.max(n.turn.abs()) } else { 0.0 };
        let cloth = if n.state == skydive::FALLS { 0.0 } else { speed };
        Some((rush, flap.min(1.0), cloth, Vec3::new(n.vx as f32, n.vz as f32, n.vy as f32)))
    }

    // How much longer the camera's boom is to be.
    pub(crate) fn dive_camera(&self) -> f32 {
        match &self.dive {
            Some(d) => CAM_FALL + (CAM_CANOPY - CAM_FALL) * smooth(d.now.open * 1.4),
            None => 0.0,
        }
    }

    // The way the canopy falls (a unit vector over the ground, x and y): with the wind, and where there is no weather on past the one who
    // has stopped. Never back over the shoulder: the camera is there, and the cloth would sweep through it.
    fn downwind(&self, yaw: f32) -> (f64, f64) {
        let ahead = (-(sin(yaw) as f64), -(fang::math::cos(yaw) as f64));
        let right = (-ahead.1, ahead.0);
        let (mut a, mut r) = (0.8, 0.6);
        if let Some(s) = &self.skies {
            let w = survive_rounds::wind_of(s.wind.dir, 1.0);
            let l = (w[0] * w[0] + w[1] * w[1]).sqrt().max(1.0e-9);
            a = (w[0] * ahead.0 + w[1] * ahead.1) / l;
            r = (w[0] * right.0 + w[1] * right.1) / l;
        }
        if a < 0.2 {
            a = 0.2;
            r = if r < 0.0 { -0.98 } else { 0.98 };
        }
        (ahead.0 * a + right.0 * r, ahead.1 * a + right.1 * r)
    }

    // The canopy as this frame has it, over the one who dives or lying where one came down: into `b`, whose coordinates are the
    // renderer's. Nothing without one. `far`: the mesh for a distance.
    pub fn parachute(&self, b: &mut Batch) {
        self.other_canopies(b);
        self.bots_canopies(b);
        if let Some(d) = &self.dive {
            if d.now.state == skydive::FALLS {
                return;
            }
            let (at, yaw) = d.shown();
            let f = self.falling(d);
            let c = Canopy { at: at, yaw: yaw, open: f.open, tip: f.tip, brakes: f.brakes, turn: f.turn, hue: self.chute_hue, time: f.time };
            chute::canopy(&c, self.ox, self.oy, false, b);
        } else if let Some((l, since)) = &self.landed {
            self.lies(l, *since, self.chute_hue, b);
        }
    }

    // The canopy that lies where somebody came down `since` seconds ago, or nothing (never pulled, or gone).
    pub(crate) fn lies(&self, l: &Landed, since: f32, hue: u8, b: &mut Batch) {
        if l.canopy <= 0.05 {
            return; // never pulled
        }
        let f = Fallen { at: [l.x, l.y, l.z], yaw: l.yaw, wind: self.downwind(l.yaw), since: since, hue: hue };
        let dx = l.x - self.cam.x;
        let dy = l.y - self.cam.y;
        let far = dx * dx + dy * dy > (80.0 * GU) * (80.0 * GU);
        // on a roof it lies at the roof's height, else on the ground or the water there
        let world = &self.world;
        let (z, on) = (l.z, l.on);
        let floor = |x: f64, y: f64| -> f64 {
            if on == skydive::ROOF {
                z
            } else if world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                world.footing(x, y).max(world.water(x, y))
            } else {
                z
            }
        };
        chute::fallen(&f, &floor, self.ox, self.oy, far, b);
    }
}

// Which pair of colours a jump gets: by where it began, so that no dice are thrown and no clock is read.
pub(crate) fn hue_of(at: [f64; 3]) -> u8 {
    let h = at[0].to_bits().wrapping_mul(0x9e3779b97f4a7c15) ^ at[1].to_bits().wrapping_mul(0xc2b2ae3d27d4eb4f) ^ at[2].to_bits();
    ((h.wrapping_mul(0x2545f4914f6cdd1d) >> 40) % (chute::PAIRS as u64)) as u8
}
