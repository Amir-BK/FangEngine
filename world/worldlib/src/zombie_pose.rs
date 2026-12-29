// zombie_pose - how a zombie of the richer look holds itself. Drawing only: nothing here is read by the rules or by Game::fingerprint.
//
// One function (`pose`) makes every pose from an `Anim`, a few numbers about what a zombie is doing. The shared poses that far ones are
// instances of are that function at set values (`shared_anim`); the near ones (survival) have their own `Anim` turned into bones every
// step, through a `Slot` that lets no bone turn faster than a limit, so that a change of what it does never snaps. `advance` moves an
// `Anim` on by one step.
//
// The legs are not a clip: each foot is put where a gait says and the leg reaches for it (two bones), so a planted foot goes back
// exactly as fast as the body goes forward (the gait's phase is the distance walked), with a limp, a dragged foot and uneven stances.
// The arms are aimed (the direction of the upper arm and of the forearm), the trunk and head bent. Model space: +Y up, the figure faces
// +Z, its left side is +X, metres.

use fang::anim::{Clip, Pose, Skeleton};
use fang::math::{atan2, cos, sin, Mat4, Quat, Vec3, PI, TWO_PI};

use crate::rigdata;

const SPINE: usize = 1; // the lowest of the three spine bones
const NECK: usize = 4;
const HEAD: usize = 5;
const ARM_L: usize = 7; // upper arm, then forearm and hand
const ARM_R: usize = 11;
const LEG_L: usize = 14; // thigh, then shin, foot and toe
const LEG_R: usize = 18;

pub const VARIANTS: usize = 5; // characters: which leg is bad, which arm hangs or clutches, head loll, ...
const RUN_VARIANTS: usize = 3;
const STROLL_POSES: usize = 12; // of one walk cycle, per variant
const SHAMBLE_POSES: usize = 20;
const RUN_POSES: usize = 16;
const IDLE_POSES: usize = 24; // of the IDLE_CYCLE seconds of standing about
const ATTACK_POSES: usize = 12; // winding up, lunging, coming back: four each
const ATTACK_STEP: usize = ATTACK_POSES / 3;
const BRUTE_SHAMBLE_POSES: usize = 20;
const BRUTE_ATTACK_POSES: usize = 12;
const DEATH_POSES: usize = 3;
pub const SHARED_STROLL: usize = 0;
pub const SHARED_SHAMBLE: usize = SHARED_STROLL + VARIANTS * STROLL_POSES;
pub const SHARED_RUN: usize = SHARED_SHAMBLE + VARIANTS * SHAMBLE_POSES;
pub const SHARED_IDLE: usize = SHARED_RUN + RUN_VARIANTS * RUN_POSES;
pub const SHARED_ATTACK: usize = SHARED_IDLE + VARIANTS * IDLE_POSES;
pub const SHARED_FLINCH: usize = SHARED_ATTACK + VARIANTS * ATTACK_POSES;
pub const SHARED_BRUTE_SHAMBLE: usize = SHARED_FLINCH + VARIANTS;
pub const SHARED_BRUTE_ATTACK: usize = SHARED_BRUTE_SHAMBLE + BRUTE_SHAMBLE_POSES;
pub const SHARED_DEATH: usize = SHARED_BRUTE_ATTACK + BRUTE_ATTACK_POSES;
pub const SHARED_POSES: usize = SHARED_DEATH + DEATH_POSES;
const IDLE_CYCLE: f32 = 8.4; // seconds the shared poses of standing about take (three things to do)
const BEHAVIOUR: f32 = 2.8; // seconds each thing one does while standing lasts

pub const OWN_MAX: usize = 32; // the most zombies with bones of their own
pub const OWN: usize = 24; // how many have them
pub const OWN_DIST: f64 = 900.0; // and how near they must be (game units); one that has its own keeps them a little farther
pub const OWN_KEEP: f64 = 150.0;

// The fastest a bone may turn (radians a second), so that no change of what a zombie does snaps. A gait never comes near these; a
// blow's arms must be down within its hit_delay (0.07 to 0.10 s), and a hit jerks the trunk at once.
pub const RATE_LEGS: f32 = 24.0;
pub const RATE_TRUNK: f32 = 10.0;
pub const RATE_ARMS: f32 = 14.0;
pub const RATE_ATTACK: f32 = 36.0;
pub const RATE_HIT: f32 = 36.0;
const RATE_ROOT: f32 = 2.4; // metres a second the hips may move

// ---- what a zombie is doing -----------------------------------------------------------------------------------------------

pub const ACT_FREE: u8 = 0;
pub const ACT_WINDUP: u8 = 1;
pub const ACT_LUNGE: u8 = 2;
pub const ACT_RECOVER: u8 = 3;

#[derive(Clone, Copy)]
pub struct Anim {
    pub live: bool,    // advanced at least once (the richer look is on): the figure is drawn from it
    pub phase: f32,    // of the gait, 0..1: the distance walked, in strides
    pub moving: f32,   // 0 stands .. 1 walks
    pub urge: f32,     // 0 strolls .. 1 comes on (shambles, or runs)
    pub run: bool,     // a feral: it runs where the others shamble
    pub brute: bool,   // a brute: wide gorilla stomp & two-handed overhead smash
    pub alert: f32,    // 0 unaware .. 1 after somebody, arms out
    pub cock: f32,     // arms back for a blow
    pub strike: f32,   // and down on it
    pub leap: f32,     // off the ground, in the middle of a lunge
    pub act: u8,       // ACT_*
    pub side: i8,      // which arm strikes: 1 left, -1 right, 0 both
    pub swings: u8,    // blows begun
    pub look: f32,     // head's turn to what it looks at, radians, + its left
    pub hit_age: f32,  // seconds since the last blow that landed on it
    pub hit_left: f32, // the way that blow pushes, in its own frame
    pub hit_front: f32,
    pub hit_head: bool,
    pub clock: f32,    // seconds, its own: what it does while it stands
    pub climb: f32,    // 0 .. 1 on a ladder,
    pub rise: f32,     // and how far up, in CLIMB_CYCLEs, 0..1
    pub seed: u32,
    pub x: f64,        // where it was at the last step
    pub y: f64,
}

