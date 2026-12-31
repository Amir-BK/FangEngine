// hair - extended procedural bones (22..35) on top of rigdata's 22 body bones: dynamic Verlet/PBD spring-bone hair chains,
// boonie brim / crest flex, hoodie drawstring & hood swing, eyelid blink, and subtle brow micro-expressions.
// Drawing only: nothing here is read by simulation rules or multiplayer (walker.rs).
//
// Model space: +Y up, +Z forward, +X the figure's left, metres scaled by `k` (hips-to-head / 60.3).
// Every extra bone (22..35) has identity rotation in bind pose, so its local axes match model space.

use fang::anim::Skeleton;
use fang::math::{cos, sin, Mat4, Quat, Vec3};

use crate::rigdata;

pub const BASE_BONES: usize = rigdata::BONES; // 22
pub const TOTAL_BONES: usize = 35;

pub const SPINE1: usize = 2;
pub const SPINE2: usize = 3;
pub const NECK: usize = 4;
pub const HEAD: usize = 5;
pub const ARM_L: usize = 7;
pub const ARM_R: usize = 11;

pub const BONE_HAIR_BACK_0: usize = 22;
pub const BONE_HAIR_BACK_1: usize = 23;
pub const BONE_HAIR_BACK_2: usize = 24;
pub const BONE_HAIR_LEFT_0: usize = 25;
pub const BONE_HAIR_LEFT_1: usize = 26;
pub const BONE_HAIR_RIGHT_0: usize = 27;
pub const BONE_HAIR_RIGHT_1: usize = 28;
pub const BONE_HAIR_FRONT_L: usize = 29;
pub const BONE_HAIR_FRONT_R: usize = 30;
pub const BONE_EYELID: usize = 31;
pub const BONE_BROW: usize = 32;
pub const BONE_BRIM_SWING: usize = 33;
pub const BONE_BACK_SWING: usize = 34;

const EXTRA_COUNT: usize = TOTAL_BONES - BASE_BONES; // 13
const HIPS_TO_HEAD: f32 = 60.3;

// Extra bone definitions: (parent, cm offset from parent's bind world position).
const EXTRA_PARENTS: [usize; EXTRA_COUNT] = [
    HEAD,            // 22 HairBack0
    BONE_HAIR_BACK_0,// 23 HairBack1
    BONE_HAIR_BACK_1,// 24 HairBack2
    HEAD,            // 25 HairLeft0
    BONE_HAIR_LEFT_0,// 26 HairLeft1
    HEAD,            // 27 HairRight0
    BONE_HAIR_RIGHT_0,// 28 HairRight1
    HEAD,            // 29 HairFrontL
    HEAD,            // 30 HairFrontR
    HEAD,            // 31 Eyelid
    HEAD,            // 32 Brow
    HEAD,            // 33 BrimSwing
    SPINE2,          // 34 BackSwing
];

const EXTRA_CM: [[f32; 3]; EXTRA_COUNT] = [
    [0.0, 9.5, -10.0],  // 22 HairBack0 (relative to Head)
    [0.0, -9.5, -1.5],  // 23 HairBack1 (relative to HairBack0)
    [0.0, -9.5, -1.2],  // 24 HairBack2 (relative to HairBack1)
    [8.6, 9.5, -2.5],   // 25 HairLeft0 (relative to Head)
    [1.2, -10.0, -0.8], // 26 HairLeft1 (relative to HairLeft0)
    [-8.6, 9.5, -2.5],  // 27 HairRight0 (relative to Head)
    [-1.2, -10.0, -0.8],// 28 HairRight1 (relative to HairRight0)
    [6.0, 13.5, 6.2],   // 29 HairFrontL (relative to Head)
    [-6.0, 13.5, 6.2],  // 30 HairFrontR (relative to Head)
    [0.0, 11.45, 8.8],  // 31 Eyelid (relative to Head)
    [0.0, 12.8, 9.6],   // 32 Brow (relative to Head)
    [0.0, 16.2, 0.0],   // 33 BrimSwing (relative to Head)
    [0.0, 8.0, 6.0],    // 34 BackSwing (relative to Spine2)
];

// Simulated spring-bone chains: 7 chains, 11 segments total.
const CHAINS: usize = 7;
const NODES: usize = 11;

struct ChainDef {
    parent: usize, // animated body bone that anchors the chain root
    start: usize,  // first node index in flat [NODES] array
    len: usize,    // number of segments
    bones: [usize; 3],
    // Local offset of root anchor relative to parent bind (cm)
    anchor_cm: [f32; 3],
    // Segment length (cm) and default rest direction (unit) in parent's bind space (model space)
    seg_cm: [f32; 3],
    dir_x: [f32; 3],
    dir_y: [f32; 3],
    dir_z: [f32; 3],
    stiff: f32,     // pull toward animated rest position
    drag: f32,      // velocity damping (higher = calmer)
    wind_mul: f32,  // wind sensitivity
    inertia: f32,   // share of anchor motion left as lag (0 = rigidly follows, 1 = full world lag)
    max_speed: f32, // max node velocity (m/s)
    max_cos: f32,   // symmetric cone limit cosine (used by BrimSwing)
}

