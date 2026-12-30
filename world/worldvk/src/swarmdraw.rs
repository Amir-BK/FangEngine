// swarmdraw - the swarm (worldlib's swarm.rs) on the screen: thousands of the dead, each an instance of one of a few meshes that are skinned once and kept (fangvk's swarm_draw).
// Three meshes for a figure by how far it stands: the dressed figure's near one, its far one, and beyond that one of 48 triangles made here, in the same paint (people.vert), so
// that clothes and stride stay as they are at the change. With the look off: the clay body near and the made one far.

use fang::color::Color;
use fang::math::{cos, sin, Mat4, Vec3};
use fang::render::CullView;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_skinned, push_soft, HordeInstance, Vertex};
use worldlib::game::Game;
use worldlib::onslaught::{Onslaught, LODS};
use worldlib::people;
use worldlib::swarm::{Home, Noise, Swarm, MOST};
use worldlib::zombie_pose::{self, Anim};

const FIGURES: usize = 8; // of the dead who are anybody (people::dead_figure)
const STROLL: usize = 8; // poses of an amble,
const HURRIED: usize = 8; // of the shamble towards something,
const STAND: usize = 4; // and of standing about
const POSES: usize = STROLL + HURRIED + STAND;
const TINY: usize = 2; // the level of detail made here
const NEAR: f32 = 13.3; // renderer units (3 m) from the camera: the near mesh within 40 m,
const FAR: f32 = 40.0; // the far one within 120 m
const WIDEN: f32 = 0.35; // and far off they are drawn a little stouter, up to this much more at 300 m, so that they stay people and not dots
const UNIT: f32 = 0.01; // renderer units to a game unit

pub struct SwarmDraw {
    meshes: Vec<MeshId>, // of the figures: figure * LODS + level, then pose; then the made one's poses
    lists: Vec<Vec<HordeInstance>>, // one for each mesh
    failed: bool,
    looked: bool, // FANG_SWARM has been acted on
    rich: bool,   // the meshes are the dressed ones
}

// FANG_SWARM=n: a swarm of n in the town nearest the start, without the mode; FANG_SWARM_NOISE=1: with a steady noise at its middle.
fn from_env(game: &mut Game, many: i64) {
    if many <= 0 || game.swarm.is_some() {
        return;
    }
    let towns = game.towns_near();
    if towns.is_empty() {
        eprintln!("worldvk: swarm: there is no town near the start");
        return;
    }
    let (x, y) = (towns[0].1, towns[0].2);
    let many = (many as usize).min(MOST);
    let r = ((many as f64).sqrt() * 45.0).max(900.0);
    game.swarm = Some(Swarm::new(game.world.seed_idx as u32 + 1, vec![Home { x: x, y: y, r: r, many: many as u32 }], Vec::new()));
    let noise = std::env::var("FANG_SWARM_NOISE").map_or(false, |v| v.trim() == "1");
    if noise {
        game.noises.push(Noise { x: x, y: y, reach: 9000.0, loud: 1.0 });
    }
    eprintln!("worldvk: swarm: {} about {:.0} {:.0}{}", many, x, y, if noise { ", with a noise there" } else { "" });
}

// A box, or with `sides` 3 a prism, from `a` to `b` (game units), `w` wide and `d` deep, without the end at `a`; `cap` is the paint of the end at `b`.
fn limb(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, w: f32, d: f32, sides: usize, mat: u8, paint: u8, cap: u8) {
    let along = b - a;
    let len = along.dot(along).sqrt();
    let up = along * (1.0 / len);
    let side = Vec3::new(1.0, 0.0, 0.0);
    let front = Vec3::new(0.0, up.z, -up.y);
    let front = if up.y < 0.0 { front * -1.0 } else { front };
    let mut ring: Vec<Vec3> = Vec::new();
    for k in 0..sides {
        let (s, f) = if sides == 4 {
            [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)][k]
        } else {
            [(-0.6f32, -0.4f32), (0.6, -0.4), (0.0, 0.6)][k]
        };
        ring.push(side * (s * w) + front * (f * d));
    }
    let mut tri = |p: [Vec3; 3], away: Vec3, paint: u8| {
        let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
        let l = n.dot(n).sqrt().max(1.0e-6);
        n = n * (1.0 / l);
        let flip = n.dot(away) < 0.0;
        if flip {
            n = n * -1.0;
        }
        let order = if flip { [0, 2, 1] } else { [0, 1, 2] };
        for i in order.iter() {
            let q = p[*i];
            out.push(Vertex { pos: [q.x, q.y, q.z], normal: [(n.x * 127.0) as i8, (n.y * 127.0) as i8, (n.z * 127.0) as i8, mat as i8], color: [paint, 0, 36, 100] });
        }
    };
    for k in 0..sides {
        let l = (k + 1) % sides;
        let away = (ring[k] + ring[l]) * 0.5;
        tri([a + ring[k], a + ring[l], b + ring[l]], away, paint);
        tri([a + ring[k], b + ring[l], b + ring[k]], away, paint);
    }
    tri([b + ring[0], b + ring[1], b + ring[2]], up, cap);
    if sides == 4 {
        tri([b + ring[0], b + ring[2], b + ring[3]], up, cap);
    }
}