const NO_HIT: f32 = 100.0;
pub const CLIMB_CYCLE: f64 = 40.0; // game units a climber rises while each hand and foot moves once

impl Anim {
    pub fn none() -> Anim {
        Anim { live: false, phase: 0.0, moving: 0.0, urge: 0.0, run: false, brute: false, alert: 0.0, cock: 0.0, strike: 0.0, leap: 0.0, act: ACT_FREE, side: 0, swings: 0, look: 0.0, hit_age: NO_HIT, hit_left: 0.0, hit_front: 0.0, hit_head: false, clock: 0.0, climb: 0.0, rise: 0.0, seed: 0, x: 0.0, y: 0.0 }
    }

    // A blow has landed, pushing along (left, front) of its own frame (a unit vector or nothing).
    pub fn hit(&mut self, left: f32, front: f32) {
        self.hit_age = 0.0;
        self.hit_left = left;
        self.hit_front = front;
        self.hit_head = !self.hit_head;
    }
}

pub fn variant_of(id: u32) -> usize {
    (id as usize) % VARIANTS
}

// What a step tells about one zombie.
pub struct Seen {
    pub dt: f32,
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub yaw: f32,
    pub run: bool,       // a feral
    pub brute: bool,     // a brute
    pub upm: f32,        // game units to a metre of its model, its build included
    pub after: bool,     // it knows of somebody and goes for them
    pub act: u8,
    pub act_t: f32,
    pub windup: f32,     // of its attack
    pub hit_delay: f32,
    pub recover: f32,
    pub door: f32,       // of a door it beats: 0 .. 1 towards the next blow; below 0 none
    pub to_x: f32,       // the way to the player (world)
    pub to_y: f32,
    pub age: f32,        // seconds of the life
    pub climb: Option<f64>, // on a ladder: its height
}

fn clamp01(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

pub fn smooth(v: f32) -> f32 {
    let u = clamp01(v);
    u * u * (3.0 - 2.0 * u)
}

fn towards(v: f32, want: f32, most: f32) -> f32 {
    v + (want - v).max(-most).min(most)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e3779b1) ^ b.wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h ^ (h >> 15)
}

// One step of one zombie's Anim.
pub fn advance(a: &mut Anim, s: &Seen) {
    let dt = s.dt;
    if !a.live {
        a.live = true;
        a.seed = hash(s.id, 7);
        a.phase = (a.seed % 1000) as f32 / 1000.0;
        a.x = s.x;
        a.y = s.y;
    }
    a.run = s.run;
    a.brute = s.brute;
    let dx = (s.x - a.x) as f32;
    let dy = (s.y - a.y) as f32;
    a.x = s.x;
    a.y = s.y;
    let mut gone = (dx * dx + dy * dy).sqrt();
    if gone > 30.0 {
        gone = 0.0; // put somewhere else, not walked there
    }
    let speed = if dt > 0.0 { gone / dt } else { 0.0 };
    // (the shoves of a crowd are no walk)
    let walks = s.act == ACT_FREE && speed > 6.0 && a.hit_age > 0.4;
    a.moving = towards(a.moving, if walks { 1.0 } else { 0.0 }, 5.0 * dt);
    if walks {
        a.urge = towards(a.urge, if speed > 45.0 { 1.0 } else { 0.0 }, 3.0 * dt);
        let stride = gait(a).stride;
        a.phase += gone / (stride * s.upm.max(1.0));
        a.phase -= a.phase.floor();
    }
    // a lunge goes faster than any legs: it leaves the ground
    let leaping = s.act == ACT_LUNGE && speed > 90.0;
    a.leap = towards(a.leap, if leaping { 1.0 } else { 0.0 }, if leaping { 14.0 * dt } else { 9.0 * dt });
    a.alert = towards(a.alert, if s.after { 1.0 } else { 0.0 }, if s.after { 1.4 * dt } else { 0.6 * dt });
    // the blow: arms back through the wind-up, down by the time it lands, back again while it recovers
    let mut cock = 0.0;
    let mut strike = 0.0;
    let mut fall = 3.0;
    if s.act == ACT_WINDUP {
        if a.act != ACT_WINDUP {
            a.swings = a.swings.wrapping_add(1);
            a.side = ((hash(a.seed, a.swings as u32) % 3) as i8) - 1;
        }
        cock = smooth(s.act_t / s.windup.max(0.01));
    } else if s.act == ACT_LUNGE {
        strike = smooth((s.act_t + dt) / s.hit_delay.max(0.01));
        cock = 1.0 - strike;
        fall = 40.0;
    } else if s.act == ACT_RECOVER {
        strike = 1.0 - smooth(s.act_t / s.recover.max(0.01));
        fall = 6.0;
    } else if s.door >= 0.0 {
        if a.door_begins() {
            a.swings = a.swings.wrapping_add(1);
            a.side = ((hash(a.seed, a.swings as u32) % 3) as i8) - 1;
        }
        let u = s.door;
        cock = if u < 0.8 { smooth(u / 0.8) } else { 1.0 - smooth((u - 0.8) / 0.2) };
        strike = smooth((u - 0.8) / 0.2);
        fall = 12.0;
    }
    a.act = if s.act != ACT_FREE { s.act } else if s.door >= 0.0 { ACT_WINDUP } else { ACT_FREE };
    a.cock = if cock >= a.cock { cock } else { towards(a.cock, cock, fall * dt) };
    a.strike = if strike >= a.strike { strike } else { towards(a.strike, strike, fall.min(6.0) * dt) };
    // the head goes to what it is after, ahead of the body
    let mut want = 0.0;
    if s.after {
        let left = -s.to_x * cos(s.yaw) + s.to_y * sin(s.yaw);
        let front = -s.to_x * sin(s.yaw) - s.to_y * cos(s.yaw);
        want = atan2(left, front);
        // behind it the angle leaps from one side to the other: keep to the side the head is on
        if want.abs() > 2.6 && a.look != 0.0 {
            want = want.abs() * if a.look > 0.0 { 1.0 } else { -1.0 };
        }
        want = want.max(-1.2).min(1.2);
    }
    a.look = towards(a.look, want, 7.0 * dt);
    a.climb = towards(a.climb, if s.climb.is_some() { 1.0 } else { 0.0 }, 5.0 * dt);
    if let Some(z) = s.climb {
        a.rise = (z / CLIMB_CYCLE - (z / CLIMB_CYCLE).floor()) as f32;
    }
    a.hit_age = (a.hit_age + dt).min(NO_HIT);
    a.clock = s.age + (a.seed % 977) as f32 * 0.1;
}

