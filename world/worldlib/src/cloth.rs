// cloth - lightweight XPBD/PBD vertex-level cloth simulation for the player's long coat hem (coat in clothes.py).
// Welds coincident corners of vertices tagged with bone[1] == BONE_BACK_SWING (34) into cloth particles, connects
// shared triangle edges as distance constraints, collides against animated thigh capsules + pelvis sphere, and
// writes model-space vertex overrides for fangvk::mesh::push_soft_displaced. Drawing only; zero cost when no coat is worn.

use fang::anim::Skeleton;
use fang::math::{sin, Mat4, Quat, Vec3};
use fang::skin::SoftMesh;

use crate::hair;
use crate::mats::MAT_CLOTH;

const HIPS: usize = 0;
const THIGH_L: usize = 14;
const SHIN_L: usize = 15;
const THIGH_R: usize = 18;
const SHIN_R: usize = 19;

#[derive(Clone, Copy)]
struct Particle {
    bind_pos: Vec3,
    pos: Vec3,
    vel: Vec3,
    pin: f32, // 0.0 free hem .. 1.0 waist anchor
}

#[derive(Clone, Copy)]
struct Edge {
    a: usize,
    b: usize,
    rest: f32,
}

pub struct ClothSim {
    ready: bool,
    ox: f64,
    oy: f64,
    oz: f64,
    last_x: f64,
    last_y: f64,
    last_z: f64,
    last_anchor: Vec3,
    particles: Vec<Particle>,
    edges: Vec<Edge>,
    vert_map: Vec<(u32, usize)>, // (SoftVert index, particle index)
    overrides: Vec<(u32, Vec3)>, // (SoftVert index, model-space position)
}

impl ClothSim {
    pub fn empty() -> ClothSim {
        ClothSim {
            ready: false,
            ox: 0.0,
            oy: 0.0,
            oz: 0.0,
            last_x: 0.0,
            last_y: 0.0,
            last_z: 0.0,
            last_anchor: Vec3::ZERO,
            particles: Vec::new(),
            edges: Vec::new(),
            vert_map: Vec::new(),
            overrides: Vec::new(),
        }
    }

    // Extracts coat-tail cloth particles (bone[1] == BONE_BACK_SWING) and edges from `mesh`.
    pub fn from_mesh(mesh: &SoftMesh, _skel: &Skeleton, active: bool) -> ClothSim {
        let mut sim = ClothSim::empty();
        if !active {
            return sim;
        }
        let n = mesh.verts.len();
        let mut p_of_v = vec![usize::MAX; n];
        let mut y_lo = 1.0e9f32;
        let mut y_hi = -1.0e9f32;

        for i in 0..n {
            let v = &mesh.verts[i];
            if v.mat != MAT_CLOTH || v.bone[1] as usize != hair::BONE_BACK_SWING {
                continue;
            }
            let bp = v.bind_pos;
            let mut found = usize::MAX;
            for p in 0..sim.particles.len() {
                if (sim.particles[p].bind_pos - bp).length_sq() < 1.0e-6 {
                    found = p;
                    break;
                }
            }
            if found == usize::MAX {
                found = sim.particles.len();
                sim.particles.push(Particle { bind_pos: bp, pos: Vec3::ZERO, vel: Vec3::ZERO, pin: 0.0 });
                if bp.y < y_lo {
                    y_lo = bp.y;
                }
                if bp.y > y_hi {
                    y_hi = bp.y;
                }
            }
            p_of_v[i] = found;
            sim.vert_map.push((i as u32, found));
        }
        if sim.particles.is_empty() {
            return sim;
        }
        let span = (y_hi - y_lo).max(0.05);
        for p in 0..sim.particles.len() {
            let t = ((sim.particles[p].bind_pos.y - y_lo) / span).max(0.0).min(1.0);
            // Top edge pinned tightly; lower hem flows freely
            sim.particles[p].pin = if t > 0.88 { 1.0 } else { t * t };
        }

        // Collect unique undirected triangle edges between cloth particles
        let nt = mesh.indices.len() / 3;
        for t in 0..nt {
            let i0 = mesh.indices[t * 3] as usize;
            let i1 = mesh.indices[t * 3 + 1] as usize;
            let i2 = mesh.indices[t * 3 + 2] as usize;
            let c0 = if i0 < n { p_of_v[i0] } else { usize::MAX };
            let c1 = if i1 < n { p_of_v[i1] } else { usize::MAX };
            let c2 = if i2 < n { p_of_v[i2] } else { usize::MAX };
            let pairs = [(c0, c1), (c1, c2), (c2, c0)];
            for e in 0..3 {
                let (u, w) = pairs[e];
                if u == usize::MAX || w == usize::MAX || u == w {
                    continue;
                }
                let (a, b) = if u < w { (u, w) } else { (w, u) };
                let rest = (sim.particles[a].bind_pos - sim.particles[b].bind_pos).length();
                if rest < 0.005 {
                    continue;
                }
                let mut seen = false;
                for k in 0..sim.edges.len() {
                    if sim.edges[k].a == a && sim.edges[k].b == b {
                        seen = true;
                        break;
                    }
                }
                if !seen {
                    sim.edges.push(Edge { a: a, b: b, rest: rest });
                }
            }
        }
        sim.overrides = vec![(0u32, Vec3::ZERO); sim.vert_map.len()];
        sim
    }