const CHAIN_DEFS: [ChainDef; CHAINS] = [
    // 0: Back hair / ponytail (22 -> 23 -> 24)
    ChainDef {
        parent: HEAD,
        start: 0,
        len: 3,
        bones: [BONE_HAIR_BACK_0, BONE_HAIR_BACK_1, BONE_HAIR_BACK_2],
        anchor_cm: [0.0, 9.5, -10.0],
        seg_cm: [9.6, 9.6, 8.2],
        dir_x: [0.0, 0.0, 0.0],
        dir_y: [-0.988, -0.992, -0.988],
        dir_z: [-0.156, -0.125, -0.155],
        stiff: 46.0,
        drag: 9.8,
        wind_mul: 0.36,
        inertia: 0.22,
        max_speed: 1.25,
        max_cos: 0.65,
    },
    // 1: Left drape (25 -> 26)
    ChainDef {
        parent: HEAD,
        start: 3,
        len: 2,
        bones: [BONE_HAIR_LEFT_0, BONE_HAIR_LEFT_1, 0],
        anchor_cm: [8.6, 9.5, -2.5],
        seg_cm: [10.1, 9.5, 0.0],
        dir_x: [0.119, 0.08, 0.0],
        dir_y: [-0.990, -0.993, 0.0],
        dir_z: [-0.079, -0.08, 0.0],
        stiff: 54.0,
        drag: 10.6,
        wind_mul: 0.30,
        inertia: 0.20,
        max_speed: 1.15,
        max_cos: 0.72,
    },
    // 2: Right drape (27 -> 28)
    ChainDef {
        parent: HEAD,
        start: 5,
        len: 2,
        bones: [BONE_HAIR_RIGHT_0, BONE_HAIR_RIGHT_1, 0],
        anchor_cm: [-8.6, 9.5, -2.5],
        seg_cm: [10.1, 9.5, 0.0],
        dir_x: [-0.119, -0.08, 0.0],
        dir_y: [-0.990, -0.993, 0.0],
        dir_z: [-0.079, -0.08, 0.0],
        stiff: 54.0,
        drag: 10.6,
        wind_mul: 0.30,
        inertia: 0.20,
        max_speed: 1.15,
        max_cos: 0.72,
    },
    // 3: Front-left framing lock (29)
    ChainDef {
        parent: HEAD,
        start: 7,
        len: 1,
        bones: [BONE_HAIR_FRONT_L, 0, 0],
        anchor_cm: [6.0, 13.5, 6.2],
        seg_cm: [10.0, 0.0, 0.0],
        dir_x: [0.12, 0.0, 0.0],
        dir_y: [-0.990, 0.0, 0.0],
        dir_z: [0.08, 0.0, 0.0],
        stiff: 68.0,
        drag: 11.5,
        wind_mul: 0.24,
        inertia: 0.15,
        max_speed: 0.90,
        max_cos: 0.80,
    },
    // 4: Front-right framing lock (30)
    ChainDef {
        parent: HEAD,
        start: 8,
        len: 1,
        bones: [BONE_HAIR_FRONT_R, 0, 0],
        anchor_cm: [-6.0, 13.5, 6.2],
        seg_cm: [10.0, 0.0, 0.0],
        dir_x: [-0.12, 0.0, 0.0],
        dir_y: [-0.990, 0.0, 0.0],
        dir_z: [0.08, 0.0, 0.0],
        stiff: 68.0,
        drag: 11.5,
        wind_mul: 0.24,
        inertia: 0.15,
        max_speed: 0.90,
        max_cos: 0.80,
    },
    // 5: BrimSwing (33 - boonie brim / crest tip wind flex)
    ChainDef {
        parent: HEAD,
        start: 9,
        len: 1,
        bones: [BONE_BRIM_SWING, 0, 0],
        anchor_cm: [0.0, 16.2, 0.0],
        seg_cm: [12.0, 0.0, 0.0],
        dir_x: [0.0, 0.0, 0.0],
        dir_y: [1.0, 0.0, 0.0],
        dir_z: [0.0, 0.0, 0.0],
        stiff: 75.0,
        drag: 11.0,
        wind_mul: 0.30,
        inertia: 0.18,
        max_speed: 1.0,
        max_cos: 0.88,
    },
    // 6: BackSwing (34 - hoodie drawstrings / hood flap / pack bounce)
    ChainDef {
        parent: SPINE2,
        start: 10,
        len: 1,
        bones: [BONE_BACK_SWING, 0, 0],
        anchor_cm: [0.0, 8.0, 6.0],
        seg_cm: [15.0, 0.0, 0.0],
        dir_x: [0.0, 0.0, 0.0],
        dir_y: [-1.0, 0.0, 0.0],
        dir_z: [0.0, 0.0, 0.0],
        stiff: 52.0,
        drag: 9.8,
        wind_mul: 0.30,
        inertia: 0.25,
        max_speed: 1.2,
        max_cos: 0.78,
    },
];