impl Anim {
    // Was it doing nothing with its arms (so that a blow on a door now begins)?
    fn door_begins(&self) -> bool {
        self.act == ACT_FREE && self.cock < 0.1
    }
}

// ---- the gait ----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Gait {
    pub stride: f32, // metres the body goes in one cycle
    pub duty: f32,   // the share of the cycle a foot stands
    lift: f32,
    crouch: f32,
    lean: f32,
}

const STROLL: Gait = Gait { stride: 0.8, duty: 0.68, lift: 0.07, crouch: 0.035, lean: 0.16 };
const SHAMBLE: Gait = Gait { stride: 1.7, duty: 0.46, lift: 0.17, crouch: 0.09, lean: 0.34 };
const RUN: Gait = Gait { stride: 2.6, duty: 0.29, lift: 0.32, crouch: 0.12, lean: 0.58 };
const BRUTE_GAIT: Gait = Gait { stride: 1.65, duty: 0.52, lift: 0.14, crouch: 0.14, lean: 0.38 };

pub fn gait(a: &Anim) -> Gait {
    let fast = if a.brute { BRUTE_GAIT } else if a.run { RUN } else { SHAMBLE };
    let t = smooth(a.urge);
    Gait { stride: mix(STROLL.stride, fast.stride, t), duty: mix(STROLL.duty, fast.duty, t), lift: mix(STROLL.lift, fast.lift, t), crouch: mix(STROLL.crouch, fast.crouch, t), lean: mix(STROLL.lean, fast.lean, t) }
}

// What sets one character apart.
#[derive(Clone, Copy)]
struct Traits {
    bad: f32,    // the bad leg: 1 the left, -1 the right
    limp: f32,   // how bad, 0..1
    drag: bool,  // the bad foot is dragged
    hang: f32,   // the arm that hangs broken: 1 left, -1 right, 0 neither
    clutch: f32, // the arm that clutches ribs/belly: 1 left, -1 right, 0 neither
    tilt: f32,   // the head to one side
    hunch: f32,
    arms: f32,   // how high it holds them out
}

const TRAITS: [Traits; VARIANTS] = [
    Traits { bad: 1.0, limp: 0.9, drag: true, hang: 0.0, clutch: 0.0, tilt: 0.34, hunch: 0.10, arms: 0.06 },
    Traits { bad: -1.0, limp: 0.65, drag: false, hang: 1.0, clutch: 0.0, tilt: -0.24, hunch: 0.24, arms: -0.10 },
    Traits { bad: -1.0, limp: 0.40, drag: false, hang: -1.0, clutch: 0.0, tilt: -0.42, hunch: 0.06, arms: 0.20 },
    Traits { bad: 1.0, limp: 0.55, drag: false, hang: 0.0, clutch: -1.0, tilt: 0.26, hunch: 0.26, arms: 0.10 },
    Traits { bad: -1.0, limp: 0.72, drag: true, hang: 0.0, clutch: 0.0, tilt: -0.34, hunch: 0.16, arms: 0.28 },
];

// ---- the rig's measures --------------------------------------------------------------------------------------------------------

pub struct Rig {
    base: Pose,          // standing at ease (the idle clip's first frame)
    foot: [Quat; 2],     // the feet's turn when they stand flat: left, right
    ankle: f32,          // and how high their joints are then
    thigh_len: f32,
    shin_len: f32,
}

