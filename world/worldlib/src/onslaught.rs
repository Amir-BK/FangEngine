// onslaught - the onslaught mode: zombie hordes converge on the character, who shoots them automatically. It is also a test of
// skeletal mesh instancing: hundreds (software) or thousands (Vulkan) of animated figures are drawn, and every one of them is an
// instance of one of a few shared posed meshes.
//
// The simulation is deterministic: it advances only by the frame's dt and draws its random numbers from fang's xorshift
// generator, so a scripted run is a function of its input. Units are the world's game units (the figure is 60 tall).
//
// Drawing, in three steps a renderer follows each frame:
//   1. prepare: every zombie (and every dying one) that is inside the view and the fog gets an Instance: a model matrix, a tint
//      and a bucket, which is a pose (an animation phase of a clip) at one of two levels of detail. The instances are sorted by
//      bucket, so the ones that share a pose are neighbours (bucket_start gives each bucket's range).
//   2. pose: only for the buckets that have instances, the skeleton is posed (pose_bones) and the body mesh is skinned once
//      (the software renderer: SkinMesh::pose_into; the Vulkan one: fangvk::mesh::push_skinned into a vertex buffer region).
//   3. draw: each instance draws its bucket's posed mesh with its own matrix and tint.
// A bucket is asked for its bones and its level of detail (bucket_bones, bucket_lod). After the shared ones come DOLLS buckets that hold
// one body each: the ragdolls of the survival game (ragdoll.rs), whose bones are nobody else's.
// The clips the rig has are idle, walk, jog and sprint: there is no attack and no death clip. Walkers and brutes walk, runners
// jog; a zombie in reach of the character plays four phases of the idle clip while its instance matrix leans it in and out
// (a lunge); a dying one is a phase of the sprint clip (limbs flung out) and tips over backwards through its matrix.
// The richer look has its own poses instead (zombie_pose.rs: limping gaits, reaching, blows, standing about), more of them, and in
// the survival game the zombies near the player have bones of their own, in buckets like the ragdolls'. It also has many bodies in place of
// one: DEAD_FIGURES finished figures (people.rs), so its shared buckets are a pose of a figure at a level of detail, far too many for a
// renderer to keep them all skinned (posecache.rs).

use fang::anim::{Clip, Pose, Skeleton};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Mat4, Quat, Vec3, HALF_PI, PI, TWO_PI};
use fang::render::{CullView, Renderer};
use fang::rng::Rng;
use fang::skin::{PosedMesh, SkinMesh, SoftMesh};

use crate::body;
use crate::character::{wrap_angle, PLAYER_HEIGHT};
use crate::digest::Mix;
use crate::obstacle::Obstacle;
use crate::people;
use crate::ragdoll::Doll;
use crate::rigdata;
use crate::world::World;
use crate::zombie_pose::{self, Anim, Rig, Slot};
use survival::rush;

pub const WALKER: usize = 0;
pub const RUNNER: usize = 1;
pub const BRUTE: usize = 2;

const KIND_HP: [f32; 3] = [30.0, 18.0, 160.0];
const KIND_SPEED: [f32; 3] = [75.0, 145.0, 50.0];
const KIND_RADIUS: [f32; 3] = [19.0, 13.0, 30.0];
const KIND_DAMAGE: [f32; 3] = [20.0, 12.0, 30.0];
const KIND_RATE: [f32; 3] = [1.0, 1.5, 0.8];
const KIND_SCALE: [f32; 3] = [1.0, 0.9, 1.45];
const KIND_XP: [i32; 3] = [1, 1, 6];
const KIND_TINT: [[u8; 3]; 3] = [[255, 255, 255], [255, 232, 204], [206, 226, 200]];
const VARIANT_TINT: [[u8; 3]; 4] = [[255, 255, 255], [255, 224, 212], [212, 230, 255], [240, 240, 190]];

// Target number alive over the run time (seconds), linear between the points.
const CURVE_T: [f32; 13] = [0.0, 10.0, 30.0, 60.0, 120.0, 180.0, 240.0, 300.0, 420.0, 600.0, 720.0, 840.0, 900.0];
const CURVE_N: [f32; 13] = [0.0, 9.0, 22.0, 40.0, 70.0, 110.0, 170.0, 270.0, 360.0, 700.0, 950.0, 1400.0, 3000.0];

const WEAPON_NAME: [&str; 4] = ["PISTOL", "SMG", "RIFLE", "MG"];
const WEAPON_DAMAGE: [f32; 4] = [15.0, 8.0, 22.0, 14.0];
const WEAPON_RATE: [f32; 4] = [3.0, 10.0, 5.0, 12.0];
const WEAPON_RANGE: [f32; 4] = [420.0, 380.0, 520.0, 480.0];
const WEAPON_PIERCE: [usize; 4] = [1, 1, 2, 1];

const PLAYER_HP: f32 = 100.0;
pub const SURVIVE_TIME: f32 = 900.0;
const TURN_RATE: f32 = 7.0;
const BLEND_RATE: f32 = 10.0;
const WADE_FACTOR: f32 = 0.55;
const SEP_SPEED: f32 = 90.0;
const SEP_NEIGHBOURS: usize = 8;
const ATTACK_REACH: f32 = 22.0; // beyond the zombie's radius
const BLOW_RISE: f64 = 40.0; // no blow from another storey, as in survival
const WINDUP: f32 = 0.25;
const STAGGER: f32 = 0.15;
const STAGGER_GAP: f32 = 0.5;
const SPAWN_MIN: f32 = 900.0;
const SPAWN_MAX: f32 = 1300.0;
const RECYCLE_DIST: f32 = 1900.0; // a zombie left this far behind is moved to the spawn ring
const HOSTED_MIN: f32 = 800.0; // of a hosted run: where the player does not see them come up, if there is such a place
const HOSTED_MAX: f32 = 1350.0;
const HOSTED_RECYCLE: f32 = 2100.0;
const WAVE_WIDE: f32 = 0.45; // radians to each side of the way a wave comes from
const MAX_SPAWNS_PER_TICK: usize = 8;
const GHOST_CAP: usize = 256;
const TRACER_CAP: usize = 32;
const TRACER_LIFE: f32 = 0.08;
const CHEST: f32 = 42.0; // game units above the feet
const MAX_DT: f32 = 0.1;

// The neighbour grid: 48-unit cells over a square of 86 cells centred on the character.
const CELL: f64 = 48.0;
const GRID: usize = 86;
const GRID_HALF: f64 = 2064.0;
const NO_CELL: u32 = 0xFFFFFFFF;

// The poses: animation phases of the clips, shared by every zombie.
pub const WALK_POSES: usize = 12;
pub const JOG_POSES: usize = 12;
pub const ATTACK_POSES: usize = 4;
pub const DEATH_POSES: usize = 3;
pub const POSE_WALK: usize = 0;
pub const POSE_JOG: usize = 12;
pub const POSE_ATTACK: usize = 24;
pub const POSE_DEATH: usize = 28;
pub const POSE_IDLE: usize = 31; // standing about, one breath and sway of it (the survival game's)
pub const IDLE_POSES: usize = 40;
pub const CLAY_POSES: usize = 71; // the ones above; the richer look's are zombie_pose.rs's, numbered from 0 as well
pub const POSES: usize = zombie_pose::SHARED_POSES; // the more of the two (buckets() is what the look that is on uses)
pub const LODS: usize = 2;
pub const DOLLS: usize = 72; // bodies with bones of their own at once: all that may lie, and a few that will get up again
pub const SLOTS: usize = DOLLS + zombie_pose::OWN_MAX;
// Buckets: mesh * poses() + pose, from shared_buckets() on a doll's slot, then the near zombies'. A mesh is a level of detail, with the
// richer look figure * LODS + level. This is the most there are.
pub const BUCKETS: usize = POSES * people::DEAD_FIGURES * LODS + SLOTS;
pub const LOD_DIST: f32 = 5.0; // renderer units (15 m): the games that draw on the GPU use the far mesh beyond it

pub const STATE_RUNNING: u8 = 0;
pub const STATE_OVERRUN: u8 = 1;

#[derive(Clone, Copy)]
struct Zombie {
    x: f64,
    y: f64,
    z: f64,
    vx: f32,
    vy: f32,
    yaw: f32,
    hp: f32,
    kind: u8,
    variant: u8,
    speed_mul: f32,
    lane: f32,
    phase: f32,        // walk or jog cycle, 0..1
    attack_phase: f32, // attack cycle, 0..1
    gait: f32,         // the richer look's walk: the distance walked, in strides (0..1)
    engaged: bool,     // in reach of the character
    windup: f32,       // seconds to the next blow
    stagger: f32,
    stagger_gap: f32,
    wading: bool,
    stuck: f32,
    side: f32,
    beat: f32, // hosted: seconds it still stands beating on what is in its way,
    balk: f32, // and seconds it goes round instead, since that does not break
    id: u32,
}

// A zombie of a hosted run that strikes what is in its way (rush.rs asks the world what that is).
#[derive(Clone, Copy)]
pub struct Beat {
    pub id: u32,
    pub kind: u8,
    pub at: [f64; 3], // its chest
    pub way: (f64, f64),
    pub radius: f64,
}

// One of them as a round, a blast or a fire meets it.
#[derive(Clone, Copy)]
pub struct Mark {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub radius: f64,
    pub scale: f64,
}

#[derive(Clone, Copy)]
struct Ghost {
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    kind: u8,
    variant: u8,
    pose: u16,
    t: f32,
    life: f32,
    id: u32, // whose it was: a dying zombie keeps its looks
}

// A shot's line, from the character's chest to the last zombie it hit, for the renderer to draw for a moment (game units).
#[derive(Clone, Copy)]
pub struct Tracer {
    pub ax: f64,
    pub ay: f64,
    pub az: f32,
    pub bx: f64,
    pub by: f64,
    pub bz: f32,
    pub ttl: f32, // seconds left
}