// Asymmetric clamp in parent bone local space so hair never clips into head, neck, face, back, or chest.
fn clamp_local_dir(c: usize, ponytail: bool, buffet: f32, rd_b: Vec3, ld: Vec3, max_cos: f32) -> Vec3 {
    let mut v = ld;
    if c == 0 {
        if ponytail {
            v.z = v.z.min(rd_b.z + 0.10).max(-0.92);
            v.x = v.x.max(-0.55).min(0.55);
            v.y = v.y.min(-0.15 + buffet * 0.95);
        } else {
            v.z = v.z.min(rd_b.z + 0.02).max(-0.72);
            v.x = v.x.max(-0.34).min(0.34);
            v.y = v.y.min(-0.55 + buffet * 0.85);
        }
    } else if c == 1 {
        v.x = v.x.max(rd_b.x - 0.01).min(rd_b.x + 0.32);
        v.z = v.z.min(rd_b.z + 0.04).max(rd_b.z - 0.40);
        v.y = v.y.min(-0.62 + buffet * 0.75);
    } else if c == 2 {
        v.x = v.x.min(rd_b.x + 0.01).max(rd_b.x - 0.32);
        v.z = v.z.min(rd_b.z + 0.04).max(rd_b.z - 0.40);
        v.y = v.y.min(-0.62 + buffet * 0.75);
    } else if c == 3 {
        v.x = v.x.max(rd_b.x - 0.01).min(rd_b.x + 0.20);
        v.z = v.z.max(rd_b.z - 0.04).min(rd_b.z + 0.20);
    } else if c == 4 {
        v.x = v.x.min(rd_b.x + 0.01).max(rd_b.x - 0.20);
        v.z = v.z.max(rd_b.z - 0.04).min(rd_b.z + 0.20);
    } else if c == 5 {
        let dot = v.dot(rd_b);
        if dot < max_cos {
            let tangent = v - rd_b * dot;
            let tl = tangent.length();
            let sin_max = (1.0 - max_cos * max_cos).max(0.0).sqrt();
            v = if tl > 1.0e-5 {
                rd_b * max_cos + tangent * (sin_max / tl)
            } else {
                rd_b
            };
        }
    } else {
        // Chain 6: BackSwing (hoodie drawstrings on front chest)
        v.z = v.z.max(-0.02).min(0.45);
        v.x = v.x.max(-0.35).min(0.35);
    }
    if v.length_sq() > 1.0e-8 { v.normalized() } else { rd_b }
}

fn rest_dir_of(c: usize, s: usize, ponytail: bool) -> Vec3 {
    if c == 0 && ponytail {
        if s == 0 {
            Vec3::new(0.0, -0.78, -0.62).normalized()
        } else if s == 1 {
            Vec3::new(0.0, -0.92, -0.39).normalized()
        } else {
            Vec3::new(0.0, -0.97, -0.24).normalized()
        }
    } else {
        let def = &CHAIN_DEFS[c];
        Vec3::new(def.dir_x[s], def.dir_y[s], def.dir_z[s]).normalized()
    }
}

// Scale factor (model metres per cm) matching body.rs / people.rs / planar.rs.
pub fn centimetre(skel: &Skeleton) -> f32 {
    let hips = Vec3::new(skel.bind_world[0].m[12], skel.bind_world[0].m[13], skel.bind_world[0].m[14]);
    let head = Vec3::new(skel.bind_world[HEAD].m[12], skel.bind_world[HEAD].m[13], skel.bind_world[HEAD].m[14]);
    (head - hips).length() / HIPS_TO_HEAD
}