impl Rig {
    pub fn new(skel: &Skeleton, clips: &[Clip]) -> Rig {
        let mut base = skel.rest_pose();
        clips[rigdata::CLIP_IDLE].sample(0.0, &mut base);
        let rest = skel.rest_pose();
        let l = bone_frame(skel, &rest, LEG_L + 2);
        let r = bone_frame(skel, &rest, LEG_R + 2);
        Rig { base: base, foot: [l.1, r.1], ankle: l.0.y, thigh_len: skel.rest_pos[LEG_L + 1].length(), shin_len: skel.rest_pos[LEG_L + 2].length() }
    }
}

// Where bone `i` is and how it is turned, in the model's space.
fn bone_frame(skel: &Skeleton, pose: &Pose, i: usize) -> (Vec3, Quat) {
    let mut path = [0usize; 12];
    let mut n = 0;
    let mut k = i as i32;
    while k >= 0 && n < 12 {
        path[n] = k as usize;
        n += 1;
        k = skel.parents[k as usize];
    }
    let mut p = pose.root;
    let mut q = pose.rot[path[n - 1]];
    let mut m = n - 1;
    while m > 0 {
        m -= 1;
        let j = path[m];
        p = p + q.rotate(skel.rest_pos[j]);
        q = q.mul(pose.rot[j]);
    }
    (p, q)
}

// The rotation that takes the unit vector a onto the unit vector b.
fn between(a: Vec3, b: Vec3) -> Quat {
    let d = a.dot(b);
    if d < -0.999 {
        let side = a.cross(Vec3::new(1.0, 0.0, 0.0));
        let side = if side.length() < 0.01 { a.cross(Vec3::new(0.0, 0.0, 1.0)) } else { side };
        return Quat::from_axis_angle(side.normalized(), PI);
    }
    let c = a.cross(b);
    Quat::new(c.x, c.y, c.z, 1.0 + d).normalized()
}

// Points bone `i`, whose parent is turned `parent`, so that its child `i + 1` lies along `dir`. Answers how the bone is turned now.
fn aim(skel: &Skeleton, pose: &mut Pose, i: usize, parent: Quat, dir: Vec3) -> Quat {
    let now = parent.mul(pose.rot[i]);
    let along = now.rotate(skel.rest_pos[i + 1].normalized());
    let new = between(along, dir.normalized()).mul(now).normalized();
    pose.rot[i] = parent.conjugate().mul(new);
    new
}

// Bends a bone of the trunk, whose own axes are the model's or nearly: forwards, round to its left, and to its right side.
fn bend(pose: &mut Pose, bone: usize, nod: f32, twist: f32, tilt: f32) {
    let x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), nod);
    let y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), twist);
    let z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), tilt);
    pose.rot[bone] = pose.rot[bone].mul(y.mul(z.mul(x)));
}

// Where a foot is in the gait: forward of the hip, above the floor, and whether it stands. `q` (0..1) is its own point of the cycle.
fn foot_path(g: &Gait, duty: f32, q: f32, lift: f32) -> (f32, f32) {
    let travel = g.stride * duty; // of the body over the foot while it stands
    if q < duty {
        (travel * 0.5 - g.stride * q, 0.0)
    } else {
        let u = (q - duty) / (1.0 - duty);
        (-travel * 0.5 + travel * smooth(u), lift * sin(PI * u))
    }
}

// Foot `k` (0 the left, 1 the right) of a character: the share of the cycle it stands, and where in its own cycle it is.
fn leg_time(g: &Gait, tr: &Traits, p: f32, k: usize) -> (f32, f32) {
    let s = if k == 0 { 1.0 } else { -1.0 };
    let duty = g.duty * if s == tr.bad { 1.0 - 0.2 * tr.limp } else { 1.0 + 0.12 * tr.limp };
    let mut q = p + if k == 0 { 0.0 } else { 0.5 + 0.05 * tr.limp * tr.bad };
    q -= q.floor();
    (duty, q)
}

// Does the gait have foot `k` on the ground (for the checks of sliding)?
pub fn planted(a: &Anim, variant: usize, k: usize) -> bool {
    let (duty, q) = leg_time(&gait(a), &TRAITS[variant % VARIANTS], a.phase - a.phase.floor(), k);
    q < duty
}

// The thing one does while standing, `t` seconds into its time of standing: what (0..5), how strongly, and how far through.
fn behaviour(seed: u32, t: f32) -> (u32, f32, f32) {
    let k = (t / BEHAVIOUR).floor();
    let u = t / BEHAVIOUR - k;
    let what = hash(seed, k as u32) % 5;
    let e = sin(PI * u);
    (what, e * e, u)
}

// ---- the pose ------------------------------------------------------------------------------------------------------------------