// One figure to draw: its place in the renderer's coordinates (rotation, one uniform scale, translation), the colour it
// multiplies the mesh's by and the bucket of the posed mesh it is an instance of.
// One figure to draw, whoever keeps it: the onslaught's zombies and the survival game's go the same way (prepare_figures).
#[derive(Clone, Copy)]
pub struct Figure {
    pub x: f64,      // world game units
    pub y: f64,
    pub z: f64,      // the feet
    pub yaw: f32,    // looks along (-sin yaw, -cos yaw)
    pub lean: f32,   // radians, + forwards; -HALF_PI lies on its back
    pub kind: u8,    // WALKER, RUNNER or BRUTE: the build and the size
    pub variant: u8, // 0..4: the tint
    pub pose: u16,   // one of the POSES (walk_pose, attack_pose, death_pose, idle_pose; the richer look's: zombie_pose.rs)
    pub id: u32,     // whose it is: the dressed look keeps to it
    pub own: u8,     // 0, or 1 + the slot of the near zombie whose own bones it is (set_own); else it is drawn as `pose`
    pub doll: u8,    // 0, or 1 + the slot of the ragdoll it is: then (x, y, z) is that one's place, and yaw, lean and pose say nothing
    pub dress: u8,   // people::DRESS_*: the richer look's figure may be that of a service
    pub taken: u8,   // people::LOOK_*: what somebody has taken off this body
}

// The pose of a walking (or, `jog`, running) figure `phase` (0..1) through its cycle.
pub fn walk_pose(jog: bool, phase: f32) -> u16 {
    if jog {
        (POSE_JOG + ((phase * (JOG_POSES as f32)) as usize) % JOG_POSES) as u16
    } else {
        (POSE_WALK + ((phase * (WALK_POSES as f32)) as usize) % WALK_POSES) as u16
    }
}

pub fn idle_pose(phase: f32) -> u16 {
    (POSE_IDLE + ((phase * (IDLE_POSES as f32)) as usize) % IDLE_POSES) as u16
}

// The pose and the lean of an attack `phase` (0..1) through its swing.
pub fn attack_pose(phase: f32) -> u16 {
    (POSE_ATTACK + ((phase * (ATTACK_POSES as f32)) as usize) % ATTACK_POSES) as u16
}

pub fn attack_lean(phase: f32) -> f32 {
    0.12 + 0.24 * sin(phase * TWO_PI)
}

// The pose of one that is falling (`n` any number: there are DEATH_POSES of them) and its lean `u` (0..1) through the fall.
pub fn death_pose(n: u32) -> u16 {
    (POSE_DEATH + (n as usize) % DEATH_POSES) as u16
}

pub fn death_lean(u: f32) -> f32 {
    let u = clampf(u, 0.0, 1.0);
    let ease = 1.0 - (1.0 - u) * (1.0 - u);
    -HALF_PI * ease
}

#[derive(Clone, Copy)]
pub struct Instance {
    pub model: Mat4,
    pub tint: Color,
    pub bucket: u16,
    pub look: [u8; 4], // the richer look: who this was (people.rs zombie_look); the colours and parts people.vert picks
}

pub struct Onslaught {
    // set by the host binary
    pub horde_cap: usize, // most zombies alive at once
    pub stress: usize,    // FANG_HORDE: a run starts with this many alive and holds the count (0 = the director's curve)
    pub lod_dist: f32,    // renderer units: figures nearer than this use the detailed mesh
    pub force_far: bool,  // for a picture (skyscene.rs "dead"): every figure uses the far mesh
    // the run
    pub on: bool,
    // A run that rush.rs hosts: it shoots, hurts the player, counts levels and breaks walls itself, and is told here of what happens.
    pub hosted: bool,
    pub bite: f64,          // the hardest blow at the player in this step, 0: none,
    pub bite_from: [f64; 3], // and whose
    pub beats: Vec<Beat>,
    pub fell: Vec<(f64, f64, f64, u8)>, // who died in this step, and the kind
    pub side: Option<f32>, // newcomers come from about this way (a wave), else from all round
    pub state: u8,
    pub time: f32,
    pub hp: f32,
    pub safe: bool, // the player cannot be hurt (set by the game while the aeroplane is high above the ground)
    pub lift: f64,  // how far cz is above the player's feet (set by the game aboard the aeroplane, whose cz is its middle)
    pub level: i32,
    pub xp: i32,
    pub kills: i32,
    pub weapon: usize,
    prev_key: bool,
    runs: u32,
    rng: Rng,
    next_id: u32,
    bank: f32,
    fire_cd: f32,
    zs: Vec<Zombie>,
    ghosts: Vec<Ghost>,
    pub tracers: Vec<Tracer>,
    sepx: Vec<f32>,
    sepy: Vec<f32>,
    cell_of: Vec<u32>,
    cell_start: Vec<u32>,
    cell_pos: Vec<u32>,
    cell_items: Vec<u32>,
    grid_dirty: bool,
    grid_cx: f64,
    grid_cy: f64,
    // the rig
    skel: Skeleton,
    clips: Vec<Clip>,
    meshes: Vec<SkinMesh>,
    dressed: Vec<SoftMesh>, // the richer look: the figures at both levels of detail (people.rs), figure * LODS + level; empty: the clay ones
    posed: Vec<PosedMesh>, // software drawing: one per bucket, skinned when the bucket is used
    scratch: Pose,
    tmp: Pose,
    rig: Rig,
    arm_axes: [Vec3; 2],
    bones: Vec<Mat4>,
    doll_bones: Vec<Vec<Mat4>>, // of the ragdolls, by slot,
    doll_mesh: Vec<usize>,      // the mesh each is drawn with (as in a shared bucket's number),
    doll_stamp: Vec<u32>,       // and a number that changes whenever either does
    pub upm: f32,    // game units per model metre
    pub height: f32, // the figure's height, model metres
    nat_walk: f32,   // the walk and jog clips' own ground speeds, game units per second at scale 1
    nat_jog: f32,
    // this frame's draw list
    pub instances: Vec<Instance>,
    pub bucket_start: Vec<u32>,
    fill: Vec<u32>, // lay_out's working space: where the next instance of each bucket goes
    stage: Vec<Instance>,
    figures: Vec<Figure>, // what this frame's list is laid out from
    pub drawn: i32,
    pub culled: i32,
    pub poses_used: i32,
    pub slid: u32, // zombies that were pushed out of a building, tree or rock in the last frame (world.collide)
    obs_scratch: Vec<Obstacle>,
    in_range: Vec<(f32, usize)>, // nearest_seen's working space: the zombies in range not yet looked at, (distance squared, index)
}

// The number alive the director aims for after `t` seconds of the run, and how fast that number is growing.
fn curve(t: f32) -> (f32, f32) {
    if t >= CURVE_T[12] {
        return (CURVE_N[12], 0.0);
    }
    for i in 1..13 {
        if t < CURVE_T[i] {
            let span = CURVE_T[i] - CURVE_T[i - 1];
            let slope = (CURVE_N[i] - CURVE_N[i - 1]) / span;
            return (CURVE_N[i - 1] + slope * (t - CURVE_T[i - 1]), slope);
        }
    }
    (CURVE_N[12], 0.0)
}

// XP needed to go from `level` to the next: round(3 + 7.5 (l - 1) 1.14 ** (l - 1)).
pub fn xp_needed(level: i32) -> i32 {
    let mut p = 1.0f32;
    for _i in 1..level {
        p *= 1.14;
    }
    (3.0 + 7.5 * ((level - 1) as f32) * p + 0.5) as i32
}

fn weapon_for(level: i32) -> usize {
    if level >= 8 {
        3
    } else if level >= 5 {
        2
    } else if level >= 3 {
        1
    } else {
        0
    }
}

pub fn weapon_name(w: usize) -> &'static str {
    WEAPON_NAME[w]
}

fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

// The surface and footing heights at a point, None where its chunk is not loaded.
fn ground_at(world: &World, x: f64, y: f64) -> Option<(f64, f64)> {
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    if !world.has(cx, cy) {
        return None;
    }
    let (g, lift) = world.base(x, y);
    Some((g, g + lift))
}

const ARM_L: usize = 7; // LeftArm; its parent, the shoulder, is bone 6
const ARM_R: usize = 11; // RightArm; the shoulder is bone 10

const SPINE: usize = 1; // the lowest of the three spine bones
const HEAD: usize = 5;

// Bends a bone of the trunk, whose own axes are the model's or nearly: forwards, round and to the side (radians).
fn bend(scratch: &mut Pose, bone: usize, nod: f32, twist: f32, tilt: f32) {
    let x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), nod);
    let y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), twist);
    let z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), tilt);
    scratch.rot[bone] = scratch.rot[bone].mul(y.mul(z.mul(x)));
}

// Swings both upper arms forward by the given angles (radians; 0 leaves the clip as it is): a rotation about the model's X axis
// through the shoulder joint, which is turned into the bone's local frame by `axes` (the X axis as the shoulders' rest pose sees it).
fn raise_arms(scratch: &mut Pose, axes: &[Vec3; 2], left: f32, right: f32) {
    scratch.rot[ARM_L] = Quat::from_axis_angle(axes[0], -left).mul(scratch.rot[ARM_L]);
    scratch.rot[ARM_R] = Quat::from_axis_angle(axes[1], -right).mul(scratch.rot[ARM_R]);
}

// The bones (model-space matrices) of pose number `pose`, from the clips; `scratch` is working space. The zombies hold their arms
// out in front of them (more when attacking, one then the other); the dying ones keep the sprint clip's flung limbs.
fn sample_bones(skel: &Skeleton, clips: &[Clip], scratch: &mut Pose, axes: &[Vec3; 2], pose: usize, out: &mut Vec<Mat4>) {
    if pose < POSE_JOG {
        clips[rigdata::CLIP_WALK].sample(((pose - POSE_WALK) as f32) / (WALK_POSES as f32), scratch);
        raise_arms(scratch, axes, 1.25, 1.25);
    } else if pose < POSE_ATTACK {
        clips[rigdata::CLIP_JOG].sample(((pose - POSE_JOG) as f32) / (JOG_POSES as f32), scratch);
        raise_arms(scratch, axes, 0.9, 0.9);
    } else if pose < POSE_DEATH {
        let phase = ((pose - POSE_ATTACK) as f32) / (ATTACK_POSES as f32);
        clips[rigdata::CLIP_IDLE].sample(phase, scratch);
        let swing = 0.3 * sin(phase * TWO_PI);
        raise_arms(scratch, axes, 1.35 + swing, 1.35 - swing);
    } else if pose >= POSE_IDLE {
        // the clip only breathes, which from a few steps off is a statue: the trunk turns and bends to and fro, the head lolls after it,
        // and the arms, half up, sink and come in turn
        let phase = ((pose - POSE_IDLE) as f32) / (IDLE_POSES as f32);
        clips[rigdata::CLIP_IDLE].sample(phase, scratch);
        let a = phase * TWO_PI;
        bend(scratch, SPINE, 0.10 + 0.05 * sin(a + 0.6), 0.10 * sin(a), 0.07 * sin(a + 0.9));
        bend(scratch, SPINE + 1, 0.06, 0.12 * sin(a - 0.4), 0.06 * sin(a + 0.5));
        bend(scratch, HEAD, 0.10 + 0.14 * sin(2.0 * a + 0.5), -0.16 * sin(a - 0.9), 0.10 + 0.20 * sin(a - 1.2));
        raise_arms(scratch, axes, 0.75 + 0.28 * sin(a + 0.4), 0.60 - 0.24 * sin(a - 0.5));
    } else {
        clips[rigdata::CLIP_SPRINT].sample(0.15 + 0.25 * ((pose - POSE_DEATH) as f32), scratch);
    }
    skel.world(scratch, out);
}