    pub fn is_active(&self) -> bool {
        !self.particles.is_empty()
    }

    pub fn overrides(&self) -> &[(u32, Vec3)] {
        if self.ready && !self.particles.is_empty() {
            &self.overrides
        } else {
            &[]
        }
    }

    fn to_world(&self, model_p: Vec3, wx: f64, wy: f64, wz: f64, q: Quat, met_scale: f32) -> Vec3 {
        let base = Vec3::new(
            ((wx - self.ox) * 0.01) as f32 / met_scale,
            ((wz - self.oz) * 0.01) as f32 / met_scale,
            ((wy - self.oy) * 0.01) as f32 / met_scale,
        );
        base + q.rotate(model_p)
    }

    fn to_model(&self, world_p: Vec3, wx: f64, wy: f64, wz: f64, q: Quat, met_scale: f32) -> Vec3 {
        let base = Vec3::new(
            ((wx - self.ox) * 0.01) as f32 / met_scale,
            ((wz - self.oz) * 0.01) as f32 / met_scale,
            ((wy - self.oy) * 0.01) as f32 / met_scale,
        );
        q.conjugate().rotate(world_p - base)
    }

    fn push_sphere(p: Vec3, c: Vec3, r: f32) -> Vec3 {
        let d = p - c;
        let l2 = d.length_sq();
        if l2 < r * r && l2 > 1.0e-8 {
            c + d * (r / l2.sqrt())
        } else {
            p
        }
    }

    fn push_capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> Vec3 {
        let ab = b - a;
        let ab2 = ab.length_sq().max(1.0e-6);
        let t = ((p - a).dot(ab) / ab2).max(0.0).min(1.0);
        let closest = a + ab * t;
        ClothSim::push_sphere(p, closest, r)
    }