// The pose of `a`, into `out`. `tmp` is working space.
pub fn pose(rig: &Rig, skel: &Skeleton, clips: &[Clip], a: &Anim, variant: usize, out: &mut Pose, tmp: &mut Pose) {
    let tr = TRAITS[variant % VARIANTS];
    let g = gait(a);
    let m = smooth(a.moving);
    let still = 1.0 - m;
    let p = a.phase - a.phase.floor();
    let t = a.clock;
    out.copy_from(&rig.base);
    let alert = a.alert;
    let reach = smooth((alert - 0.25) / 0.75); // the body after the head
    let cock = a.cock;
    let strike = a.strike;

    // ---- what it does while it stands
    let calm = still * (1.0 - alert);
    let (what, how, u) = behaviour(a.seed, t);
    let how = how * calm;
    let look_round = if what == 0 { how * sin(TWO_PI * u) } else { 0.0 };
    let shift = if what == 1 { how } else { 0.0 };
    let step = if what == 2 { how } else { 0.0 };
    let twitch = if what == 3 { how * sin(TWO_PI * 7.0 * u).max(0.0) } else { 0.0 };
    let slump = if what == 4 { how } else { 0.0 };
    let turn_side = if hash(a.seed, (t / BEHAVIOUR) as u32 ^ 0x55) & 1 == 0 { 1.0 } else { -1.0 };
    // a sway and a breath that never stop
    let sway = still * sin(t * 2.1 + 0.4 * (a.seed % 7) as f32);
    let slow = still * sin(t * 1.35 + 1.0);

    // ---- the feet
    let mut foot_x = [0.0f32; 2];
    let mut foot_y = [0.0f32; 2];
    let mut foot_z = [0.0f32; 2];
    let mut pitch = [0.0f32; 2];
    let mut dip = 0.0; // how far the body is over the bad leg
    for k in 0..2 {
        let s = if k == 0 { 1.0 } else { -1.0 };
        let bad = s == tr.bad;
        let (duty, q) = leg_time(&g, &tr, p, k);
        let lift = if bad && tr.drag { g.lift * 0.2 } else { g.lift };
        let (z, y) = foot_path(&g, duty, q, lift);
        if bad && q < duty {
            dip = tr.limp * sin(PI * q / duty) * m;
        }
        let stand_z = if bad { -0.09 } else { 0.08 } + if step > 0.0 && k == (a.seed as usize & 1) { 0.3 * step } else { 0.0 };
        let stand_y = if step > 0.0 && k == (a.seed as usize & 1) { 0.09 * sin(PI * u).max(0.0) * sin(TWO_PI * u).abs() * calm } else { 0.0 };
        foot_x[k] = s * (0.11 + 0.035 * still + if a.brute { 0.075 } else { 0.0 });
        foot_y[k] = mix(stand_y, y, m);
        foot_z[k] = mix(stand_z, z, m);
        // toes down as a foot leaves the ground, and a dragged one scrapes on them
        pitch[k] = m * if q >= duty { 0.7 * sin(PI * (q - duty) / (1.0 - duty)) * if bad && tr.drag { 1.6 } else { 1.0 } } else { 0.0 };
    }
    // on a ladder the feet go up it by turns, the toes in to the wall
    let climb = smooth(a.climb);
    let rung = |k: usize| 0.5 - 0.5 * cos(TWO_PI * (a.rise + 0.5 * k as f32));
    if climb > 0.0 {
        for k in 0..2 {
            foot_x[k] = mix(foot_x[k], if k == 0 { 0.09 } else { -0.09 }, climb);
            foot_y[k] = mix(foot_y[k], 0.02 + 0.42 * rung(k), climb);
            foot_z[k] = mix(foot_z[k], 0.20, climb);
            pitch[k] *= 1.0 - climb;
        }
    }
    // a blow is a step into it; a lunge is off the ground, one leg thrown ahead and the other trailing
    let lead = if a.side < 0 { 1 } else { 0 };
    foot_z[lead] += 0.2 * strike * still;
    foot_y[lead] += 0.07 * sin(PI * strike) * still;
    let leap = a.leap;
    foot_z[lead] = mix(foot_z[lead], 0.42, leap);
    foot_y[lead] = mix(foot_y[lead], 0.17, leap);
    foot_z[1 - lead] = mix(foot_z[1 - lead], -0.45, leap);
    foot_y[1 - lead] = mix(foot_y[1 - lead], 0.15, leap);
    pitch[1 - lead] += 0.9 * leap;

    // ---- the hips: no higher than both legs reach from
    let knees = g.crouch * (0.4 + 0.6 * m) + 0.04 * alert * still + 0.07 * slump + 0.05 * strike + 0.02 * cock;
    let mut hips_x = 0.05 * sin(TWO_PI * p + 1.2) * m + 0.085 * sway + 0.13 * shift * turn_side + 0.03 * dip * tr.bad;
    let mut hips_z = out.root.z - 0.09 * cock + 0.16 * strike;
    if a.hit_age < 0.5 {
        let e = hit_envelope(a.hit_age);
        hips_x += 0.07 * e * a.hit_left;
        hips_z += 0.09 * e * a.hit_front;
    }
    let mut hips_y = skel.rest_pos[0].y - knees + 0.025 * m * sin(2.0 * TWO_PI * p) - 0.06 * dip + 0.008 * slow;
    let long = (rig.thigh_len + rig.shin_len) * 0.99;
    for k in 0..2 {
        let joint = skel.rest_pos[if k == 0 { LEG_L } else { LEG_R }];
        let dx = foot_x[k] - hips_x - joint.x;
        let dz = foot_z[k] - hips_z - joint.z;
        let most = rig.ankle + foot_y[k] + (long * long - dx * dx - dz * dz).max(0.04).sqrt() - joint.y;
        hips_y = hips_y.min(most);
    }
    out.root = Vec3::new(hips_x, hips_y, hips_z);
    let hips = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.12 * m * sin(TWO_PI * p) + 0.09 * sway + 0.45 * look_round).mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -0.08 * dip * tr.bad + 0.07 * sway));
    out.rot[0] = hips.mul(out.rot[0]);

    // ---- the legs
    let root_q = out.rot[0];
    for k in 0..2 {
        let thigh = if k == 0 { LEG_L } else { LEG_R };
        let s = if k == 0 { 1.0 } else { -1.0 };
        let joint = out.root + root_q.rotate(skel.rest_pos[thigh]);
        let want = Vec3::new(foot_x[k], rig.ankle + foot_y[k], foot_z[k]);
        let way = want - joint;
        let la = rig.thigh_len;
        let lb = rig.shin_len;
        let d = way.length().max((la - lb).abs() + 0.02).min(la + lb - 0.001);
        let along = way.normalized();
        let x = (la * la - lb * lb + d * d) / (2.0 * d);
        let h = (la * la - x * x).max(0.0).sqrt();
        let pole = Vec3::new(0.14 * s, 0.0, 1.0);
        let side = (pole - along * pole.dot(along)).normalized();
        let knee = joint + along * x + side * h;
        let upper = aim(skel, out, thigh, root_q, knee - joint);
        let lower = aim(skel, out, thigh + 1, upper, joint + along * d - knee);
        let out_toe = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.2 * s + if s == tr.bad { 0.3 * tr.limp * s } else { 0.0 });
        let flat = out_toe.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), pitch[k])).mul(rig.foot[k]);
        out.rot[thigh + 2] = lower.conjugate().mul(flat);
    }

    // ---- the trunk
    let brute_hunch = if a.brute { 0.20 } else { 0.0 };
    let lean = g.lean * m + (0.12 + tr.hunch + brute_hunch) * (1.0 - 0.3 * m) + 0.10 * reach * still + 0.5 * slump + if a.brute { -0.58 * cock + 0.85 * strike } else { -0.42 * cock + 0.62 * strike } + 0.11 * slow;
    let lean = mix(lean, 0.06, climb);
    let strike_twist = if a.brute { 0.0 } else { (a.side as f32) * (0.35 * cock - 0.3 * strike) };
    let twist = -0.16 * m * sin(TWO_PI * p) + 0.35 * look_round + 0.18 * slow + strike_twist + 0.16 * a.look * reach;
    let brute_roll = if a.brute { 0.11 * m * sin(TWO_PI * p) } else { 0.0 };
    let tilt = 0.13 * dip * tr.bad * -1.0 + 0.13 * sway - 0.12 * shift * turn_side + (0.05 * m * sin(TWO_PI * p + 0.7) + brute_roll) + 0.10 * twitch * turn_side;
    bend(out, SPINE, lean * 0.45, twist * 0.3, tilt * 0.4);
    bend(out, SPINE + 1, lean * 0.3, twist * 0.35, tilt * 0.3);
    bend(out, SPINE + 2, lean * 0.25, twist * 0.35, tilt * 0.3);

    // ---- the arms
    for k in 0..2 {
        let s = if k == 0 { 1.0 } else { -1.0 };
        let upper_bone = if k == 0 { ARM_L } else { ARM_R };
        let hangs = s == tr.hang && !a.brute;
        let clutches = s == tr.clutch && !a.brute && !a.run;
        let swing = m * sin(TWO_PI * p + if k == 0 { PI } else { 0.0 });
        let loll = sin(t * 1.7 + if k == 0 { 0.0 } else { 2.1 });
        // loose at its side (wider gorilla carriage for brutes)
        let out_w = if a.brute { 0.42 } else { 0.20 };
        let mut upper = Vec3::new(out_w * s, -1.0, 0.10 + (if a.run { 0.68 } else { 0.45 }) * swing + 0.28 * loll * still);
        let mut fore = Vec3::new(0.06 * s, -1.0, 0.35 + (if a.run { 0.75 } else { 0.55 }) * swing + 0.42 * loll * still + 1.4 * twitch);
        // clutching ribs/belly until lunging
        if clutches {
            upper = upper.lerp(Vec3::new(0.28 * s, -0.82, 0.48), 0.75);
            fore = fore.lerp(Vec3::new(-0.68 * s, -0.22, 0.72), 0.85);
        }
        // before it has seen anyone, one arm is often half up and groping
        let grope = if k == (a.seed as usize >> 1 & 1) && !hangs && !clutches { 0.55 + 0.45 * sin(t * 1.6) } else { 0.0 };
        fore = fore + Vec3::new(0.0, 0.7, 0.8) * grope;
        upper = upper + Vec3::new(0.0, 0.1, 0.35) * grope;
        // reaching for them: the hands bob with the gait and claw at the air
        let want = if hangs { 0.12 * reach } else if clutches { 0.25 * reach } else { reach };
        let claw = 0.16 * sin(t * 5.0 + 2.4 * s) + 0.14 * sin(TWO_PI * p * 2.0 + 1.5 * s) * m;
        let high = tr.arms + 0.09 * s * tr.bad;
        let out_upper = Vec3::new((if a.brute { 0.46 } else { 0.30 }) * s + 0.08 * s * loll, -0.55 + high + claw * 0.5, 0.95);
        let out_fore = Vec3::new(-0.10 * s, -0.12 + high + claw, 1.0);
        upper = upper.normalized().lerp(out_upper.normalized(), want);
        fore = fore.normalized().lerp(out_fore.normalized(), want);
        // hand over hand, each with the other side's foot
        if climb > 0.0 {
            let u = rung(1 - k);
            upper = upper.normalized().lerp(Vec3::new(0.22 * s, 0.15 + 0.75 * u, 0.75).normalized(), climb);
            fore = fore.normalized().lerp(Vec3::new(-0.05 * s, 1.0, 0.35).normalized(), climb);
        }
        // the blow (brutes raise both arms high overhead and slam them down together)
        if a.brute {
            let back = cock;
            upper = upper.lerp(Vec3::new(0.38 * s, 0.95, -0.20).normalized(), back);
            fore = fore.lerp(Vec3::new(-0.08 * s, 0.95, 0.28).normalized(), back);
            let down = strike;
            upper = upper.lerp(Vec3::new(0.20 * s, -0.65, 0.85).normalized(), down);
            fore = fore.lerp(Vec3::new(-0.18 * s, -0.82, 0.54).normalized(), down);
            let shoulder = bone_frame(skel, out, skel.parents[upper_bone] as usize).1;
            let top = aim(skel, out, upper_bone, shoulder, upper);
            aim(skel, out, upper_bone + 1, top, fore);
            out.rot[upper_bone + 2] = out.rot[upper_bone + 2].mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.4 * want + 0.65 * down - 0.5 * back));
        } else {
            let mine = if a.side == 0 || (a.side as f32) * s > 0.0 { 1.0 } else { 0.25 };
            let back = cock * mine;
            upper = upper.lerp(Vec3::new(0.85 * s, 0.22, -0.45).normalized(), back);
            fore = fore.lerp(Vec3::new(0.10 * s, 0.72, 0.60).normalized(), back);
            let down = strike * mine;
            upper = upper.lerp(Vec3::new(0.06 * s, -0.42, 0.9).normalized(), down);
            fore = fore.lerp(Vec3::new(-0.30 * s, -0.62, 0.72).normalized(), down);
            let shoulder = bone_frame(skel, out, skel.parents[upper_bone] as usize).1;
            let top = aim(skel, out, upper_bone, shoulder, upper);
            aim(skel, out, upper_bone + 1, top, fore);
            // the hands hang from the wrists, and claw when out
            out.rot[upper_bone + 2] = out.rot[upper_bone + 2].mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.35 * want + 0.5 * down - 0.4 * back));
        }
    }

    // ---- the head: to one side, up out of the hunch, on who it is after
    let seek = smooth(alert * 3.0);
    let feral_lift = if a.run { -0.22 * m } else { 0.0 };
    let nod = -0.55 * lean * (0.3 + 0.7 * seek) + 0.28 * (1.0 - seek) + 0.55 * slump + 0.26 * slow - 0.2 * strike + 0.1 * m * sin(2.0 * TWO_PI * p + 0.9) + feral_lift;
    let yaw = a.look * seek + 0.8 * look_round + 0.3 * sway - 0.5 * twist;
    let roll = tr.tilt * (1.0 - 0.5 * seek) + 0.3 * slow + 0.45 * twitch * turn_side + 0.06 * sin(TWO_PI * p) * m;
    bend(out, NECK, nod * 0.45, yaw * 0.4, roll * 0.4);
    bend(out, HEAD, nod * 0.55, yaw * 0.6, roll * 0.6);

    // ---- a blow that has just landed: the clip's flinch, and a turn away from where it came from
    if a.hit_age < 0.6 {
        let e = hit_envelope(a.hit_age);
        let clip = if a.hit_head { rigdata::CLIP_HIT_HEAD } else { rigdata::CLIP_HIT_CHEST };
        tmp.copy_from(&rig.base);
        clips[clip].sample_once(a.hit_age * 0.8, tmp);
        let mut mask = [0.0f32; rigdata::BONES];
        for b in SPINE..(HEAD + 1) {
            mask[b] = 0.7;
        }
        out.layer(tmp, &mask, e);
        let push = a.hit_left;
        bend(out, SPINE, 0.24 * e * a.hit_front, 0.38 * e * push, -0.20 * e * push);
        bend(out, SPINE + 2, 0.32 * e * a.hit_front, 0.46 * e * push, -0.24 * e * push);
        bend(out, HEAD, 0.68 * e * a.hit_front, 0.38 * e * push, -0.36 * e * push);
    }
    for i in 0..out.rot.len() {
        out.rot[i] = out.rot[i].normalized();
    }
}