// The made one, 60 units tall, looking along +z: legs, trunk, arms and head, `n` of the poses. `plain`: in colours of its own (the look off).
fn tiny(n: usize, mat: u8, plain: bool, out: &mut Vec<Vertex>) {
    out.clear();
    // (people.rs's regions of paint: top, thigh, skin, hair)
    let (top, legs, skin, hair) = (people::R_TOP, people::R_THIGH, people::R_SKIN, people::R_HAIR);
    let (swing, reach, bend) = if n < STROLL {
        (sin(n as f32 * 6.2832 / STROLL as f32) * 0.38, 0.15, 1.5)
    } else if n < STROLL + HURRIED {
        (sin((n - STROLL) as f32 * 6.2832 / HURRIED as f32) * 0.55, 1.2, 5.0)
    } else {
        (0.0, 0.05, 1.0 + (n - STROLL - HURRIED) as f32 * 0.4)
    };
    for side in 0..2 {
        let s = if side == 0 { -1.0f32 } else { 1.0 };
        let hip = Vec3::new(s * 3.6, 29.0, 0.0);
        let foot = hip + Vec3::new(0.0, -29.0 * cos(swing * s), 29.0 * sin(swing * s));
        limb(out, hip, foot, 5.6, 5.6, 3, mat, legs, legs);
        // one arm reaches further than the other
        let lift = reach * if side == 0 { 1.0 } else { 0.6 } - swing * s * 0.6;
        let shoulder = Vec3::new(s * 9.0, 47.0, bend);
        let hand = shoulder + Vec3::new(s * 1.0, -21.0 * cos(lift), 21.0 * sin(lift));
        limb(out, shoulder, hand, 4.4, 4.4, 3, mat, top, skin);
    }
    limb(out, Vec3::new(0.0, 27.0, 0.0), Vec3::new(0.0, 49.0, bend), 14.5, 8.0, 4, mat, top, top);
    limb(out, Vec3::new(0.0, 49.0, bend), Vec3::new(0.0, 59.0, bend + 1.5), 7.6, 8.0, 4, mat, skin, hair);
    if plain {
        for v in out.iter_mut() {
            v.color = if v.color[0] == top { [110, 108, 100, 255] } else if v.color[0] == legs { [74, 80, 92, 255] } else if v.color[0] == hair { [62, 50, 40, 255] } else { [160, 150, 134, 255] };
        }
    }
}

// The shared pose of the onslaught's (zombie_pose.rs) that stands for pose `n` here; clay's with the look off.
fn pose_of(n: usize, rich: bool) -> usize {
    if !rich {
        return if n < STROLL + HURRIED {
            worldlib::onslaught::walk_pose(false, (n % STROLL) as f32 / STROLL as f32) as usize
        } else {
            worldlib::onslaught::idle_pose((n - STROLL - HURRIED) as f32 / STAND as f32) as usize
        };
    }
    let mut a = Anim::none();
    if n < STROLL + HURRIED {
        a.phase = (n % STROLL) as f32 / STROLL as f32;
        a.moving = 1.0;
        a.urge = if n < STROLL { 0.0 } else { 1.0 };
        a.alert = a.urge;
    } else {
        a.clock = (n - STROLL - HURRIED) as f32 * 2.1;
    }
    zombie_pose::shared_index(&a, 0)
}

impl SwarmDraw {
    pub fn new() -> SwarmDraw {
        SwarmDraw { meshes: Vec::new(), lists: Vec::new(), failed: false, looked: false, rich: false }
    }

    // FANG_SWARM (`many`), at the first frame.
    pub fn try_it(&mut self, game: &mut Game, many: Option<i64>) {
        if !self.looked {
            self.looked = true;
            from_env(game, many.unwrap_or(0));
        }
    }