    pub fn step(
        &mut self,
        skel: &Skeleton,
        mats: &[Mat4],
        world_x: f64,
        world_y: f64,
        world_z: f64,
        model_q: Quat,
        scale: f32,
        wind: Vec3,
        time: f32,
        dt: f32,
    ) {
        if self.particles.is_empty() || mats.len() <= SHIN_R || skel.bind_world.len() <= SHIN_R {
            return;
        }
        let k = hair::centimetre(skel);
        let met_scale = scale.max(0.0005);
        let jumped = !self.ready
            || (world_x - self.last_x).abs() > 250.0
            || (world_y - self.last_y).abs() > 250.0
            || (world_z - self.last_z).abs() > 250.0;

        if jumped {
            self.ox = world_x;
            self.oy = world_y;
            self.oz = world_z;
        } else if (world_x - self.ox).abs() > 4000.0 || (world_y - self.oy).abs() > 4000.0 {
            let shift = Vec3::new(
                ((world_x - self.ox) * 0.01) as f32 / met_scale,
                ((world_z - self.oz) * 0.01) as f32 / met_scale,
                ((world_y - self.oy) * 0.01) as f32 / met_scale,
            );
            for p in 0..self.particles.len() {
                self.particles[p].pos = self.particles[p].pos - shift;
            }
            self.last_anchor = self.last_anchor - shift;
            self.ox = world_x;
            self.oy = world_y;
            self.oz = world_z;
        }
        self.last_x = world_x;
        self.last_y = world_y;
        self.last_z = world_z;

        let hips_skin = mats[HIPS].mul(&skel.bind_world[HIPS].inverse_rigid());
        let anchor_w = self.to_world(Vec3::new(mats[HIPS].m[12], mats[HIPS].m[13], mats[HIPS].m[14]), world_x, world_y, world_z, model_q, met_scale);

        let mut targets: Vec<Vec3> = Vec::with_capacity(self.particles.len());
        for p in 0..self.particles.len() {
            let m_t = hips_skin.transform_point(self.particles[p].bind_pos);
            targets.push(self.to_world(m_t, world_x, world_y, world_z, model_q, met_scale));
        }

        if jumped {
            for p in 0..self.particles.len() {
                self.particles[p].pos = targets[p];
                self.particles[p].vel = Vec3::ZERO;
            }
            self.last_anchor = anchor_w;
            self.ready = true;
        } else {
            // Carry free particles with most of hip motion so running/turning doesn't whip the coat
            let carry = (anchor_w - self.last_anchor) * 0.65;
            for p in 0..self.particles.len() {
                if self.particles[p].pin >= 0.99 {
                    self.particles[p].pos = targets[p];
                    self.particles[p].vel = Vec3::ZERO;
                } else {
                    self.particles[p].pos = self.particles[p].pos + carry;
                }
            }
            self.last_anchor = anchor_w;
        }

        // Animated leg capsules and pelvis sphere in world metres
        let hip_l = self.to_world(Vec3::new(mats[THIGH_L].m[12], mats[THIGH_L].m[13], mats[THIGH_L].m[14]), world_x, world_y, world_z, model_q, met_scale);
        let knee_l = self.to_world(Vec3::new(mats[SHIN_L].m[12], mats[SHIN_L].m[13], mats[SHIN_L].m[14]), world_x, world_y, world_z, model_q, met_scale);
        let hip_r = self.to_world(Vec3::new(mats[THIGH_R].m[12], mats[THIGH_R].m[13], mats[THIGH_R].m[14]), world_x, world_y, world_z, model_q, met_scale);
        let knee_r = self.to_world(Vec3::new(mats[SHIN_R].m[12], mats[SHIN_R].m[13], mats[SHIN_R].m[14]), world_x, world_y, world_z, model_q, met_scale);
        let thigh_r = 10.8 * k;
        let pelvis_r = 13.5 * k;

        let wind_len = wind.length();
        let wind_cap = if wind_len > 10.0 { wind * (10.0 / wind_len) } else { wind };
        let wind_f = wind_cap * 0.42;

        let total_dt = dt.max(0.0).min(0.05);
        if total_dt > 0.0 && !jumped {
            let steps = if total_dt > 0.014 { 2usize } else { 1usize };
            let h = total_dt / (steps as f32);
            let damp = 1.0 / (1.0 + 6.8 * h);
            let max_drift = 14.0 * k;
            let max_drift2 = max_drift * max_drift;
            let np = self.particles.len();
            let mut old_pos: Vec<Vec3> = vec![Vec3::ZERO; np];

            for _step in 0..steps {
                for p in 0..np {
                    old_pos[p] = self.particles[p].pos;
                    let pin = self.particles[p].pin;
                    if pin >= 0.99 {
                        self.particles[p].pos = targets[p];
                        self.particles[p].vel = Vec3::ZERO;
                        continue;
                    }
                    let stiff = 8.0 + 28.0 * pin * pin;
                    let spring = (targets[p] - self.particles[p].pos) * stiff;
                    let gust = Vec3::new(
                        sin(time * 2.2 + (p as f32) * 0.7) * (0.12 + wind_len.min(10.0) * 0.05),
                        0.0,
                        sin(time * 1.7 + (p as f32) * 0.5) * (0.10 + wind_len.min(10.0) * 0.05),
                    );
                    let acc = Vec3::new(0.0, -5.5, 0.0) + wind_f + gust + spring;
                    let mut v = (self.particles[p].vel + acc * h) * damp;
                    let vl = v.length();
                    if vl > 2.2 {
                        v = v * (2.2 / vl);
                    }
                    self.particles[p].vel = v;
                    self.particles[p].pos = self.particles[p].pos + v * h;
                }

                // 3 XPBD constraint projection passes
                for _pass in 0..3 {
                    for e in 0..self.edges.len() {
                        let edge = self.edges[e];
                        let pa = self.particles[edge.a].pos;
                        let pb = self.particles[edge.b].pos;
                        let d = pb - pa;
                        let l = d.length();
                        if l < 1.0e-5 {
                            continue;
                        }
                        let wa = 1.0 - self.particles[edge.a].pin;
                        let wb = 1.0 - self.particles[edge.b].pin;
                        let wsum = wa + wb;
                        if wsum < 1.0e-5 {
                            continue;
                        }
                        let diff = ((l - edge.rest) / l) * 0.55;
                        let corr = d * (diff / wsum);
                        self.particles[edge.a].pos = pa + corr * wa;
                        self.particles[edge.b].pos = pb - corr * wb;
                    }
                    for p in 0..np {
                        let pin = self.particles[p].pin;
                        if pin >= 0.99 {
                            self.particles[p].pos = targets[p];
                            continue;
                        }
                        let mut pos = self.particles[p].pos;
                        pos = ClothSim::push_capsule(pos, hip_l, knee_l, thigh_r);
                        pos = ClothSim::push_capsule(pos, hip_r, knee_r, thigh_r);
                        pos = ClothSim::push_sphere(pos, anchor_w, pelvis_r);
                        let drift = pos - targets[p];
                        let d2 = drift.length_sq();
                        if d2 > max_drift2 {
                            pos = targets[p] + drift * (max_drift / d2.sqrt());
                        }
                        self.particles[p].pos = pos;
                    }
                }

                let inv_h = 1.0 / h;
                for p in 0..np {
                    if self.particles[p].pin >= 0.99 {
                        continue;
                    }
                    let mut dv = (self.particles[p].pos - old_pos[p]) * inv_h * 0.9;
                    let vl = dv.length();
                    if vl > 2.2 {
                        dv = dv * (2.2 / vl);
                    }
                    self.particles[p].vel = dv;
                }
            }
        }

        // Export model-space displaced positions
        for i in 0..self.vert_map.len() {
            let (vid, pid) = self.vert_map[i];
            let m_pos = self.to_model(self.particles[pid].pos, world_x, world_y, world_z, model_q, met_scale);
            self.overrides[i] = (vid, m_pos);
        }
    }
}