// At once, then fading over the reel.
fn hit_envelope(age: f32) -> f32 {
    if age < 0.05 {
        0.6 + 8.0 * age
    } else {
        let u = clamp01(1.0 - (age - 0.05) / 0.5);
        u * u * (3.0 - 2.0 * u)
    }
}

// ---- the shared poses --------------------------------------------------------------------------------------------------------

// The Anim of shared pose `n` (below SHARED_DEATH; the dead have their own), and whose character it is.
pub fn shared_anim(n: usize) -> (Anim, usize) {
    let mut a = Anim::none();
    let v;
    if n < SHARED_IDLE {
        let (first, count, urge) = if n < SHARED_SHAMBLE {
            (SHARED_STROLL, STROLL_POSES, 0.0)
        } else if n < SHARED_RUN {
            (SHARED_SHAMBLE, SHAMBLE_POSES, 1.0)
        } else {
            (SHARED_RUN, RUN_POSES, 1.0)
        };
        v = (n - first) / count;
        a.phase = ((n - first) % count) as f32 / count as f32;
        a.moving = 1.0;
        a.urge = urge;
        a.alert = urge;
        a.run = n >= SHARED_RUN;
    } else if n < SHARED_ATTACK {
        v = (n - SHARED_IDLE) / IDLE_POSES;
        a.clock = ((n - SHARED_IDLE) % IDLE_POSES) as f32 * IDLE_CYCLE / IDLE_POSES as f32;
    } else if n < SHARED_FLINCH {
        v = (n - SHARED_ATTACK) / ATTACK_POSES;
        let i = (n - SHARED_ATTACK) % ATTACK_POSES;
        let u = (i % ATTACK_STEP + 1) as f32 / ATTACK_STEP as f32;
        a.alert = 1.0;
        if i < ATTACK_STEP {
            a.cock = u;
        } else if i < 2 * ATTACK_STEP {
            a.strike = u;
            a.cock = 1.0 - u;
        } else {
            a.strike = 1.0 - u * 0.8;
        }
        a.side = if v == 0 { 0 } else if v == 1 { -1 } else { 1 };
    } else if n < SHARED_BRUTE_SHAMBLE {
        v = (n - SHARED_FLINCH) % VARIANTS;
        a.alert = 1.0;
        a.hit(0.0, -1.0);
        a.hit_age = 0.08;
    } else if n < SHARED_BRUTE_ATTACK {
        v = 0;
        a.brute = true;
        a.phase = (n - SHARED_BRUTE_SHAMBLE) as f32 / BRUTE_SHAMBLE_POSES as f32;
        a.moving = 1.0;
        a.urge = 1.0;
        a.alert = 1.0;
    } else {
        v = 0;
        a.brute = true;
        let i = n - SHARED_BRUTE_ATTACK;
        let u = (i % ATTACK_STEP + 1) as f32 / ATTACK_STEP as f32;
        a.alert = 1.0;
        a.side = 0;
        if i < ATTACK_STEP {
            a.cock = u;
        } else if i < 2 * ATTACK_STEP {
            a.strike = u;
            a.cock = 1.0 - u;
        } else {
            a.strike = 1.0 - u * 0.8;
        }
    }
    a.seed = hash(v as u32, 7);
    (a, v)
}

