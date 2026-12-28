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
    [0.0, 15.0, -10.5], // 22 HairBack0 (relative to Head)
    [0.0, -12.0, -2.5], // 23 HairBack1 (relative to HairBack0)
    [0.0, -12.0, -1.0], // 24 HairBack2 (relative to HairBack1)
    [7.2, 13.5, -5.5],  // 25 HairLeft0 (relative to Head)
    [1.5, -13.0, -0.5], // 26 HairLeft1 (relative to HairLeft0)
    [-7.2, 13.5, -5.5], // 27 HairRight0 (relative to Head)
    [-1.5, -13.0, -0.5],// 28 HairRight1 (relative to HairRight0)
    [6.2, 16.5, 4.5],   // 29 HairFrontL (relative to Head)
    [-6.2, 16.5, 4.5],  // 30 HairFrontR (relative to Head)
    [0.0, 11.45, 8.8],  // 31 Eyelid (relative to Head)
    [0.0, 12.8, 9.6],   // 32 Brow (relative to Head)
    [0.0, 16.2, 0.0],   // 33 BrimSwing (relative to Head)
    [0.0, 8.0, 6.0],    // 34 BackSwing (relative to Spine2)
];

// Simulated Verlet chains: 7 chains, 11 segments total.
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
    stiff: f32,    // pull toward animated rest position
    drag: f32,     // velocity damping (higher = calmer)
    wind_mul: f32, // wind sensitivity
    max_cos: f32,  // cone limit cosine relative to rest direction
    collide_body: bool,
}