// The bones of the richer look's shared pose `n`.
fn rich_bones(skel: &Skeleton, clips: &[Clip], rig: &Rig, scratch: &mut Pose, tmp: &mut Pose, n: usize, out: &mut Vec<Mat4>) {
    if n >= zombie_pose::SHARED_DEATH {
        clips[rigdata::CLIP_SPRINT].sample(0.15 + 0.25 * ((n - zombie_pose::SHARED_DEATH) as f32), scratch);
    } else {
        let (a, variant) = zombie_pose::shared_anim(n);
        zombie_pose::pose(rig, skel, clips, &a, variant, scratch, tmp);
    }
    skel.world(scratch, out);
}

// The body of figure `f` at `pos`, `scale` units to the model's metre: turned, leant and of its own build (`build`: how wide, how tall).
// The model faces +Z; a heading `yaw` looks along (-sin yaw, -cos yaw): the model turned by yaw + pi.
fn body_matrix(pos: Vec3, yaw: f32, lean: f32, scale: f32, build: (f32, f32)) -> Mat4 {
    let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw + PI);
    let q = if lean != 0.0 { qy.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), lean)) } else { qy };
    let mut model = Mat4::trs(pos, q, scale);
    if build.0 != 1.0 || build.1 != 1.0 {
        for k in 0..3 {
            model.m[k] *= build.0;
            model.m[4 + k] *= build.1;
            model.m[8 + k] *= build.0;
        }
    }
    model
}

fn same_bones(a: &[Mat4], b: &[Mat4]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        for k in 0..16 {
            if a[i].m[k] != b[i].m[k] {
                return false;
            }
        }
    }
    true
}