// The shared pose nearest to what `a` does.
pub fn shared_index(a: &Anim, id: u32) -> usize {
    let v = variant_of(id);
    if a.hit_age < 0.3 {
        return SHARED_FLINCH + v;
    }
    if a.cock > 0.15 || a.strike > 0.15 {
        let part = if a.cock >= a.strike {
            (0, a.cock)
        } else if a.act == ACT_RECOVER || a.act == ACT_FREE {
            (2, (1.0 - a.strike) / 0.8)
        } else {
            (1, a.strike)
        };
        let i = ((part.1 * ATTACK_STEP as f32) as usize).min(ATTACK_STEP - 1);
        if a.brute {
            return SHARED_BRUTE_ATTACK + part.0 * ATTACK_STEP + i;
        }
        return SHARED_ATTACK + v * ATTACK_POSES + part.0 * ATTACK_STEP + i;
    }
    if a.moving > 0.5 {
        let p = a.phase - a.phase.floor();
        if a.brute {
            return SHARED_BRUTE_SHAMBLE + (p * BRUTE_SHAMBLE_POSES as f32 + 0.5) as usize % BRUTE_SHAMBLE_POSES;
        }
        let (first, count, variant) = if a.urge < 0.5 {
            (SHARED_STROLL, STROLL_POSES, v)
        } else if a.run {
            (SHARED_RUN, RUN_POSES, v % RUN_VARIANTS)
        } else {
            (SHARED_SHAMBLE, SHAMBLE_POSES, v)
        };
        return first + variant * count + (p * count as f32 + 0.5) as usize % count;
    }
    let c = a.clock / IDLE_CYCLE;
    SHARED_IDLE + v * IDLE_POSES + ((c - c.floor()) * IDLE_POSES as f32) as usize % IDLE_POSES
}