    // Every mesh, skinned once.
    fn build(&mut self, gpu: &mut Gpu, on: &mut Onslaught) -> Result<(), String> {
        let since = std::time::Instant::now();
        let rich = on.rich() && gpu.look_on();
        let mut bones: Vec<Mat4> = Vec::new();
        let mut mats: Vec<Mat4> = Vec::new();
        let mut posed: Vec<Vertex> = Vec::new();
        let mut scratch: Vec<Vec3> = Vec::new();
        let mut verts: Vec<Vertex> = Vec::new();
        // the figures' meshes come in the skeleton's units, the made one in game units; both end up in game units
        let mut corners = 0;
        let grow = Mat4::trs(Vec3::ZERO, fang::math::Quat::IDENTITY, on.upm);
        let mut mat = 0u8;
        let figures = if rich { FIGURES } else { 1 };
        for f in 0..figures {
            for lod in 0..LODS {
                for n in 0..POSES {
                    on.pose_bones(pose_of(n, rich), &mut bones);
                    verts.clear();
                    if rich {
                        if let Some(m) = on.bucket_dressed((f * LODS + lod) * on.poses()) {
                            mat = m.verts[0].mat;
                            push_soft(m, &bones, &grow, &mut mats, &mut posed, &mut verts);
                        }
                    } else {
                        push_skinned(on.mesh(1), &bones, &grow, &mut mats, &mut scratch, &mut verts);
                    }
                    corners += verts.len();
                    self.meshes.push(gpu.upload_mesh(&verts)?);
                }
            }
        }
        for n in 0..POSES {
            tiny(n, mat, !rich, &mut verts);
            corners += verts.len();
            self.meshes.push(gpu.upload_mesh(&verts)?);
        }
        for _m in 0..self.meshes.len() {
            self.lists.push(Vec::new());
        }
        eprintln!("worldvk: swarm: {} meshes, {} vertices, built in {} ms", self.meshes.len(), corners, since.elapsed().as_millis());
        Ok(())
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &mut Game, cull: &CullView) {
        let swarm = match &game.swarm {
            Some(s) => s,
            None => return,
        };
        if self.failed {
            return;
        }
        let rich = game.onslaught.rich() && gpu.look_on();
        // (the look may be changed while it runs: then they are made anew)
        if !self.meshes.is_empty() && rich != self.rich {
            for m in self.meshes.iter() {
                gpu.release_mesh(*m);
            }
            self.meshes.clear();
            self.lists.clear();
        }
        if self.meshes.is_empty() {
            self.rich = rich;
            if let Err(e) = self.build(gpu, &mut game.onslaught) {
                eprintln!("worldvk: swarm: {}", e);
                self.failed = true;
                return;
            }
        }
        let figures = if rich { FIGURES } else { 1 };
        let made = figures * LODS * POSES;
        for l in self.lists.iter_mut() {
            l.clear();
        }
        let eye = cull.camera_position();
        let reach = game.reach - 2.0;
        for s in swarm.seen.iter() {
            let pos = Vec3::new(((s.x - game.ox) * 0.01) as f32, (s.z * 0.01) as f32, ((s.y - game.oy) * 0.01) as f32);
            if !cull.sphere_visible(pos, 0.8, reach) {
                continue;
            }
            let pose = if s.pace < 6.0 {
                // (each stance is held a couple of seconds, each in its own time)
                STROLL + HURRIED + (swarm.time * 0.5 + ((s.look >> 9) % 64) as f64 * 0.13) as usize % STAND
            } else if s.pace < 55.0 {
                ((s.phase * STROLL as f32) as usize).min(STROLL - 1)
            } else {
                STROLL + ((s.phase * HURRIED as f32) as usize).min(HURRIED - 1)
            };
            // (each changes its mesh at a distance of its own, so that no ring is seen to go over the crowd)
            let d = pos - eye;
            let own = 0.85 + ((s.look >> 17) & 255) as f32 * (0.3 / 255.0);
            let d2 = d.dot(d) / (own * own);
            let lod = if d2 < NEAR * NEAR { 0 } else if d2 < FAR * FAR { 1 } else { TINY };
            let (bytes, wide, tall) = people::zombie_look(s.look, false, false);
            let figure = people::dead_figure(s.look, false, false, people::DRESS_ANY) % figures;
            let mesh = if lod == TINY { made + pose } else { (figure * LODS + lod) * POSES + pose };
            // the meshes look along +z, the swarm's yaw along -z
            let (c, sn) = (-cos(s.yaw), -sin(s.yaw));
            let far = ((d.dot(d).sqrt() - FAR) / 60.0).max(0.0).min(1.0);
            let (w, t) = (UNIT * wide * (1.0 + WIDEN * far), UNIT * tall * (1.0 + WIDEN * 0.4 * far));
            let tint = if rich {
                people::dead_look(bytes, figure)
            } else {
                let v = 200 + (bytes[0] % 56);
                let k = Color::rgb(v, 200 + (bytes[1] % 56), 210);
                [k.r, k.g, k.b, 255]
            };
            self.lists[mesh].push(HordeInstance { row0: [c * w, 0.0, sn * w, pos.x], row1: [0.0, t, 0.0, pos.y], row2: [-sn * w, 0.0, c * w, pos.z], tint: tint });
        }
        for m in 0..self.meshes.len() {
            // only the near meshes throw shadows: of a crowd within 120 m they were too dear
            let near = m < made && (m / POSES) % LODS == 0;
            gpu.swarm_draw(self.meshes[m], &self.lists[m], MOST, rich, near);
        }
    }
}