impl Onslaught {
    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        m.flag(self.on);
        m.real(self.time);
        m.real(self.hp);
        m.int(self.xp as i64);
        m.int(self.kills as i64);
        m.word(self.rng.state as u64);
        for z in self.zs.iter() {
            m.int(z.id as i64);
            m.long(z.x);
            m.long(z.y);
            m.long(z.z);
            m.real(z.vx);
            m.real(z.vy);
            m.real(z.hp);
        }
    }

    pub fn new() -> Onslaught {
        let skel = Skeleton::new(&rigdata::PARENTS, &rigdata::REST_POS, &rigdata::REST_ROT);
        let look = body::Look::zombie();
        let (near, height) = body::build_detail(&skel, &look, false);
        let (far, _h) = body::build_detail(&skel, &look, true);
        let mut clips: Vec<Clip> = Vec::new();
        for c in 0..rigdata::CLIPS {
            let s = rigdata::CLIP_START[c];
            let n = rigdata::CLIP_FRAMES[c];
            let nb = rigdata::BONES;
            clips.push(Clip::from_flat(rigdata::CLIP_FPS, n, nb, rigdata::clip_rot(c), &rigdata::CLIP_HIPS[s * 3..(s + n) * 3]));
        }
        let upm = PLAYER_HEIGHT / height;
        let mut meshes: Vec<SkinMesh> = Vec::new();
        meshes.push(near);
        meshes.push(far);
        let mut posed: Vec<PosedMesh> = Vec::new();
        for _b in 0..BUCKETS {
            posed.push(PosedMesh::new());
        }
        let mut cell_start: Vec<u32> = Vec::new();
        let mut cell_pos: Vec<u32> = Vec::new();
        for _c in 0..(GRID * GRID) {
            cell_start.push(0);
            cell_pos.push(0);
        }
        cell_start.push(0);
        let mut bucket_start: Vec<u32> = Vec::new();
        for _b in 0..(BUCKETS + 1) {
            bucket_start.push(0);
        }
        let rig = Rig::new(&skel, &clips);
        let mut doll_bones: Vec<Vec<Mat4>> = Vec::new();
        for _d in 0..SLOTS {
            doll_bones.push(Vec::new());
        }
        let scratch = skel.rest_pose();
        let tmp = skel.rest_pose();
        let x_axis = Vec3::new(1.0, 0.0, 0.0);
        let arm_axes = [skel.bind_world[6].inverse_rigid().transform_dir(x_axis).normalized(), skel.bind_world[10].inverse_rigid().transform_dir(x_axis).normalized()];
        Onslaught {
            horde_cap: 400,
            stress: 0,
            lod_dist: 3.0,
            force_far: false,
            on: false,
            hosted: false,
            bite: 0.0,
            bite_from: [0.0; 3],
            beats: Vec::new(),
            fell: Vec::new(),
            side: None,
            state: STATE_RUNNING,
            time: 0.0,
            hp: PLAYER_HP,
            safe: false,
            lift: 0.0,
            level: 1,
            xp: 0,
            kills: 0,
            weapon: 0,
            prev_key: false,
            runs: 0,
            rng: Rng::new(1),
            next_id: 0,
            bank: 0.0,
            fire_cd: 0.0,
            zs: Vec::new(),
            ghosts: Vec::new(),
            tracers: Vec::new(),
            sepx: Vec::new(),
            sepy: Vec::new(),
            cell_of: Vec::new(),
            cell_start: cell_start,
            cell_pos: cell_pos,
            cell_items: Vec::new(),
            grid_dirty: true,
            grid_cx: 0.0,
            grid_cy: 0.0,
            skel: skel,
            clips: clips,
            meshes: meshes,
            dressed: Vec::new(),
            posed: posed,
            scratch: scratch,
            tmp: tmp,
            rig: rig,
            arm_axes: arm_axes,
            bones: Vec::new(),
            doll_bones: doll_bones,
            doll_mesh: vec![0; SLOTS],
            doll_stamp: vec![0; SLOTS],
            upm: upm,
            height: height,
            nat_walk: rigdata::CLIP_SPEED[rigdata::CLIP_WALK] * upm,
            nat_jog: rigdata::CLIP_SPEED[rigdata::CLIP_JOG] * upm,
            instances: Vec::new(),
            bucket_start: bucket_start,
            fill: vec![0; BUCKETS],
            stage: Vec::new(),
            figures: Vec::new(),
            drawn: 0,
            culled: 0,
            poses_used: 0,
            slid: 0,
            obs_scratch: Vec::new(),
            in_range: Vec::new(),
        }
    }

    // Walk (or, `jog`, run) cycles a second for a figure of size `scale` that moves at `speed` game units a second, so that its feet
    // do not slide: what another game adds to its figures' phase.
    pub fn cycle_rate(&self, jog: bool, speed: f32, scale: f32) -> f32 {
        let clip = if jog { rigdata::CLIP_JOG } else { rigdata::CLIP_WALK };
        let natural = if jog { self.nat_jog } else { self.nat_walk };
        clampf(speed / (natural * scale), 0.3, 2.6) / self.clips[clip].duration()
    }

    // The dressed dead on or off (the richer look). It changes what is drawn, never what happens.
    pub fn set_rich(&mut self, on: bool) {
        self.dressed.clear();
        if on {
            for figure in 0..people::DEAD_FIGURES {
                for lod in 0..LODS {
                    self.dressed.push(people::dead(&self.skel, figure, lod));
                }
            }
        }
    }

    // The dressed body that bucket `b` is drawn with; None with the richer look off.
    pub fn bucket_dressed(&self, b: usize) -> Option<&SoftMesh> {
        let mesh = self.bucket_mesh(b);
        if mesh < self.dressed.len() {
            Some(&self.dressed[mesh])
        } else {
            None
        }
    }

    // The most indices any figure has near, and any has far: what a renderer's pose regions must hold.
    pub fn dressed_sizes(&self) -> (usize, usize) {
        let mut most = (0, 0);
        for i in 0..self.dressed.len() {
            let n = self.dressed[i].indices.len();
            if i % LODS == 0 {
                most.0 = n.max(most.0);
            } else {
                most.1 = n.max(most.1);
            }
        }
        most
    }

    // Triangles of the detailed body and of the low-detail one (of the richer look's figures the largest).
    pub fn triangle_counts(&self) -> (usize, usize) {
        if self.rich() {
            let most = self.dressed_sizes();
            return (most.0 / 3, most.1 / 3);
        }
        (self.meshes[0].triangle_count(), self.meshes[1].triangle_count())
    }

    // Where the zombies are (walkcheck): x, y, the feet's height and the kind.
    pub fn positions(&self, out: &mut Vec<(f64, f64, f64, u8)>) {
        out.clear();
        for i in 0..self.zs.len() {
            let z = self.zs[i];
            out.push((z.x, z.y, z.z, z.kind));
        }
    }

    pub fn alive(&self) -> usize {
        self.zs.len()
    }

    // The body mesh at a level of detail (0 detailed, 1 low).
    pub fn mesh(&self, lod: usize) -> &SkinMesh {
        &self.meshes[lod]
    }

    // Is the richer look on (its own poses, and in survival bones of their own for the near ones)?
    pub fn rich(&self) -> bool {
        !self.dressed.is_empty()
    }

    // What zombie_pose.rs makes a near zombie's pose from.
    pub(crate) fn posing(&self) -> (&Rig, &Skeleton, &[Clip]) {
        (&self.rig, &self.skel, &self.clips)
    }

    // Game units to a metre along the ground of zombie `id`'s model, its build in it: what a stride covers.
    pub(crate) fn stride_units(&self, id: u32, kind: u8) -> f32 {
        let (_bytes, wide, _tall) = people::zombie_look(id, kind as usize == BRUTE, kind as usize == RUNNER);
        self.upm * KIND_SCALE[kind as usize] * wide
    }

    // The pose the richer look would give a zombie that does `a`, bones local (for the checks of how it follows).
    pub fn wanted_pose(&self, a: &Anim, variant: usize) -> Pose {
        let mut out = self.skel.rest_pose();
        let mut tmp = self.skel.rest_pose();
        zombie_pose::pose(&self.rig, &self.skel, &self.clips, a, variant, &mut out, &mut tmp);
        out
    }

    // The bones of pose number `pose` (0..POSES) of the look that is on, in `out`.
    pub fn pose_bones(&mut self, pose: usize, out: &mut Vec<Mat4>) {
        if self.rich() {
            rich_bones(&self.skel, &self.clips, &self.rig, &mut self.scratch, &mut self.tmp, pose, out);
        } else if pose < CLAY_POSES {
            sample_bones(&self.skel, &self.clips, &mut self.scratch, &self.arm_axes, pose, out);
        } else {
            out.clear();
        }
    }

    // The near zombies' own bones, for this frame's figures that say `own` (survive_foes.rs; before prepare_figures).
    pub fn set_own(&mut self, slots: &[Slot]) {
        for k in 0..slots.len().min(zombie_pose::OWN_MAX) {
            let at = DOLLS + k;
            if slots[k].used && !same_bones(&self.doll_bones[at], &slots[k].bones) {
                self.doll_bones[at].clear();
                for b in 0..slots[k].bones.len() {
                    self.doll_bones[at].push(slots[k].bones[b]);
                }
                self.doll_stamp[at] = self.doll_stamp[at].wrapping_add(1).max(1);
            }
        }
    }

    // The shared poses of the look that is on, and the buckets: the shared ones by mesh, then those with bones of their own (without the
    // richer look only ragdolls have them). What a renderer draws from.
    pub fn poses(&self) -> usize {
        if self.rich() {
            POSES
        } else {
            CLAY_POSES
        }
    }

    pub fn shared_buckets(&self) -> usize {
        self.poses() * if self.rich() { people::DEAD_FIGURES * LODS } else { LODS }
    }

    pub fn buckets(&self) -> usize {
        self.shared_buckets() + if self.rich() { SLOTS } else { DOLLS }
    }

    // The bones of what bucket `b` holds: a shared pose, or one ragdoll.
    pub fn bucket_bones(&mut self, b: usize, out: &mut Vec<Mat4>) {
        if b < self.shared_buckets() {
            self.pose_bones(self.bucket_pose(b), out);
            return;
        }
        out.clear();
        let own = &self.doll_bones[b - self.shared_buckets()];
        for i in 0..own.len() {
            out.push(own[i]);
        }
    }

    // The mesh a bucket is drawn with (figure * LODS + level of detail; without the richer look the level), its level of detail, and of a
    // shared bucket the pose.
    pub fn bucket_mesh(&self, b: usize) -> usize {
        if b < self.shared_buckets() {
            b / self.poses()
        } else {
            self.doll_mesh[b - self.shared_buckets()]
        }
    }

    pub fn bucket_lod(&self, b: usize) -> usize {
        self.bucket_mesh(b) % LODS
    }

    pub fn bucket_pose(&self, b: usize) -> usize {
        b % self.poses()
    }

    // A number that is another one whenever what the bucket holds has changed (never 0): a renderer that keeps the skinned mesh of a
    // bucket keeps it until then.
    pub fn bucket_stamp(&self, b: usize) -> u32 {
        if b < self.shared_buckets() {
            1
        } else {
            self.doll_stamp[b - self.shared_buckets()]
        }
    }

    // The bones of a figure without the richer look (its turn, lean, size and build in them), in game units about its feet: what a
    // ragdoll starts from, and what it gets up to, with either look.
    pub fn figure_bones(&self, f: &Figure, out: &mut Vec<Mat4>) {
        let mut pose = self.skel.rest_pose();
        sample_bones(&self.skel, &self.clips, &mut pose, &self.arm_axes, f.pose as usize, out);
        self.body_bones(f, out);
    }

    // The same of a figure of the richer look that is drawn as one of its shared poses.
    pub fn shared_bones(&self, f: &Figure, out: &mut Vec<Mat4>) {
        let mut pose = self.skel.rest_pose();
        let mut tmp = self.skel.rest_pose();
        rich_bones(&self.skel, &self.clips, &self.rig, &mut pose, &mut tmp, f.pose as usize, out);
        self.body_bones(f, out);
    }

    // The same for bones that are already posed (model space, in `out`): a near zombie's own.
    pub fn body_bones(&self, f: &Figure, out: &mut Vec<Mat4>) {
        let kind = f.kind as usize;
        let (_bytes, wide, tall) = people::zombie_look(f.id, kind == BRUTE, kind == RUNNER);
        let body = body_matrix(Vec3::ZERO, f.yaw, f.lean, self.upm * KIND_SCALE[kind], (wide, tall));
        for b in 0..out.len() {
            out[b] = body.mul(&out[b]);
        }
    }

    // The first and one past the last instance of a bucket in `instances`.
    pub fn bucket_range(&self, bucket: usize) -> (usize, usize) {
        (self.bucket_start[bucket] as usize, self.bucket_start[bucket + 1] as usize)
    }

    // Ends the run and removes every zombie.
    pub fn stop(&mut self) {
        self.on = false;
        self.hosted = false;
        self.beats.clear();
        self.fell.clear();
        self.zs.clear();
        self.ghosts.clear();
        self.tracers.clear();
        self.instances.clear();
        for b in 0..(BUCKETS + 1) {
            self.bucket_start[b] = 0;
        }
        self.drawn = 0;
        self.culled = 0;
        self.poses_used = 0;
        self.grid_dirty = true;
    }

    pub fn start(&mut self, world: &World, cx: f64, cy: f64) {
        self.stop();
        self.on = true;
        self.state = STATE_RUNNING;
        self.time = 0.0;
        self.hp = PLAYER_HP;
        self.level = 1;
        self.xp = 0;
        self.kills = 0;
        self.weapon = 0;
        self.bank = 0.0;
        self.fire_cd = 0.0;
        self.rng = Rng::new(0x5EED0001u32.wrapping_add(self.runs.wrapping_mul(7919)));
        self.runs = self.runs.wrapping_add(1);
        if self.stress > self.horde_cap {
            self.horde_cap = self.stress;
        }
        self.zs.reserve(self.horde_cap);
        if self.stress > 0 {
            // a disc around the character, as wide as the crowd needs to stand without overlapping much
            let r_out = ((self.stress as f32) * 1800.0 / PI).sqrt() + 100.0;
            let mut n = 0;
            let mut tries = 0;
            while n < self.stress && tries < self.stress * 4 {
                tries += 1;
                let d = (60.0 + (r_out - 60.0) * self.rng.next_f32().sqrt()) as f64;
                let a = self.rng.next_f32() * TWO_PI;
                let x = cx + (cos(a) as f64) * d;
                let y = cy + (sin(a) as f64) * d;
                if self.spawn_at(world, x, y, cx, cy) {
                    n += 1;
                }
            }
        }
    }

    // Makes a zombie of a kind picked from the run's mix at (x, y), if that is land. False if it is not.
    fn spawn_at(&mut self, world: &World, x: f64, y: f64, cx: f64, cy: f64) -> bool {
        let g = match ground_at(world, x, y) {
            Some(g) => g,
            None => return false,
        };
        if g.0 < world.water(x, y) {
            return false;
        }
        let mix_t = if self.stress > 0 { 600.0 } else { self.time };
        let runner_frac = if mix_t < 120.0 { 0.0 } else { 0.10 + 0.20 * clampf((mix_t - 120.0) / 480.0, 0.0, 1.0) };
        let brute_frac = if mix_t < 240.0 { 0.0 } else { 0.02 + 0.08 * clampf((mix_t - 240.0) / 360.0, 0.0, 1.0) };
        let r = self.rng.next_f32();
        let kind = if r < brute_frac {
            BRUTE
        } else if r < brute_frac + runner_frac {
            RUNNER
        } else {
            WALKER
        };
        let dx = (cx - x) as f32;
        let dy = (cy - y) as f32;
        let z = Zombie {
            x: x,
            y: y,
            z: g.1,
            vx: 0.0,
            vy: 0.0,
            yaw: atan2(-dx, -dy),
            hp: if self.hosted { KIND_HP[kind] * rush::tougher(self.time as f64) as f32 } else { KIND_HP[kind] },
            kind: kind as u8,
            variant: (self.rng.next_u32() & 3) as u8,
            speed_mul: self.rng.range(0.87, 1.13),
            lane: self.rng.range(-0.3, 0.3),
            phase: self.rng.next_f32(),
            attack_phase: self.rng.next_f32(),
            gait: ((self.next_id % 64) as f32) / 64.0,
            engaged: false,
            windup: 0.0,
            stagger: 0.0,
            stagger_gap: 0.0,
            wading: false,
            stuck: 0.0,
            side: if self.next_id & 1 == 0 { 1.0 } else { -1.0 },
            beat: 0.0,
            balk: 0.0,
            id: self.next_id,
        };
        self.next_id = self.next_id.wrapping_add(1);
        self.zs.push(z);
        self.grid_dirty = true;
        true
    }

    // For the checks: one zombie of a kind with its feet at a chosen place. False where there is no land loaded.
    pub fn put_zombie(&mut self, world: &World, kind: usize, x: f64, y: f64, z: f64) -> bool {
        if !self.spawn_at(world, x, y, x, y) {
            return false;
        }
        let last = self.zs.len() - 1;
        self.zs[last].kind = kind as u8;
        self.zs[last].hp = KIND_HP[kind];
        self.zs[last].z = z;
        true
    }

    // A zombie on the spawn ring around the character (a few tries to find land).
    fn spawn_on_ring(&mut self, world: &World, cx: f64, cy: f64) {
        if self.hosted {
            let _ = self.spawn_unseen(world, cx, cy);
            return;
        }
        for _t in 0..4 {
            let d = (self.rng.range(SPAWN_MIN, SPAWN_MAX)) as f64;
            let a = self.rng.next_f32() * TWO_PI;
            let x = cx + (cos(a) as f64) * d;
            let y = cy + (sin(a) as f64) * d;
            if self.spawn_at(world, x, y, cx, cy) {
                return;
            }
        }
    }

    // One frame: `key` is the state of the O key (a press starts a run, the next press ends it), (cx, cy, cz) is the character.
    pub fn update(&mut self, dt_in: f32, key: bool, world: &World, cx: f64, cy: f64, cz: f64) {
        let edge = key && !self.prev_key;
        self.prev_key = key;
        if edge {
            if self.on {
                self.stop();
            } else {
                self.start(world, cx, cy);
            }
        }
        if !self.on {
            return;
        }
        let dt = dt_in.min(MAX_DT);
        if self.stress > 0 {
            self.hp = PLAYER_HP; // a stress run measures the drawing: the character cannot die
        }
        if self.state == STATE_RUNNING {
            self.time += dt;
        }
        self.direct(world, cx, cy, dt);
        self.move_zombies(world, cx, cy, cz - self.lift, dt);
        if self.state == STATE_RUNNING {
            self.shoot(world, cx, cy, cz, dt);
        }
        self.age(dt);
    }

    // The spawn director.
    fn direct(&mut self, world: &World, cx: f64, cy: f64, dt: f32) {
        let cap = self.horde_cap;
        let (want_f, slope) = if self.hosted {
            let t = self.time as f64;
            (rush::crowd(t) as f32, (rush::crowd(t + 1.0) - rush::crowd(t)) as f32 + 2.0)
        } else {
            curve(self.time)
        };
        let mut want = want_f as usize;
        let mut rate = (3.0 * slope).max(1.0);
        if self.stress > 0 {
            want = self.stress;
            rate = 600.0;
        }
        if want > cap {
            want = cap;
        }
        self.bank += rate * dt;
        let mut n = self.bank as usize;
        if n > MAX_SPAWNS_PER_TICK {
            n = MAX_SPAWNS_PER_TICK;
        }
        let mut spawned = 0;
        while spawned < n && self.zs.len() < want {
            self.spawn_on_ring(world, cx, cy);
            spawned += 1;
        }
        self.bank -= spawned as f32;
        if self.bank > (MAX_SPAWNS_PER_TICK as f32) {
            self.bank = MAX_SPAWNS_PER_TICK as f32;
        }
    }

    // (cx, cy) is the player, pz the height of the feet.
    fn move_zombies(&mut self, world: &World, cx: f64, cy: f64, pz: f64, dt: f32) {
        // zombies left far behind go back to the spawn ring
        let mut i = 0;
        while i < self.zs.len() {
            let dx = (self.zs[i].x - cx) as f32;
            let dy = (self.zs[i].y - cy) as f32;
            let far = if self.hosted { HOSTED_RECYCLE } else { RECYCLE_DIST };
            if dx * dx + dy * dy > far * far {
                self.remove(i);
            } else {
                i += 1;
            }
        }
        let n = self.zs.len();
        // the neighbour grid: a counting sort of the zombies by cell
        self.rebuild_grid(cx, cy);
        // separation: pushed away from up to eight neighbours that overlap, up to SEP_SPEED at full overlap
        self.sepx.clear();
        self.sepy.clear();
        for i in 0..n {
            let zi = self.zs[i];
            let mut sx = 0.0f32;
            let mut sy = 0.0f32;
            let cell = self.cell_of[i];
            if cell != NO_CELL {
                let gxi = (cell as usize) % GRID;
                let gyi = (cell as usize) / GRID;
                let x_lo = if gxi > 0 { gxi - 1 } else { 0 };
                let x_hi = if gxi + 1 < GRID { gxi + 1 } else { GRID - 1 };
                let y_lo = if gyi > 0 { gyi - 1 } else { 0 };
                let y_hi = if gyi + 1 < GRID { gyi + 1 } else { GRID - 1 };
                let mut seen = 0;
                let ri = KIND_RADIUS[zi.kind as usize];
                for gy in y_lo..(y_hi + 1) {
                    for gx in x_lo..(x_hi + 1) {
                        let c = gy * GRID + gx;
                        let a = self.cell_start[c] as usize;
                        let b = self.cell_start[c + 1] as usize;
                        for k in a..b {
                            if seen >= SEP_NEIGHBOURS {
                                break;
                            }
                            let j = self.cell_items[k] as usize;
                            if j == i {
                                continue;
                            }
                            let zj = self.zs[j];
                            let reach = ri + KIND_RADIUS[zj.kind as usize];
                            let dx = (zi.x - zj.x) as f32;
                            let dy = (zi.y - zj.y) as f32;
                            let d2 = dx * dx + dy * dy;
                            if d2 >= reach * reach {
                                continue;
                            }
                            seen += 1;
                            let d = d2.sqrt();
                            let push = SEP_SPEED * (reach - d) / reach;
                            if d > 0.001 {
                                sx += dx / d * push;
                                sy += dy / d * push;
                            } else {
                                let a = ((i % 8) as f32) * (TWO_PI / 8.0);
                                sx += cos(a) * push;
                                sy += sin(a) * push;
                            }
                        }
                    }
                }
            }
            self.sepx.push(sx);
            self.sepy.push(sy);
        }
        // steering, attack, movement
        let over = self.state != STATE_RUNNING;
        let mut damage = 0.0f32;
        let blend = (BLEND_RATE * dt).min(1.0);
        let mut slid = 0u32;
        for i in 0..n {
            let mut z = self.zs[i];
            let kind = z.kind as usize;
            let dxc = (cx - z.x) as f32;
            let dyc = (cy - z.y) as f32;
            let dist = (dxc * dxc + dyc * dyc).sqrt();
            // turn towards the character, a little off to one side while far away so the crowd does not form a line
            let lane = z.lane * clampf((dist - 60.0) / 300.0, 0.0, 1.0);
            let want = atan2(-dxc, -dyc) + lane;
            let diff = wrap_angle(want - z.yaw);
            let max_turn = TURN_RATE * dt;
            z.yaw = wrap_angle(z.yaw + clampf(diff, -max_turn, max_turn));
            // the blow
            let mut in_reach = dist < KIND_RADIUS[kind] + ATTACK_REACH;
            // not through a wall or a floor: about the same level, and nothing between the chests (the dearest test last, for the
            // few that are near). One that is kept off is not in reach: it walks on. Without collision there are no walls.
            if in_reach && world.collide {
                let chest = [z.x, z.y, z.z + (CHEST * KIND_SCALE[kind]) as f64];
                in_reach = (pz - z.z).abs() < BLOW_RISE && world.sight_blocked(chest, [cx, cy, pz + (CHEST as f64)], &mut self.obs_scratch).is_none();
            }
            if in_reach && !over {
                if !z.engaged {
                    z.engaged = true;
                    z.windup = WINDUP;
                } else {
                    z.windup -= dt;
                    if z.windup <= 0.0 {
                        damage += KIND_DAMAGE[kind];
                        if self.hosted && rush::HARM[kind] > self.bite {
                            self.bite = rush::HARM[kind];
                            self.bite_from = [z.x, z.y, z.z];
                        }
                        z.windup += 1.0 / KIND_RATE[kind];
                    }
                }
            } else {
                z.engaged = false;
            }
            z.stagger = (z.stagger - dt).max(0.0);
            z.stagger_gap = (z.stagger_gap - dt).max(0.0);
            let mut sp = if self.hosted { rush::PACE[kind] as f32 } else { KIND_SPEED[kind] } * z.speed_mul;
            if z.wading {
                sp *= WADE_FACTOR;
            }
            if in_reach || z.stagger > 0.0 || z.beat > 0.0 {
                sp = 0.0;
            }
            if self.hosted {
                z.balk = (z.balk - dt).max(0.0);
                if z.beat > 0.0 {
                    z.beat -= dt;
                    z.attack_phase += dt / rush::BEATS_EVERY as f32;
                    z.attack_phase -= z.attack_phase.floor();
                    if z.beat <= 0.0 {
                        z.beat = 0.0;
                        z.stuck = rush::BEATS_AFTER; // (and again at once, if it is still in the way)
                    }
                }
            }
            let mut fx = -sin(z.yaw);
            let mut fy = -cos(z.yaw);
            if z.stuck > 0.2 && !in_reach && z.stagger <= 0.0 && (!self.hosted || z.balk > 0.0) {
                // steer around blocking obstacles smoothly
                let sx = -fy * z.side;
                let sy = fx * z.side;
                fx = fx * 0.35 + sx * 0.93;
                fy = fy * 0.35 + sy * 0.93;
            }
            let tvx = fx * sp + self.sepx[i];
            let tvy = fy * sp + self.sepy[i];
            z.vx += (tvx - z.vx) * blend;
            z.vy += (tvy - z.vy) * blend;
            let ox = z.x;
            let oy = z.y;
            z.x += (z.vx * dt) as f64;
            z.y += (z.vy * dt) as f64;
            let mut blocked = false;
            if world.collide && dt > 0.0 {
                // slide along buildings, trunks and rocks: pushed out, and the velocity becomes the motion that was left, so a crowd
                // running at a wall flows along it
                if world.collide_circle(&mut z.x, &mut z.y, KIND_RADIUS[kind] as f64 * 0.5, z.z, &mut self.obs_scratch) {
                    z.vx = ((z.x - ox) / (dt as f64)) as f32;
                    z.vy = ((z.y - oy) / (dt as f64)) as f32;
                    slid += 1;
                    blocked = true;
                }
            }
            if !in_reach && z.stagger <= 0.0 && sp > 1.0 {
                let moved = (((z.x - ox) * (z.x - ox) + (z.y - oy) * (z.y - oy)).sqrt()) as f32;
                if blocked || moved < sp * dt * 0.5 {
                    z.stuck += dt;
                    if z.stuck > 2.5 {
                        z.side = -z.side;
                        z.stuck = 0.25;
                    }
                } else {
                    z.stuck = 0.0;
                }
            } else {
                z.stuck = 0.0;
            }
            if self.hosted && blocked && z.stuck >= rush::BEATS_AFTER && z.balk <= 0.0 && z.beat <= 0.0 && dist > 1.0 {
                let at = [z.x, z.y, z.z + (CHEST * KIND_SCALE[kind]) as f64 * 0.8];
                self.beats.push(Beat { id: z.id, kind: z.kind, at: at, way: ((dxc / dist) as f64, (dyc / dist) as f64), radius: KIND_RADIUS[kind] as f64 });
            }
            // stand on the ground (wading waist deep in water, as the character does); easing steps up kerbs
            if let Some(g) = ground_at(world, z.x, z.y) {
                z.wading = g.0 < world.water(z.x, z.y) - 2.0;
                let mut target = g.1.max(world.water(z.x, z.y) - 25.0);
                // the floors, stairs and doorsteps of open houses, as for the figure
                if let Some(h) = world.house_surface(z.x, z.y, z.z) {
                    target = h;
                    z.wading = false;
                }
                z.z += (target - z.z) * ((30.0 * dt).min(1.0) as f64);
            }
            // the walk cycle runs at the pace the feet move at; the attack cycle at its own
            let speed = (z.vx * z.vx + z.vy * z.vy).sqrt();
            let scale = KIND_SCALE[kind];
            if kind == RUNNER {
                let rate = clampf(speed / (self.nat_jog * scale), 0.3, 2.6);
                z.phase += dt * rate / self.clips[rigdata::CLIP_JOG].duration();
            } else {
                let rate = clampf(speed / (self.nat_walk * scale), 0.3, 2.6);
                z.phase += dt * rate / self.clips[rigdata::CLIP_WALK].duration();
            }
            z.phase -= z.phase.floor();
            let walk = self.crowd_anim(&z, 0.0);
            let stepped = (((z.x - ox) * (z.x - ox) + (z.y - oy) * (z.y - oy)).sqrt()) as f32;
            z.gait += stepped / (zombie_pose::gait(&walk).stride * self.upm * scale);
            z.gait -= z.gait.floor();
            if z.engaged {
                z.attack_phase += dt * (KIND_RATE[kind] * 1.0);
                z.attack_phase -= z.attack_phase.floor();
            }
            self.zs[i] = z;
        }
        self.grid_dirty = true;
        self.slid = slid;
        if damage > 0.0 && self.stress == 0 && !self.safe && !self.hosted {
            self.hp -= damage;
            if self.hp <= 0.0 {
                self.hp = 0.0;
                self.state = STATE_OVERRUN;
            }
        }
    }

    fn rebuild_grid(&mut self, cx: f64, cy: f64) {
        let n = self.zs.len();
        let gx0 = cx - GRID_HALF;
        let gy0 = cy - GRID_HALF;
        for c in 0..(GRID * GRID + 1) {
            self.cell_start[c] = 0;
        }
        self.cell_of.clear();
        for i in 0..n {
            let fx = ((self.zs[i].x - gx0) / CELL).floor();
            let fy = ((self.zs[i].y - gy0) / CELL).floor();
            let mut cell = NO_CELL;
            if fx >= 0.0 && fy >= 0.0 && fx < (GRID as f64) && fy < (GRID as f64) {
                cell = (fy as u32) * (GRID as u32) + (fx as u32);
                self.cell_start[(cell as usize) + 1] += 1;
            }
            self.cell_of.push(cell);
        }
        for c in 0..(GRID * GRID) {
            self.cell_start[c + 1] += self.cell_start[c];
            self.cell_pos[c] = self.cell_start[c];
        }
        let placed = self.cell_start[GRID * GRID] as usize;
        self.cell_items.clear();
        for _k in 0..placed {
            self.cell_items.push(0);
        }
        for i in 0..n {
            let cell = self.cell_of[i];
            if cell != NO_CELL {
                let p = self.cell_pos[cell as usize];
                self.cell_items[p as usize] = i as u32;
                self.cell_pos[cell as usize] = p + 1;
            }
        }
        self.grid_dirty = false;
        self.grid_cx = cx;
        self.grid_cy = cy;
    }

    fn remove(&mut self, i: usize) {
        let last = self.zs.len() - 1;
        self.zs[i] = self.zs[last];
        self.zs.pop();
        self.grid_dirty = true;
    }

    // The automatic weapon: aims at the nearest zombie in range that can be seen and fires its shots for this frame.
    fn shoot(&mut self, world: &World, cx: f64, cy: f64, cz: f64, dt: f32) {
        let w = self.weapon;
        self.fire_cd -= dt;
        let mut shots = 0;
        while self.fire_cd <= 0.0 && shots < 3 {
            if !self.fire(world, cx, cy, cz, w) {
                self.fire_cd = 0.0;
                break;
            }
            self.fire_cd += 1.0 / WEAPON_RATE[w];
            shots += 1;
        }
    }

    // Is there a free line from the player's chest to zombie i's? Without collision there are no walls.
    fn in_sight(&mut self, world: &World, i: usize, cx: f64, cy: f64, cz: f64) -> bool {
        if !world.collide {
            return true;
        }
        let z = self.zs[i];
        let chest = [z.x, z.y, z.z + (CHEST * KIND_SCALE[z.kind as usize]) as f64];
        world.sight_blocked([cx, cy, cz + (CHEST as f64)], chest, &mut self.obs_scratch).is_none()
    }

    // The nearest zombie in range that can be seen: its distance squared and its index.
    // Uses the spatial grid (must be current for (cx, cy)).
    fn nearest_seen(&mut self, world: &World, cx: f64, cy: f64, cz: f64, range: f32) -> Option<(f32, usize)> {
        self.in_range.clear();
        let gx0 = cx - GRID_HALF;
        let gy0 = cy - GRID_HALF;
        let r = range as f64;
        let r2 = range * range;
        let cx_lo = (((cx - r - gx0) / CELL).floor() as i32).max(0);
        let cx_hi = (((cx + r - gx0) / CELL).floor() as i32).min((GRID as i32) - 1);
        let cy_lo = (((cy - r - gy0) / CELL).floor() as i32).max(0);
        let cy_hi = (((cy + r - gy0) / CELL).floor() as i32).min((GRID as i32) - 1);
        for gy in cy_lo..(cy_hi + 1) {
            let row = (gy as usize) * GRID;
            for gx in cx_lo..(cx_hi + 1) {
                let c = row + (gx as usize);
                let a = self.cell_start[c] as usize;
                let b = self.cell_start[c + 1] as usize;
                for k in a..b {
                    let i = self.cell_items[k] as usize;
                    let dx = (self.zs[i].x - cx) as f32;
                    let dy = (self.zs[i].y - cy) as f32;
                    let d2 = dx * dx + dy * dy;
                    if d2 < r2 {
                        self.in_range.push((d2, i));
                    }
                }
            }
        }
        // the sight test is the dear part: nearest first (lowest index on tie), until one passes
        while self.in_range.len() > 0 {
            let mut k = 0;
            for j in 1..self.in_range.len() {
                let cur = self.in_range[j];
                let best = self.in_range[k];
                if cur.0 < best.0 || (cur.0 == best.0 && cur.1 < best.1) {
                    k = j;
                }
            }
            let (d2, i) = self.in_range[k];
            if self.in_sight(world, i, cx, cy, cz) {
                return Some((d2, i));
            }
            let last = self.in_range.len() - 1;
            self.in_range[k] = self.in_range[last];
            self.in_range.pop();
        }
        None
    }

    // One shot at the nearest zombie in range that can be seen, hitscan: the ray goes on through up to `pierce` zombies, nearest
    // first, but not through a wall or a floor. False if there was nothing to shoot at.
    fn fire(&mut self, world: &World, cx: f64, cy: f64, cz: f64, w: usize) -> bool {
        let n = self.zs.len();
        let range = WEAPON_RANGE[w];
        if self.grid_dirty || self.grid_cx != cx || self.grid_cy != cy {
            self.rebuild_grid(cx, cy);
        }
        let (best_d2, best) = match self.nearest_seen(world, cx, cy, cz, range) {
            Some(x) => x,
            None => return false,
        };
        let d = best_d2.sqrt().max(0.001);
        let tx = ((self.zs[best].x - cx) as f32) / d;
        let ty = ((self.zs[best].y - cy) as f32) / d;
        // Gather candidate zombies from grid cells overlapping the ray swept by max zombie radius.
        let max_r = (KIND_RADIUS[BRUTE] as f64) + 1.0;
        let gx0 = cx - GRID_HALF;
        let gy0 = cy - GRID_HALF;
        let end_ry = (ty as f64) * (range as f64);
        let min_y = if end_ry < 0.0 { end_ry } else { 0.0 };
        let max_y = if end_ry > 0.0 { end_ry } else { 0.0 };
        let gy_lo = (((cy + min_y - max_r - gy0) / CELL).floor() as i32).max(0);
        let gy_hi = (((cy + max_y + max_r - gy0) / CELL).floor() as i32).min((GRID as i32) - 1);
        let dxf = tx as f64;
        let dyf = ty as f64;
        let rf = range as f64;
        self.in_range.clear();
        for gy in gy_lo..(gy_hi + 1) {
            let y0 = gy0 + (gy as f64) * CELL - cy - max_r;
            let y1 = y0 + CELL + 2.0 * max_r;
            // Clip ray segment [0, rf] against row band [y0, y1].
            let mut t0 = 0.0f64;
            let mut t1 = rf;
            if dyf > 1.0e-6 {
                let a = y0 / dyf;
                let b = y1 / dyf;
                if a > t0 { t0 = a; }
                if b < t1 { t1 = b; }
            } else if dyf < -1.0e-6 {
                let a = y1 / dyf;
                let b = y0 / dyf;
                if a > t0 { t0 = a; }
                if b < t1 { t1 = b; }
            } else if y0 > 0.0 || y1 < 0.0 {
                continue;
            }
            if t0 > t1 {
                continue;
            }
            let x_a = dxf * t0;
            let x_b = dxf * t1;
            let x_lo = (if x_a < x_b { x_a } else { x_b }) - max_r;
            let x_hi = (if x_a > x_b { x_a } else { x_b }) + max_r;
            let gx_lo = (((cx + x_lo - gx0) / CELL).floor() as i32).max(0);
            let gx_hi = (((cx + x_hi - gx0) / CELL).floor() as i32).min((GRID as i32) - 1);
            let row = (gy as usize) * GRID;
            for gx in gx_lo..(gx_hi + 1) {
                let c = row + (gx as usize);
                let a = self.cell_start[c] as usize;
                let b = self.cell_start[c + 1] as usize;
                for k in a..b {
                    let j = self.cell_items[k] as usize;
                    let rx = (self.zs[j].x - cx) as f32;
                    let ry = (self.zs[j].y - cy) as f32;
                    let t = rx * tx + ry * ty;
                    if t <= 0.0 || t > range {
                        continue;
                    }
                    let perp = (rx * ty - ry * tx).abs();
                    if perp < KIND_RADIUS[self.zs[j].kind as usize] {
                        self.in_range.push((t, j));
                    }
                }
            }
        }
        // the zombies the ray passes through, nearest first (lowest index on exact t tie)
        let mut hit: [usize; 2] = [n, n];
        let pierce = WEAPON_PIERCE[w];
        let cand_len = self.in_range.len();
        for slot in 0..pierce {
            let mut pick = n;
            let mut pick_t = range + 100.0;
            for m in 0..cand_len {
                let (t, j) = self.in_range[m];
                if j == hit[0] || j == hit[1] {
                    continue;
                }
                if t > pick_t || (t == pick_t && j >= pick) {
                    continue;
                }
                if j == best || self.in_sight(world, j, cx, cy, cz) {
                    pick = j;
                    pick_t = t;
                }
            }
            if pick == n {
                break;
            }
            hit[slot] = pick;
        }
        // damage, knockback, stagger
        let dmg = WEAPON_DAMAGE[w];
        let kb = (3.0 * dmg).min(150.0);
        let mut end_x = self.zs[best].x;
        let mut end_y = self.zs[best].y;
        let mut end_z = self.zs[best].z;
        let mut dead: [usize; 2] = [n, n];
        for slot in 0..2 {
            let j = hit[slot];
            if j == n {
                continue;
            }
            let mut z = self.zs[j];
            z.hp -= dmg;
            z.vx += tx * kb;
            z.vy += ty * kb;
            if z.stagger_gap <= 0.0 {
                z.stagger = STAGGER;
                z.stagger_gap = STAGGER_GAP;
            }
            end_x = z.x;
            end_y = z.y;
            end_z = z.z + ((PLAYER_HEIGHT * 0.55 * KIND_SCALE[z.kind as usize]) as f64);
            self.zs[j] = z;
            if z.hp <= 0.0 {
                dead[slot] = j;
            }
        }
        if self.tracers.len() < TRACER_CAP {
            self.tracers.push(Tracer { ax: cx, ay: cy, az: (cz as f32) + CHEST, bx: end_x, by: end_y, bz: end_z as f32, ttl: TRACER_LIFE });
        }
        // the dead: the higher index first, since removing one moves the last zombie into its place
        if dead[0] != n && dead[1] != n && dead[0] < dead[1] {
            let t = dead[0];
            dead[0] = dead[1];
            dead[1] = t;
        }
        for slot in 0..2 {
            let j = dead[slot];
            if j == n {
                continue;
            }
            self.kill(j);
        }
        true
    }

    // A zombie dies: a ghost to fall over for a moment, the kill, the XP and the level it may bring.
    fn kill(&mut self, i: usize) {
        let z = self.zs[i];
        if self.ghosts.len() < GHOST_CAP {
            let life = self.rng.range(0.4, 0.8);
            self.ghosts.push(Ghost { x: z.x, y: z.y, z: z.z, yaw: z.yaw, kind: z.kind, variant: z.variant, pose: (POSE_DEATH + ((z.id as usize) % DEATH_POSES)) as u16, t: 0.0, life: life, id: z.id });
        }
        self.remove(i);
        self.kills += 1;
        if self.hosted {
            self.fell.push((z.x, z.y, z.z, z.kind));
            return;
        }
        self.xp += KIND_XP[z.kind as usize];
        loop {
            let need = xp_needed(self.level);
            if self.xp < need {
                break;
            }
            self.xp -= need;
            self.level += 1;
        }
        self.weapon = weapon_for(self.level);
    }

    // Ghosts and tracers get older.
    fn age(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.ghosts.len() {
            self.ghosts[i].t += dt;
            if self.ghosts[i].t >= self.ghosts[i].life {
                let last = self.ghosts.len() - 1;
                self.ghosts[i] = self.ghosts[last];
                self.ghosts.pop();
            } else {
                i += 1;
            }
        }
        let mut k = 0;
        while k < self.tracers.len() {
            self.tracers[k].ttl -= dt;
            if self.tracers[k].ttl <= 0.0 {
                let last = self.tracers.len() - 1;
                self.tracers[k] = self.tracers[last];
                self.tracers.pop();
            } else {
                k += 1;
            }
        }
    }

    // ---- a run that rush.rs hosts ------------------------------------------------------------------------------------

    pub fn start_hosted(&mut self, world: &World, cx: f64, cy: f64, seed: u32) {
        self.start(world, cx, cy);
        self.hosted = true;
        self.side = None;
        self.rng = Rng::new(seed | 1);
    }

    // One step of it: they come, walk, bite and beat; what of that concerns others is left in `bite` and `beats`. `fell` is emptied by the host,
    // after what it does itself has killed some too.
    pub fn step_hosted(&mut self, world: &World, dt_in: f32, cx: f64, cy: f64, cz: f64) {
        let dt = dt_in.min(MAX_DT);
        self.bite = 0.0;
        self.beats.clear();
        self.time += dt;
        self.direct(world, cx, cy, dt);
        self.move_zombies(world, cx, cy, cz, dt);
        self.age(dt);
    }

    // One more, at a place the player does not see, else at the farthest that was tried.
    fn spawn_unseen(&mut self, world: &World, cx: f64, cy: f64) -> bool {
        let mut best: Option<(f64, f64, f64)> = None;
        for _t in 0..6 {
            let d = self.rng.range(HOSTED_MIN, HOSTED_MAX) as f64;
            let a = match self.side {
                Some(w) => w + self.rng.range(-WAVE_WIDE, WAVE_WIDE),
                None => self.rng.next_f32() * TWO_PI,
            };
            let x = cx + (cos(a) as f64) * d;
            let y = cy + (sin(a) as f64) * d;
            let g = match ground_at(world, x, y) {
                Some(g) if g.0 >= world.water(x, y) => g.1,
                _ => continue,
            };
            let from = match ground_at(world, cx, cy) {
                Some(f) => f.1 + 60.0,
                None => continue,
            };
            if world.sight_blocked([cx, cy, from], [x, y, g + CHEST as f64], &mut self.obs_scratch).is_some() {
                return self.spawn_at(world, x, y, cx, cy);
            }
            if best.map_or(true, |b| d > b.0) {
                best = Some((d, x, y));
            }
        }
        match best {
            Some((_d, x, y)) => self.spawn_at(world, x, y, cx, cy),
            None => false,
        }
    }

    // `many` at once from the way `side`, `brutes` of them brutes.
    pub fn send_wave(&mut self, world: &World, cx: f64, cy: f64, side: f32, many: usize, brutes: usize) {
        self.side = Some(side);
        for k in 0..many {
            if self.zs.len() >= self.horde_cap {
                break;
            }
            if self.spawn_unseen(world, cx, cy) && k < brutes {
                let last = self.zs.len() - 1;
                self.zs[last].kind = BRUTE as u8;
                self.zs[last].hp = KIND_HP[BRUTE] * rush::tougher(self.time as f64) as f32;
            }
        }
        self.side = None;
    }

    // What a beat came to: it broke something of it (then it stands and strikes), or that does not break (then it goes round).
    pub fn beaten(&mut self, id: u32, hit: bool) {
        for z in self.zs.iter_mut() {
            if z.id == id {
                if hit {
                    z.beat = rush::BEATS_EVERY as f32;
                    z.attack_phase = 0.0;
                } else {
                    z.balk = 1.5;
                }
                return;
            }
        }
    }

    // All who stand within `far` of (x, y).
    pub fn marks(&self, x: f64, y: f64, far: f64, out: &mut Vec<Mark>) {
        out.clear();
        for i in 0..self.zs.len() {
            let z = &self.zs[i];
            let k = z.kind as usize;
            if (z.x - x) * (z.x - x) + (z.y - y) * (z.y - y) < far * far {
                out.push(Mark { index: i, x: z.x, y: z.y, z: z.z, radius: KIND_RADIUS[k] as f64, scale: KIND_SCALE[k] as f64 });
            }
        }
    }

    // Takes `harm` from zombie i and pushes it along (px, py). It stays in the list until `reap`, so that the indices of a step hold.
    pub fn hurt(&mut self, i: usize, harm: f64, push: (f64, f64)) {
        if i >= self.zs.len() {
            return;
        }
        let z = &mut self.zs[i];
        z.hp -= harm as f32;
        let brute = z.kind as usize == BRUTE;
        let k = if brute { 0.3 } else { 1.0 };
        z.vx += (push.0 * k) as f32;
        z.vy += (push.1 * k) as f32;
        if z.stagger_gap <= 0.0 && !brute && (push.0 != 0.0 || push.1 != 0.0) {
            z.stagger = STAGGER;
            z.stagger_gap = STAGGER_GAP;
            z.beat = 0.0;
        }
    }

    // Those who have nothing left fall over.
    pub fn reap(&mut self) {
        let mut i = self.zs.len();
        while i > 0 {
            i -= 1;
            if self.zs[i].hp <= 0.0 {
                self.kill(i);
            }
        }
    }

    // The chest of the nearest one within `range` that is seen from (cx, cy, cz).
    pub fn target(&mut self, world: &World, cx: f64, cy: f64, cz: f64, range: f64) -> Option<[f64; 3]> {
        if self.grid_dirty || self.grid_cx != cx || self.grid_cy != cy {
            self.rebuild_grid(cx, cy);
        }
        let (_d, i) = self.nearest_seen(world, cx, cy, cz, range as f32)?;
        let z = &self.zs[i];
        Some([z.x, z.y, z.z + (CHEST * KIND_SCALE[z.kind as usize]) as f64])
    }

    // Where between `from` and `to` of (cx, cy) most of them stand within `wide`: the feet of the one in the middle, and how many.
    pub fn thickest(&mut self, cx: f64, cy: f64, from: f64, to: f64, wide: f64) -> Option<([f64; 3], usize)> {
        if self.grid_dirty || self.grid_cx != cx || self.grid_cy != cy {
            self.rebuild_grid(cx, cy);
        }
        let mut best: Option<([f64; 3], usize)> = None;
        let steps = (self.zs.len() / 48).max(1); // (a sample is enough of many)
        let reach = (wide / CELL).ceil() as i32;
        let mut i = 0;
        while i < self.zs.len() {
            let z = self.zs[i];
            let cell = self.cell_of[i];
            i += steps;
            let d = ((z.x - cx) * (z.x - cx) + (z.y - cy) * (z.y - cy)).sqrt();
            if d < from || d > to || cell == NO_CELL {
                continue;
            }
            let (gx, gy) = ((cell as usize % GRID) as i32, (cell as usize / GRID) as i32);
            let mut n = 0;
            for y in (gy - reach).max(0)..(gy + reach + 1).min(GRID as i32) {
                for x in (gx - reach).max(0)..(gx + reach + 1).min(GRID as i32) {
                    let c = y as usize * GRID + x as usize;
                    n += (self.cell_start[c + 1] - self.cell_start[c]) as usize;
                }
            }
            if best.map_or(true, |b| n > b.1) {
                best = Some(([z.x, z.y, z.z], n));
            }
        }
        best
    }

    // ---- the draw list ------------------------------------------------------------------------------------------------

    // Builds this frame's instances: every figure inside the view and the fog (`fog_end` is the distance past which
    // everything is fog colour; (ox, oy) is the renderer's origin in game units), sorted by bucket.
    pub fn prepare(&mut self, ox: f64, oy: f64, cull: &CullView, fog_end: f32) {
        self.figures.clear();
        if !self.on {
            self.lay_out(ox, oy, cull, fog_end);
            return;
        }
        let n = self.zs.len();
        for i in 0..n {
            let z = self.zs[i];
            let mut pose = walk_pose(z.kind as usize == RUNNER, z.phase);
            let mut lean = 0.0f32;
            if self.rich() {
                let attack = if z.engaged || z.beat > 0.0 { z.attack_phase } else { -1.0 };
                pose = zombie_pose::shared_index(&self.crowd_anim(&z, attack), z.id) as u16;
            } else if z.engaged || z.beat > 0.0 {
                pose = attack_pose(z.attack_phase);
                lean = attack_lean(z.attack_phase);
            } else if z.stagger > 0.0 {
                lean = -0.4 * z.stagger / STAGGER;
            }
            self.figures.push(Figure { x: z.x, y: z.y, z: z.z, yaw: z.yaw, lean: lean, kind: z.kind, variant: z.variant, pose: pose, id: z.id, doll: 0, own: 0, dress: people::DRESS_ANY, taken: 0 });
        }
        for g in 0..self.ghosts.len() {
            let h = self.ghosts[g];
            let pose = if self.rich() { h.pose - (POSE_DEATH as u16) + (zombie_pose::SHARED_DEATH as u16) } else { h.pose };
            self.figures.push(Figure { x: h.x, y: h.y, z: h.z, yaw: h.yaw, lean: death_lean(h.t / h.life), kind: h.kind, variant: h.variant, pose: pose, id: h.id, doll: 0, own: 0, dress: people::DRESS_ANY, taken: 0 });
        }
        self.lay_out(ox, oy, cull, fog_end);
    }

    // One of the onslaught's as zombie_pose.rs sees it; `attack` 0..1 through a swing, below 0 none.
    fn crowd_anim(&self, z: &Zombie, attack: f32) -> Anim {
        let mut a = Anim::none();
        let speed = (z.vx * z.vx + z.vy * z.vy).sqrt();
        a.phase = z.gait;
        a.moving = if speed > 8.0 { 1.0 } else { 0.0 };
        a.urge = 1.0;
        a.alert = 1.0;
        a.run = z.kind as usize == RUNNER;
        a.brute = z.kind as usize == BRUTE;
        a.clock = self.time + (z.id % 977) as f32 * 0.1;
        if attack >= 0.0 {
            a.moving = 0.0;
            if attack < 0.4 {
                a.cock = attack / 0.4;
            } else if attack < 0.55 {
                a.strike = (attack - 0.4) / 0.15;
                a.cock = 1.0 - a.strike;
                a.act = zombie_pose::ACT_LUNGE;
            } else {
                a.strike = (1.0 - attack) / 0.45;
                a.act = zombie_pose::ACT_RECOVER;
            }
        } else if z.stagger > 0.0 {
            a.hit(0.0, -1.0);
        }
        a
    }

    // The draw list of another game's figures, in place of prepare(): the same poses, buckets and instances. `dolls` are the ragdolls
    // among them, `tracers` the shots to draw this frame. Call only while the onslaught is off (stop() empties the list again).
    pub fn prepare_figures(&mut self, figures: &[Figure], dolls: &[Doll], tracers: &[Tracer], ox: f64, oy: f64, cull: &CullView, fog_end: f32) {
        self.figures.clear();
        for i in 0..figures.len() {
            self.figures.push(figures[i]);
        }
        self.tracers.clear();
        for i in 0..tracers.len() {
            self.tracers.push(tracers[i]);
        }
        for i in 0..dolls.len() {
            let slot = dolls[i].slot;
            let bones = if dolls[i].drawn.is_empty() { &dolls[i].bones } else { &dolls[i].drawn };
            if slot < DOLLS && !same_bones(&self.doll_bones[slot], bones) {
                self.doll_bones[slot].clear();
                for b in 0..bones.len() {
                    self.doll_bones[slot].push(bones[b]);
                }
                self.doll_stamp[slot] = self.doll_stamp[slot].wrapping_add(1).max(1);
            }
        }
        self.lay_out(ox, oy, cull, fog_end);
    }

    // The instances of `figures` that are in view, sorted by bucket.
    fn lay_out(&mut self, ox: f64, oy: f64, cull: &CullView, fog_end: f32) {
        self.stage.clear();
        self.drawn = 0;
        self.culled = 0;
        self.poses_used = 0;
        for i in 0..self.figures.len() {
            let f = self.figures[i];
            self.place(ox, oy, cull, fog_end, &f);
        }
        // sort by bucket (a counting sort, so equal buckets keep their order)
        let buckets = self.buckets();
        for b in 0..(BUCKETS + 1) {
            self.bucket_start[b] = 0;
        }
        let m = self.stage.len();
        for i in 0..m {
            self.bucket_start[(self.stage[i].bucket as usize) + 1] += 1;
        }
        for b in 0..buckets {
            if self.bucket_start[b + 1] > 0 {
                self.poses_used += 1;
            }
            self.bucket_start[b + 1] += self.bucket_start[b];
        }
        self.instances.clear();
        for _i in 0..m {
            self.instances.push(Instance { model: Mat4::IDENTITY, tint: Color::WHITE, bucket: 0, look: [0, 0, 0, 0] });
        }
        // fill each bucket from its start
        for b in 0..buckets {
            self.fill[b] = self.bucket_start[b];
        }
        for i in 0..m {
            let inst = self.stage[i];
            let b = inst.bucket as usize;
            self.instances[self.fill[b] as usize] = inst;
            self.fill[b] += 1;
        }
    }

    fn slot_wears(&mut self, slot: usize, mesh: usize) {
        if self.doll_mesh[slot] != mesh {
            self.doll_mesh[slot] = mesh;
            self.doll_stamp[slot] = self.doll_stamp[slot].wrapping_add(1).max(1);
        }
    }

    // Adds one figure to the stage if it is in view.
    fn place(&mut self, ox: f64, oy: f64, cull: &CullView, fog_end: f32, f: &Figure) {
        let kind = f.kind as usize;
        let pos = Vec3::new(((f.x - ox) * 0.01) as f32, (f.z * 0.01) as f32, ((f.y - oy) * 0.01) as f32);
        let scale = 0.01 * self.upm * KIND_SCALE[kind];
        if !cull.sphere_visible(pos, self.height * scale * 1.1, fog_end) {
            self.culled += 1;
            return;
        }
        self.drawn += 1;
        let d = pos - cull.camera_position();
        let lod = if !self.force_far && d.dot(d) < self.lod_dist * self.lod_dist { 0 } else { 1 };
        let mut mesh = lod;
        let mut look = [0u8; 4];
        let mut build = (1.0, 1.0);
        if !self.dressed.is_empty() {
            // the richer look: who this was, which figure and in what colours, and a build of their own (drawing only: nothing collides with it)
            let (bytes, wide, tall) = people::zombie_look(f.id, kind == BRUTE, kind == RUNNER);
            let figure = people::dead_figure(f.id, kind == BRUTE, kind == RUNNER, f.dress);
            look = people::bared(people::dead_look(bytes, figure), f.taken);
            mesh = figure * LODS + lod;
            build = (wide, tall);
        }
        let mut model = body_matrix(pos, f.yaw, f.lean, scale, build);
        let mut bucket = mesh * self.poses() + f.pose as usize;
        if f.own > 0 && (f.own as usize) <= zombie_pose::OWN_MAX && !self.doll_bones[DOLLS + f.own as usize - 1].is_empty() {
            let slot = DOLLS + f.own as usize - 1;
            bucket = self.shared_buckets() + slot;
            self.slot_wears(slot, mesh);
        }
        if f.doll > 0 && (f.doll as usize) <= DOLLS {
            // a ragdoll's bones have its turn, size and build in them, in game units
            let slot = f.doll as usize - 1;
            bucket = self.shared_buckets() + slot;
            model = Mat4::trs(pos, Quat::IDENTITY, 0.01);
            self.slot_wears(slot, mesh);
        }
        let kt = KIND_TINT[kind];
        let vt = VARIANT_TINT[f.variant as usize & 3];
        let tint = Color::rgb(((kt[0] as u32 * vt[0] as u32) / 255) as u8, ((kt[1] as u32 * vt[1] as u32) / 255) as u8, ((kt[2] as u32 * vt[2] as u32) / 255) as u8);
        self.stage.push(Instance { model: model, tint: tint, bucket: bucket as u16, look: look });
    }

    // ---- drawing with the software renderer ----------------------------------------------------------------------------

    // Draws the figures prepare() listed and the shots' tracers. Each bucket in use is skinned once into its PosedMesh and
    // drawn once per instance.
    pub fn draw(&mut self, r: &mut Renderer, ox: f64, oy: f64) {
        if !self.on && self.instances.is_empty() && self.tracers.is_empty() {
            return;
        }
        for b in 0..self.buckets() {
            let (a, e) = self.bucket_range(b);
            if a == e {
                continue;
            }
            let lod = self.bucket_lod(b);
            let shared = self.shared_buckets();
            let poses = self.poses();
            if b < shared && self.dressed.is_empty() {
                sample_bones(&self.skel, &self.clips, &mut self.scratch, &self.arm_axes, b % poses, &mut self.bones);
            } else if b < shared {
                rich_bones(&self.skel, &self.clips, &self.rig, &mut self.scratch, &mut self.tmp, b % poses, &mut self.bones);
            } else {
                self.bones.clear();
                for i in 0..self.doll_bones[b - shared].len() {
                    self.bones.push(self.doll_bones[b - shared][i]);
                }
            }
            self.meshes[lod].pose_into(&self.bones, &mut self.posed[b]);
            for i in a..e {
                r.draw_posed(&self.meshes[lod], &self.posed[b], &self.instances[i].model, self.instances[i].tint);
            }
        }
        for k in 0..self.tracers.len() {
            let t = self.tracers[k];
            let a = Vec3::new(((t.ax - ox) * 0.01) as f32, t.az * 0.01, ((t.ay - oy) * 0.01) as f32);
            let b = Vec3::new(((t.bx - ox) * 0.01) as f32, t.bz * 0.01, ((t.by - oy) * 0.01) as f32);
            let c = Color::rgb(255, 236, 140);
            r.draw_line_3d(a, b, c);
            r.draw_line_3d(a + Vec3::new(0.0, 0.004, 0.0), b + Vec3::new(0.0, 0.004, 0.0), c);
        }
    }

    // ---- HUD numbers -------------------------------------------------------------------------------------------------

    // The run time as minutes and seconds.
    pub fn clock(&self) -> (i32, i32) {
        let s = self.time as i32;
        (s / 60, s % 60)
    }

    pub fn weapon_label(&self) -> &'static str {
        WEAPON_NAME[self.weapon]
    }
}