// ---- one of its own ----------------------------------------------------------------------------------------------------------

// The bones of one near zombie: what is shown of it, followed at a limited rate.
pub struct Slot {
    pub id: u32,
    pub used: bool,
    pub since: f32, // seconds since it was taken: at first it eases over from the shared pose
    pub going: f32, // seconds it has been on its way back to a shared pose (0: it stays)
    pub shown: Pose,
    pub bones: Vec<Mat4>, // model space
}

impl Slot {
    pub fn new(skel: &Skeleton) -> Slot {
        Slot { id: 0, used: false, since: 0.0, going: 0.0, shown: skel.rest_pose(), bones: Vec::new() }
    }
}

// How fast bone `b` may turn while its owner does what `a` says.
pub fn rate(a: &Anim, b: usize) -> f32 {
    if a.hit_age < 0.25 {
        return RATE_HIT;
    }
    if b >= LEG_L || b == 0 {
        RATE_LEGS
    } else if a.cock > 0.0 || a.strike > 0.0 {
        RATE_ATTACK
    } else if b >= 6 {
        RATE_ARMS
    } else {
        RATE_TRUNK
    }
}

// Moves what is shown towards `want`, each bone by no more than `ease` of its rate lets it in `dt`. Answers the widest turn that
// is left.
pub fn follow(shown: &mut Pose, want: &Pose, a: &Anim, dt: f32, ease: f32) -> f32 {
    let mut left = 0.0f32;
    for b in 0..shown.rot.len().min(want.rot.len()) {
        let most = rate(a, b) * ease * dt;
        let from = shown.rot[b];
        let to = want.rot[b];
        let d = from.dot(to).abs().min(1.0);
        let angle = 2.0 * atan2((1.0 - d * d).sqrt(), d);
        // (slerp: nlerp goes faster than its share in the middle of a wide turn)
        shown.rot[b] = if angle <= most { to } else { from.slerp(to, most / angle) };
        left = left.max(angle - most);
    }
    let way = want.root - shown.root;
    let far = way.length();
    let most = RATE_ROOT * dt;
    shown.root = if far <= most { want.root } else { shown.root + way * (most / far) };
    left
}