const CHAIN_DEFS: [ChainDef; CHAINS] = [
    // 0: Back hair / ponytail (22 -> 23 -> 24)
    ChainDef {
        parent: HEAD,
        start: 0,
        len: 3,
        bones: [BONE_HAIR_BACK_0, BONE_HAIR_BACK_1, BONE_HAIR_BACK_2],
        anchor_cm: [0.0, 15.0, -10.5],
        seg_cm: [12.3, 12.0, 11.0],
        dir_x: [0.0, 0.0, 0.0],
        dir_y: [-0.979, -0.996, -0.985],
        dir_z: [-0.204, -0.083, -0.174],
        stiff: 14.0,
        drag: 5.2,
        wind_mul: 1.0,
        max_cos: 0.25,
        collide_body: true,
    },
    // 1: Left drape (25 -> 26)
    ChainDef {
        parent: HEAD,
        start: 3,
        len: 2,
        bones: [BONE_HAIR_LEFT_0, BONE_HAIR_LEFT_1, 0],
        anchor_cm: [7.2, 13.5, -5.5],
        seg_cm: [13.1, 11.5, 0.0],
        dir_x: [0.115, 0.08, 0.0],
        dir_y: [-0.992, -0.995, 0.0],
        dir_z: [-0.038, -0.06, 0.0],
        stiff: 16.0,
        drag: 5.4,
        wind_mul: 0.9,
        max_cos: 0.32,
        collide_body: true,
    },
    // 2: Right drape (27 -> 28)
    ChainDef {
        parent: HEAD,
        start: 5,
        len: 2,
        bones: [BONE_HAIR_RIGHT_0, BONE_HAIR_RIGHT_1, 0],
        anchor_cm: [-7.2, 13.5, -5.5],
        seg_cm: [13.1, 11.5, 0.0],
        dir_x: [-0.115, -0.08, 0.0],
        dir_y: [-0.992, -0.995, 0.0],
        dir_z: [-0.038, -0.06, 0.0],
        stiff: 16.0,
        drag: 5.4,
        wind_mul: 0.9,
        max_cos: 0.32,
        collide_body: true,
    },
    // 3: Front-left framing lock (29)
    ChainDef {
        parent: HEAD,
        start: 7,
        len: 1,
        bones: [BONE_HAIR_FRONT_L, 0, 0],
        anchor_cm: [6.2, 16.5, 4.5],
        seg_cm: [12.0, 0.0, 0.0],
        dir_x: [0.12, 0.0, 0.0],
        dir_y: [-0.99, 0.0, 0.0],
        dir_z: [0.06, 0.0, 0.0],
        stiff: 22.0,
        drag: 6.0,
        wind_mul: 0.85,
        max_cos: 0.48,
        collide_body: false,
    },
    // 4: Front-right framing lock (30)
    ChainDef {
        parent: HEAD,
        start: 8,
        len: 1,
        bones: [BONE_HAIR_FRONT_R, 0, 0],
        anchor_cm: [-6.2, 16.5, 4.5],
        seg_cm: [12.0, 0.0, 0.0],
        dir_x: [-0.12, 0.0, 0.0],
        dir_y: [-0.99, 0.0, 0.0],
        dir_z: [0.06, 0.0, 0.0],
        stiff: 22.0,
        drag: 6.0,
        wind_mul: 0.85,
        max_cos: 0.48,
        collide_body: false,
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
        stiff: 42.0,
        drag: 7.2,
        wind_mul: 0.65,
        max_cos: 0.78,
        collide_body: false,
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
        stiff: 28.0,
        drag: 6.4,
        wind_mul: 0.75,
        max_cos: 0.55,
        collide_body: false,
    },
];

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
    prev: [Vec3; NODES],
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
            prev: [Vec3::ZERO; NODES],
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
                self.prev[i] = self.prev[i] - shift;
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
        let mut rest_nodes: [Vec3; NODES] = [Vec3::ZERO; NODES];
        let mut rest_dirs: [Vec3; NODES] = [Vec3::new(0.0, -1.0, 0.0); NODES];
        let mut seg_lens: [f32; NODES] = [0.1; NODES];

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
            let mut cur_w = world_anchor;
            for s in 0..def.len {
                let idx = def.start + s;
                let mut d_model = Vec3::new(def.dir_x[s], def.dir_y[s], def.dir_z[s]);
                if c == 0 && inp.ponytail {
                    // Ponytail kicks back higher and swings freely behind the head tie
                    if s == 0 {
                        d_model = Vec3::new(0.0, -0.78, -0.62).normalized();
                    } else if s == 1 {
                        d_model = Vec3::new(0.0, -0.92, -0.39).normalized();
                    } else {
                        d_model = Vec3::new(0.0, -0.97, -0.24).normalized();
                    }
                }
                let w_dir = inp.model_q.rotate(delta_model.rotate(d_model)).normalized();
                let sl = def.seg_cm[s] * k;
                seg_lens[idx] = sl;
                rest_dirs[idx] = w_dir;
                cur_w = cur_w + w_dir * sl;
                rest_nodes[idx] = cur_w;
            }
        }

        if jumped {
            for i in 0..NODES {
                self.pos[i] = rest_nodes[i];
                self.prev[i] = rest_nodes[i];
            }
            self.ready = true;
        }

        // Collision spheres in relative world space
        let head_center_local = skel.bind_world[HEAD].inverse_rigid().transform_point(mat_pos(&skel.bind_world[HEAD]) + Vec3::new(0.0, 12.0 * k, -0.5 * k));
        let head_c = self.to_world(mats[HEAD].transform_point(head_center_local), inp, met_scale);
        let head_r = 10.6 * k;

        let chest_c = self.to_world(mats[SPINE2].transform_point(Vec3::new(0.0, 0.0, 0.0)), inp, met_scale);
        let neck_c = self.to_world(mats[NECK].transform_point(Vec3::ZERO), inp, met_scale);
        let chest_r = 14.0 * k;

        let sh_l = self.to_world(mat_pos(&mats[ARM_L]), inp, met_scale);
        let sh_r = self.to_world(mat_pos(&mats[ARM_R]), inp, met_scale);
        let sh_r_rad = 8.6 * k;

        let pack_local = skel.bind_world[SPINE2].inverse_rigid().transform_point(mat_pos(&skel.bind_world[SPINE2]) + Vec3::new(0.0, -4.0 * k, -22.0 * k));
        let pack_c = self.to_world(mats[SPINE2].transform_point(pack_local), inp, met_scale);
        let pack_r = 15.8 * k;

        // Fixed Verlet substeps
        let total_dt = inp.dt.max(0.0).min(0.05);
        if total_dt > 0.0 && !jumped {
            let steps = if total_dt > 0.018 { 3usize } else if total_dt > 0.009 { 2usize } else { 1usize };
            let h = total_dt / (steps as f32);
            let h2 = h * h;

            for _step in 0..steps {
                for c in 0..CHAINS {
                    let def = &CHAIN_DEFS[c];
                    let grav_y = if inp.swimming { -1.2 } else { -9.8 };
                    let drag = if inp.swimming { 11.0 } else { def.drag };
                    let damp = (1.0 - drag * h).max(0.55).min(0.99);
                    let turb_phase = inp.time * 7.5 + (c as f32) * 1.9;
                    let buffet_up = inp.buffet * 16.0;
                    let wind_force = inp.wind * (def.wind_mul * 1.65);

                    for s in 0..def.len {
                        let idx = def.start + s;
                        let p = self.pos[idx];
                        let vel = (p - self.prev[idx]) * damp;
                        // Slightly stiffer at the root, looser at the tip
                        let s_scale = if s == 0 { 1.35 } else if s == 1 { 0.85 } else { 0.55 };
                        let spring = (rest_nodes[idx] - p) * (def.stiff * s_scale);
                        let sway_amp = (0.35 + inp.buffet * 6.5 + inp.wind.length() * 0.25) * def.wind_mul;
                        let gust = Vec3::new(
                            sin(turb_phase + (s as f32) * 1.1) * sway_amp,
                            if c == 5 { sin(turb_phase * 1.3) * sway_amp * 0.4 } else { buffet_up + cos(turb_phase * 1.1) * sway_amp * 0.2 },
                            cos(turb_phase * 0.85 + (s as f32) * 0.9) * sway_amp,
                        );
                        let acc = Vec3::new(0.0, if c == 5 { 0.0 } else { grav_y }, 0.0) + wind_force + gust + spring;
                        self.prev[idx] = p;
                        self.pos[idx] = p + vel + acc * h2;
                    }

                    // PBD constraints: segment length, cone limit, and body collision
                    for _pass in 0..2 {
                        let mut root = anchors[c];
                        for s in 0..def.len {
                            let idx = def.start + s;
                            let sl = seg_lens[idx];
                            let d = self.pos[idx] - root;
                            let dist = d.length();
                            let mut dir = if dist > 1.0e-5 { d * (1.0 / dist) } else { rest_dirs[idx] };
                            // Cone limit so hair never inverts or snaps behind the face
                            let rd = rest_dirs[idx];
                            let dot = dir.dot(rd);
                            if dot < def.max_cos {
                                let tangent = dir - rd * dot;
                                let tl = tangent.length();
                                let sin_max = (1.0 - def.max_cos * def.max_cos).max(0.0).sqrt();
                                dir = if tl > 1.0e-5 {
                                    (rd * def.max_cos + tangent * (sin_max / tl)).normalized()
                                } else {
                                    rd
                                };
                            }
                            let mut np = root + dir * sl;

                            if def.collide_body {
                                // Push outside head sphere
                                let dh = np - head_c;
                                let lh = dh.length();
                                if lh < head_r && lh > 1.0e-5 {
                                    np = head_c + dh * (head_r / lh);
                                }
                                // Push outside chest-neck capsule
                                let ab = neck_c - chest_c;
                                let ab2 = ab.length_sq().max(1.0e-6);
                                let t = ((np - chest_c).dot(ab) / ab2).max(0.0).min(1.0);
                                let closest = chest_c + ab * t;
                                let dc = np - closest;
                                let lc = dc.length();
                                if lc < chest_r && lc > 1.0e-5 {
                                    np = closest + dc * (chest_r / lc);
                                }
                                // Push outside shoulders
                                let dl = np - sh_l;
                                let ll = dl.length();
                                if ll < sh_r_rad && ll > 1.0e-5 {
                                    np = sh_l + dl * (sh_r_rad / ll);
                                }
                                let dr = np - sh_r;
                                let lr = dr.length();
                                if lr < sh_r_rad && lr > 1.0e-5 {
                                    np = sh_r + dr * (sh_r_rad / lr);
                                }
                                // Push outside backpack when worn
                                if inp.has_pack && c == 0 {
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
                }
            }
        }

        // Write solved world-space directions back into model-space bone matrices mats[22..31], [33], [34]
        for c in 0..CHAINS {
            let def = &CHAIN_DEFS[c];
            let mut cur_model = self.to_model(anchors[c], inp, met_scale);
            for s in 0..def.len {
                let idx = def.start + s;
                let bone = def.bones[s];
                let solved_model = self.to_model(self.pos[idx], inp, met_scale);
                let mut rest_dir_bind = Vec3::new(def.dir_x[s], def.dir_y[s], def.dir_z[s]).normalized();
                if c == 0 && inp.ponytail {
                    if s == 0 {
                        rest_dir_bind = Vec3::new(0.0, -0.78, -0.62).normalized();
                    } else if s == 1 {
                        rest_dir_bind = Vec3::new(0.0, -0.92, -0.39).normalized();
                    } else {
                        rest_dir_bind = Vec3::new(0.0, -0.97, -0.24).normalized();
                    }
                }
                let solved_dir_model = (solved_model - cur_model).normalized();
                let q = swing(rest_dir_bind, solved_dir_model);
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
        let drop_cm = 1.38 * self.blink_val;
        let out_cm = 0.28 * sin(self.blink_val * 3.14159265);
        let eye_off = head_delta_q.rotate(Vec3::new(0.0, -drop_cm * k, out_cm * k));
        let eye_tilt = head_delta_q.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.14 * self.blink_val));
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