fn mat_to_quat(m: &Mat4) -> Quat {
    let x = Vec3::new(m.m[0], m.m[1], m.m[2]).normalized();
    let y = Vec3::new(m.m[4], m.m[5], m.m[6]).normalized();
    let z = Vec3::new(m.m[8], m.m[9], m.m[10]).normalized();
    let trace = x.x + y.y + z.z;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat::new((y.z - z.y) / s, (z.x - x.z) / s, (x.y - y.x) / s, 0.25 * s)
    } else if x.x > y.y && x.x > z.z {
        let s = (1.0 + x.x - y.y - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new(0.25 * s, (y.x + x.y) / s, (z.x + x.z) / s, (y.z - z.y) / s)
    } else if y.y > z.z {
        let s = (1.0 + y.y - x.x - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new((y.x + x.y) / s, 0.25 * s, (z.y + y.z) / s, (z.x - x.z) / s)
    } else {
        let s = (1.0 + z.z - x.x - y.y).max(1.0e-9).sqrt() * 2.0;
        Quat::new((z.x + x.z) / s, (z.y + y.z) / s, 0.25 * s, (x.y - y.x) / s)
    };
    q.normalized()
}

fn mat_pos(m: &Mat4) -> Vec3 {
    Vec3::new(m.m[12], m.m[13], m.m[14])
}

// Shortest-arc rotation taking unit vector a to unit vector b.
fn swing(a: Vec3, b: Vec3) -> Quat {
    let u = a.normalized();
    let v = b.normalized();
    if u.length_sq() < 0.5 || v.length_sq() < 0.5 {
        return Quat::IDENTITY;
    }
    let d = u.dot(v);
    if d < -0.999 {
        let side = u.cross(Vec3::new(1.0, 0.0, 0.0));
        let side = if side.length_sq() < 0.01 { u.cross(Vec3::new(0.0, 0.0, 1.0)) } else { side };
        return Quat::from_axis_angle(side.normalized(), 3.14159265);
    }
    let c = u.cross(v);
    Quat::new(c.x, c.y, c.z, 1.0 + d).normalized()
}

// Extends rigdata's 22-bone skeleton with procedural hair, blink, brow, brim, and back-swing bones (22..35).
pub fn skeleton() -> Skeleton {
    let base = Skeleton::new(&rigdata::PARENTS, &rigdata::REST_POS, &rigdata::REST_ROT);
    let k = centimetre(&base);
    let mut parents: Vec<i32> = Vec::new();
    let mut rest_pos: Vec<f32> = Vec::new();
    let mut rest_rot: Vec<f32> = Vec::new();
    for i in 0..BASE_BONES {
        parents.push(rigdata::PARENTS[i]);
        rest_pos.push(rigdata::REST_POS[i * 3]);
        rest_pos.push(rigdata::REST_POS[i * 3 + 1]);
        rest_pos.push(rigdata::REST_POS[i * 3 + 2]);
        rest_rot.push(rigdata::REST_ROT[i * 4]);
        rest_rot.push(rigdata::REST_ROT[i * 4 + 1]);
        rest_rot.push(rigdata::REST_ROT[i * 4 + 2]);
        rest_rot.push(rigdata::REST_ROT[i * 4 + 3]);
    }
    // Desired bind-world position for each extra bone (all extra bones have identity bind-world rotation).
    let mut world_p: [Vec3; TOTAL_BONES] = [Vec3::ZERO; TOTAL_BONES];
    for i in 0..BASE_BONES {
        world_p[i] = mat_pos(&base.bind_world[i]);
    }
    for e in 0..EXTRA_COUNT {
        let i = BASE_BONES + e;
        let p = EXTRA_PARENTS[e];
        let off = EXTRA_CM[e];
        let wp = world_p[p] + Vec3::new(off[0] * k, off[1] * k, off[2] * k);
        world_p[i] = wp;
        let (local_t, local_q) = if p >= BASE_BONES {
            (wp - world_p[p], Quat::IDENTITY)
        } else {
            let inv_p = base.bind_world[p].inverse_rigid();
            (inv_p.transform_point(wp), mat_to_quat(&base.bind_world[p]).conjugate())
        };
        parents.push(p as i32);
        rest_pos.push(local_t.x);
        rest_pos.push(local_t.y);
        rest_pos.push(local_t.z);
        rest_rot.push(local_q.x);
        rest_rot.push(local_q.y);
        rest_rot.push(local_q.z);
        rest_rot.push(local_q.w);
    }
    Skeleton::new(&parents, &rest_pos, &rest_rot)
}

#[derive(Clone, Copy)]
pub struct HairInput {
    pub shut: f32, // the lids at least this far down (a smile)
    pub dt: f32,
    pub world_x: f64,
    pub world_y: f64,
    pub world_z: f64,
    pub model_q: Quat,
    pub scale: f32,       // renderer units per model metre (units_per_metre * 0.01)
    pub wind: Vec3,       // world wind (x east, y up, z south) in m/s
    pub buffet: f32,      // skydiving upward turbulence 0..1
    pub swimming: bool,
    pub has_pack: bool,
    pub ponytail: bool,
    pub dead: bool,
    pub aiming: bool,
    pub hurt: f32,        // 0..1 recent hurt/low-HP tension
    pub exert: f32,       // 0..1 breathing exertion
    pub time: f32,
    pub look_yaw: f32,
}

impl HairInput {
    pub fn still() -> HairInput {
        HairInput {
            shut: 0.0,
            dt: 0.0,
            world_x: 0.0,
            world_y: 0.0,
            world_z: 0.0,
            model_q: Quat::IDENTITY,
            scale: 0.006,
            wind: Vec3::ZERO,
            buffet: 0.0,
            swimming: false,
            has_pack: false,
            ponytail: false,
            dead: false,
            aiming: false,
            hurt: 0.0,
            exert: 0.0,
            time: 0.0,
            look_yaw: 0.0,
        }
    }
}

pub struct HairSim {
    ready: bool,
    ox: f64, // reference world origin (game units) so node positions stay near zero
    oy: f64,
    oz: f64,
    last_x: f64,
    last_y: f64,
    last_z: f64,
    pos: [Vec3; NODES],  // tip positions relative to (ox, oy, oz), in model-scale metres (1 unit = 1m)
    vel: [Vec3; NODES],  // explicit node velocities (m/s)
    last_anchors: [Vec3; CHAINS],
    blink_timer: f32,
    blink_phase: f32,    // < 0: open; >= 0: seconds into current blink
    blink_count: u32,
    blink_double: bool,
    blink_val: f32,      // 0 open .. 1 closed
    brow_val: f32,       // -1 furrowed .. +1 raised
}

impl HairSim {
    pub fn new(seed: u32) -> HairSim {
        let h = seed.wrapping_mul(0x9e3779b1).wrapping_add(0x7f4a7c15);
        let init_wait = 1.6 + (((h >> 8) & 255) as f32 / 255.0) * 3.0;
        HairSim {
            ready: false,
            ox: 0.0,
            oy: 0.0,
            oz: 0.0,
            last_x: 0.0,
            last_y: 0.0,
            last_z: 0.0,
            pos: [Vec3::ZERO; NODES],
            vel: [Vec3::ZERO; NODES],
            last_anchors: [Vec3::ZERO; CHAINS],
            blink_timer: init_wait,
            blink_phase: -1.0,
            blink_count: seed,
            blink_double: false,
            blink_val: 0.0,
            brow_val: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.ready = false;
    }

    fn next_rand(&mut self) -> f32 {
        self.blink_count = self.blink_count.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.blink_count >> 8) & 0xffff) as f32 / 65535.0
    }

    fn step_face(&mut self, inp: &HairInput) {
        let dt = inp.dt.max(0.0).min(0.1);
        if inp.dead {
            self.blink_val += (1.0 - self.blink_val) * (dt * 6.0).min(1.0);
            self.brow_val += (0.0 - self.brow_val) * (dt * 6.0).min(1.0);
            return;
        }
        let mut target_blink = 0.0f32;
        if self.blink_phase >= 0.0 {
            self.blink_phase += dt;
            // 60ms close, 30ms hold, 100ms open
            if self.blink_phase < 0.06 {
                target_blink = self.blink_phase / 0.06;
            } else if self.blink_phase < 0.09 {
                target_blink = 1.0;
            } else if self.blink_phase < 0.19 {
                target_blink = 1.0 - (self.blink_phase - 0.09) / 0.10;
            } else {
                self.blink_phase = -1.0;
                if self.blink_double {
                    self.blink_double = false;
                    self.blink_timer = 0.14;
                } else {
                    let r = self.next_rand();
                    self.blink_timer = 3.0 + r * 2.5;
                    self.blink_double = self.next_rand() < 0.16;
                }
            }
        } else {
            self.blink_timer -= dt;
            if self.blink_timer <= 0.0 {
                self.blink_phase = 0.0;
            }
        }
        // Squint slightly on hurt or heavy aiming focus
        let squint = (inp.hurt * 0.65).max(if inp.aiming { 0.16 } else { 0.0 });
        let goal = target_blink.max(squint).min(1.0);
        if dt > 0.0 {
            self.blink_val += (goal - self.blink_val) * (dt * 28.0).min(1.0);
        }
        let brow_goal = if inp.hurt > 0.15 {
            -0.85 * inp.hurt.min(1.0)
        } else if inp.aiming {
            -0.55
        } else if inp.look_yaw.abs() > 0.35 {
            0.25
        } else {
            0.05 * sin(inp.time * 0.9)
        };
        if dt > 0.0 {
            self.brow_val += (brow_goal - self.brow_val) * (dt * 10.0).min(1.0);
        }
    }

    // Converts a world-space point (relative to ox, oy, oz, in model metres) from a character-model point.
    fn to_world(&self, model_p: Vec3, inp: &HairInput, met_scale: f32) -> Vec3 {
        let base = Vec3::new(
            ((inp.world_x - self.ox) * 0.01) as f32 / met_scale,
            ((inp.world_z - self.oz) * 0.01) as f32 / met_scale,
            ((inp.world_y - self.oy) * 0.01) as f32 / met_scale,
        );
        base + inp.model_q.rotate(model_p)
    }

    // And back from relative world metres to model metres.
    fn to_model(&self, world_p: Vec3, inp: &HairInput, met_scale: f32) -> Vec3 {
        let base = Vec3::new(
            ((inp.world_x - self.ox) * 0.01) as f32 / met_scale,
            ((inp.world_z - self.oz) * 0.01) as f32 / met_scale,
            ((inp.world_y - self.oy) * 0.01) as f32 / met_scale,
        );
        inp.model_q.conjugate().rotate(world_p - base)
    }

    // Steps secondary motion and overwrites mats[22..35]. `mats` must already hold posed bones 0..22 (and len >= 35).
    pub fn step_and_apply(&mut self, skel: &Skeleton, mats: &mut [Mat4], inp: &HairInput) {
        if mats.len() < TOTAL_BONES || skel.len() < TOTAL_BONES {
            return;
        }
        let k = centimetre(skel);
        let met_scale = inp.scale.max(0.0005); // renderer units per model metre
        let jumped = !self.ready
            || (inp.world_x - self.last_x).abs() > 250.0
            || (inp.world_y - self.last_y).abs() > 250.0
            || (inp.world_z - self.last_z).abs() > 250.0;

        if jumped {
            self.ox = inp.world_x;
            self.oy = inp.world_y;
            self.oz = inp.world_z;
        } else if (inp.world_x - self.ox).abs() > 4000.0 || (inp.world_y - self.oy).abs() > 4000.0 {
            // Re-center origin smoothly without disturbing velocities
            let dx = ((inp.world_x - self.ox) * 0.01) as f32 / met_scale;
            let dy = ((inp.world_z - self.oz) * 0.01) as f32 / met_scale;
            let dz = ((inp.world_y - self.oy) * 0.01) as f32 / met_scale;
            let shift = Vec3::new(dx, dy, dz);
            for i in 0..NODES {
                self.pos[i] = self.pos[i] - shift;
            }
            for c in 0..CHAINS {
                self.last_anchors[c] = self.last_anchors[c] - shift;
            }
            self.ox = inp.world_x;
            self.oy = inp.world_y;
            self.oz = inp.world_z;
        }
        self.last_x = inp.world_x;
        self.last_y = inp.world_y;
        self.last_z = inp.world_z;

        // Precompute parent rotations relative to bind pose (in model space)
        let mut parent_q: [Quat; BASE_BONES] = [Quat::IDENTITY; BASE_BONES];
        let mut parent_bind_q: [Quat; BASE_BONES] = [Quat::IDENTITY; BASE_BONES];
        for b in [SPINE2, HEAD] {
            parent_q[b] = mat_to_quat(&mats[b]);
            parent_bind_q[b] = mat_to_quat(&skel.bind_world[b]);
        }

        // Rest anchors and directions in world metres
        let mut anchors: [Vec3; CHAINS] = [Vec3::ZERO; CHAINS];
        let mut parent_delta_q: [Quat; CHAINS] = [Quat::IDENTITY; CHAINS];
        let mut parent_world_q: [Quat; CHAINS] = [Quat::IDENTITY; CHAINS];
        let mut rest_nodes: [Vec3; NODES] = [Vec3::ZERO; NODES];
        let mut seg_lens: [f32; NODES] = [0.1; NODES];
        let mut rest_dirs_bind: [Vec3; NODES] = [Vec3::new(0.0, -1.0, 0.0); NODES];

        for c in 0..CHAINS {
            let def = &CHAIN_DEFS[c];
            let p_inv = skel.bind_world[def.parent].inverse_rigid();
            let wp_bind = mat_pos(&skel.bind_world[def.parent]) + Vec3::new(def.anchor_cm[0] * k, def.anchor_cm[1] * k, def.anchor_cm[2] * k);
            let local_anchor = p_inv.transform_point(wp_bind);
            let model_anchor = mats[def.parent].transform_point(local_anchor);
            let world_anchor = self.to_world(model_anchor, inp, met_scale);
            anchors[c] = world_anchor;

            // Delta rotation of parent bone from bind pose, transformed into world space
            let delta_model = parent_q[def.parent].mul(parent_bind_q[def.parent].conjugate());
            let pw_q = inp.model_q.mul(delta_model).normalized();
            parent_delta_q[c] = delta_model;
            parent_world_q[c] = pw_q;
            let mut cur_w = world_anchor;
            for s in 0..def.len {
                let idx = def.start + s;
                let d_model = rest_dir_of(c, s, inp.ponytail);
                let w_dir = pw_q.rotate(d_model).normalized();
                let sl = def.seg_cm[s] * k;
                seg_lens[idx] = sl;
                rest_dirs_bind[idx] = d_model;
                cur_w = cur_w + w_dir * sl;
                rest_nodes[idx] = cur_w;
            }
        }

        if jumped {
            for i in 0..NODES {
                self.pos[i] = rest_nodes[i];
                self.vel[i] = Vec3::ZERO;
            }
            for c in 0..CHAINS {
                self.last_anchors[c] = anchors[c];
            }
            self.ready = true;
        } else {
            // Inherit most of each chain anchor's displacement immediately so sudden starts/stops/turns don't whip hair through the body
            for c in 0..CHAINS {
                let def = &CHAIN_DEFS[c];
                let inertia = if c == 0 && inp.ponytail { 0.36 } else { def.inertia };
                let carry = (anchors[c] - self.last_anchors[c]) * (1.0 - inertia);
                for s in 0..def.len {
                    let idx = def.start + s;
                    self.pos[idx] = self.pos[idx] + carry;
                }
                self.last_anchors[c] = anchors[c];
            }
        }

        // Non-overlapping torso and backpack collision spheres (for chain 0 back hair only)
        let back_local = skel.bind_world[SPINE2].inverse_rigid().transform_point(mat_pos(&skel.bind_world[SPINE2]) + Vec3::new(0.0, 6.0 * k, -3.5 * k));
        let back_c = self.to_world(mats[SPINE2].transform_point(back_local), inp, met_scale);
        let back_r = 9.8 * k;

        let pack_bind = mat_pos(&skel.bind_world[SPINE2]) + Vec3::new(0.0, 2.0 * k, -21.0 * k);
        let pack_local = skel.bind_world[SPINE1].inverse_rigid().transform_point(pack_bind);
        let pack_c = self.to_world(mats[SPINE1].transform_point(pack_local), inp, met_scale);
        let pack_r = 12.5 * k;

        // Capped wind vector for calm, predictable motion even in gales
        let wind_len = inp.wind.length();
        let wind_cap = if wind_len > 10.0 { inp.wind * (10.0 / wind_len) } else { inp.wind };
        let wind_mag = wind_len.min(10.0);

        // Fixed substeps with semi-implicit Euler + unconditionally stable damping
        let total_dt = inp.dt.max(0.0).min(0.05);
        if total_dt > 0.0 && !jumped {
            let steps = if total_dt > 0.024 {
                4usize
            } else if total_dt > 0.016 {
                3usize
            } else if total_dt > 0.008 {
                2usize
            } else {
                1usize
            };
            let h = total_dt / (steps as f32);

            for _step in 0..steps {
                for c in 0..CHAINS {
                    let def = &CHAIN_DEFS[c];
                    let is_pony = c == 0 && inp.ponytail;
                    let stiff = if is_pony { 28.0 } else { def.stiff };
                    let drag = if inp.swimming {
                        13.0
                    } else if is_pony {
                        7.2
                    } else {
                        def.drag
                    };
                    let wind_mul = if is_pony { 0.52 } else { def.wind_mul };
                    let max_spd = (if is_pony { 2.1 } else { def.max_speed }) + inp.buffet * 3.0;
                    let damp = 1.0 / (1.0 + drag * h);
                    let grav_y = if c == 5 {
                        0.0
                    } else if inp.swimming {
                        -0.8
                    } else {
                        -2.4
                    };
                    let turb_phase = inp.time * 2.4 + (c as f32) * 1.9;
                    let buffet_up = inp.buffet * 14.0;
                    let wind_force = wind_cap * (wind_mul * 0.45);
                    let sway_amp = (0.04 + wind_mag * 0.08 + inp.buffet * 5.0) * wind_mul;

                    let pw_q = parent_world_q[c];
                    let pw_inv = pw_q.conjugate();
                    let mut old_p: [Vec3; 3] = [Vec3::ZERO; 3];
                    let mut raw_p: [Vec3; 3] = [Vec3::ZERO; 3];

                    for s in 0..def.len {
                        let idx = def.start + s;
                        let p = self.pos[idx];
                        old_p[s] = p;
                        // Slightly stiffer at the root, looser at the tip
                        let s_scale = if s == 0 { 1.55 } else if s == 1 { 1.0 } else { 0.7 };
                        let spring = (rest_nodes[idx] - p) * (stiff * s_scale);
                        let gust = Vec3::new(
                            sin(turb_phase + (s as f32) * 0.9) * sway_amp,
                            if c == 5 { sin(turb_phase * 1.2) * sway_amp * 0.35 } else { buffet_up + cos(turb_phase * 1.1) * sway_amp * 0.2 },
                            cos(turb_phase * 0.8 + (s as f32) * 0.8) * sway_amp,
                        );
                        let acc = Vec3::new(0.0, grav_y, 0.0) + wind_force + gust + spring;
                        let mut v = (self.vel[idx] + acc * h) * damp;
                        let vl = v.length();
                        if vl > max_spd {
                            v = v * (max_spd / vl);
                        }
                        self.vel[idx] = v;
                        let np = p + v * h;
                        raw_p[s] = np;
                        self.pos[idx] = np;
                    }

                    // PBD constraints: segment length, asymmetric local-space direction clamp, and torso/pack collision
                    for _pass in 0..2 {
                        let mut root = anchors[c];
                        for s in 0..def.len {
                            let idx = def.start + s;
                            let sl = seg_lens[idx];
                            let d = self.pos[idx] - root;
                            let dist = d.length();
                            let w_dir = if dist > 1.0e-5 { d * (1.0 / dist) } else { pw_q.rotate(rest_dirs_bind[idx]) };
                            let ld = pw_inv.rotate(w_dir);
                            let clamped_ld = clamp_local_dir(c, inp.ponytail, inp.buffet, rest_dirs_bind[idx], ld, def.max_cos);
                            let dir = pw_q.rotate(clamped_ld);
                            let mut np = root + dir * sl;

                            if c == 0 {
                                // Push outside upper back sphere
                                let db = np - back_c;
                                let lb = db.length();
                                if lb < back_r && lb > 1.0e-5 {
                                    np = back_c + db * (back_r / lb);
                                }
                                // Push outside backpack when worn
                                if inp.has_pack {
                                    let dp = np - pack_c;
                                    let lp = dp.length();
                                    if lp < pack_r && lp > 1.0e-5 {
                                        np = pack_c + dp * (pack_r / lp);
                                    }
                                }
                                // Re-enforce segment length after collision push
                                let d2 = np - root;
                                let l2 = d2.length();
                                if l2 > 1.0e-5 {
                                    np = root + d2 * (sl / l2);
                                }
                            }

                            self.pos[idx] = np;
                            root = np;
                        }
                    }

                    // Sync velocity with actual constrained displacement (damped when clamped so it never bounces)
                    let inv_h = 1.0 / h;
                    for s in 0..def.len {
                        let idx = def.start + s;
                        let mut dv = (self.pos[idx] - old_p[s]) * inv_h;
                        if (self.pos[idx] - raw_p[s]).length_sq() > 1.0e-8 {
                            dv = dv * 0.85;
                        }
                        let vl = dv.length();
                        if vl > max_spd {
                            dv = dv * (max_spd / vl);
                        }
                        self.vel[idx] = dv;
                    }
                }
            }
        }

        // Write solved directions back into model-space bone matrices mats[22..31], [33], [34], preserving parent twist/yaw.
        for c in 0..CHAINS {
            let def = &CHAIN_DEFS[c];
            let base_q = parent_delta_q[c];
            let mut cur_model = self.to_model(anchors[c], inp, met_scale);
            for s in 0..def.len {
                let idx = def.start + s;
                let bone = def.bones[s];
                let solved_model = self.to_model(self.pos[idx], inp, met_scale);
                let base_dir = base_q.rotate(rest_dirs_bind[idx]).normalized();
                let solved_dir_model = (solved_model - cur_model).normalized();
                let q = swing(base_dir, solved_dir_model).mul(base_q).normalized();
                mats[bone] = Mat4::trs(cur_model, q, 1.0);
                cur_model = solved_model;
            }
        }

        // Facial micro-animation: eyelid blink (31) and brow expression (32)
        self.step_face(inp);
        let head_inv = skel.bind_world[HEAD].inverse_rigid();
        let eyelid_bind_pos = mat_pos(&skel.bind_world[BONE_EYELID]);
        let eyelid_local_t = head_inv.transform_point(eyelid_bind_pos);
        let eyelid_model_p = mats[HEAD].transform_point(eyelid_local_t);
        let head_delta_q = parent_q[HEAD].mul(parent_bind_q[HEAD].conjugate());
        // Drop upper eyelid shutter downward and slightly forward across the eyeball curve
        let shut = self.blink_val.max(inp.shut);
        let drop_cm = 1.38 * shut;
        let out_cm = 0.28 * sin(shut * 3.14159265);
        let eye_off = head_delta_q.rotate(Vec3::new(0.0, -drop_cm * k, out_cm * k));
        let eye_tilt = head_delta_q.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.14 * shut));
        mats[BONE_EYELID] = Mat4::trs(eyelid_model_p + eye_off, eye_tilt, 1.0);

        let brow_bind_pos = mat_pos(&skel.bind_world[BONE_BROW]);
        let brow_local_t = head_inv.transform_point(brow_bind_pos);
        let brow_model_p = mats[HEAD].transform_point(brow_local_t);
        let brow_dy = 0.36 * self.brow_val * k;
        let brow_off = head_delta_q.rotate(Vec3::new(0.0, brow_dy, 0.0));
        let brow_rot = head_delta_q.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -0.06 * self.brow_val));
        mats[BONE_BROW] = Mat4::trs(brow_model_p + brow_off, brow_rot, 1.0);
    }

    pub fn blink(&self) -> f32 {
        self.blink_val
    }
}
