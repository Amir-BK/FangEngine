// vault - on-foot jumping, low-obstacle/fence/window vaulting, and multi-phase procedural
// takeoff / apex / descent / hand-plant vault / landing compression animations.
//
// Model space: +Y up, +Z forward, +X the figure's left, metres.
// Rotation signs: +X leans forward (spine) / flexes knee back (shin) / points toe down (foot);
// -X lifts thigh forward / lifts arm forward / bends elbow forward;
// +Z leans right / lifts left arm out; -Z lifts right arm out.

use fang::anim::Pose;
use fang::math::{atan2, cos, sin, Quat, Vec3, PI};

use crate::character::{wrap_angle, Character, BODY_RADIUS, SWIM_DEPTH};
use crate::feet::SWIM_IN;
use crate::housewalk;
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_BOAT, KIND_BOX, KIND_CAMP, KIND_FENCE, KIND_LOG, KIND_ROCK};
use crate::reach::{self, Reach};
use crate::rigdata;
use crate::world::World;
use worldgen::civic;

const SPINE0: usize = 1;
const SPINE1: usize = 2;
const SPINE2: usize = 3;
const NECK: usize = 4;
const HEAD: usize = 5;
const ARM_L: [usize; 3] = [7, 8, 9];
const ARM_R: [usize; 3] = [11, 12, 13];
const LEGS: [[usize; 3]; 2] = [[14, 15, 16], [18, 19, 20]];

// Jump physics (game units; 1 m ~= 33.3 units)
pub const JUMP_VEL: f64 = 220.0;
pub const JUMP_VEL_SPRINT: f64 = 232.0;
pub const JUMP_GRAV: f64 = 640.0;
pub const JUMP_BUF: f32 = 0.14;
pub const AIR_STEER: f32 = 0.35;
pub const LAND_DURATION: f32 = 0.24;

// Vault geometry & timing
pub const VAULT_MIN_H: f64 = 16.0;
pub const VAULT_MAX_H: f64 = 52.0;
pub const VAULT_MAX_THICK: f64 = 48.0;
pub const VAULT_REACH: f64 = 48.0;
pub const HURDLE_MAX_H: f64 = 34.0;
pub const HURDLE_TIME: f32 = 0.50;
pub const HIGH_TIME: f32 = 0.62;
pub const WINDOW_TIME: f32 = 0.66;

// Stamina costs (survival)
pub const JUMP_STAMINA: f64 = 8.0;
pub const VAULT_STAMINA: f64 = 10.0;

#[derive(Clone, Copy, PartialEq)]
pub enum VaultKind {
    Hurdle,
    High,
    Window,
}

#[derive(Clone, Copy)]
pub struct VaultTarget {
    pub kind: VaultKind,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub obs_top: f64,
    pub hand_at: [f64; 3],
    pub edge_u: [f64; 2],
    pub yaw: f32,
    pub duration: f32,
}

pub struct VaultState {
    pub air: bool,
    pub vz: f64,
    pub peak_z: f64,
    pub air_t: f32,
    pub air_w: f32,
    pub lead_side: f32,
    pub vx: f64,
    pub vy: f64,
    pub jump_buf: f32,
    pub land_t: f32,
    pub land_strength: f32,

    pub active: Option<VaultTarget>,
    pub vault_t: f32,
    pub vault_p: f32,
    pub exit_speed: f32,
    pub window_driven: bool,

    pub prompt: Option<VaultTarget>,
}

impl VaultState {
    pub fn new() -> VaultState {
        VaultState {
            air: false,
            vz: 0.0,
            peak_z: 0.0,
            air_t: 0.0,
            air_w: 0.0,
            lead_side: 1.0,
            vx: 0.0,
            vy: 0.0,
            jump_buf: 0.0,
            land_t: 0.0,
            land_strength: 0.0,
            active: None,
            vault_t: 0.0,
            vault_p: 0.0,
            exit_speed: 0.0,
            window_driven: false,
            prompt: None,
        }
    }
}

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

fn pulse(t: f32, up: f32, hold: f32, down: f32) -> f32 {
    if t < 0.0 {
        0.0
    } else if t < up {
        smooth(t / up)
    } else if t < up + hold {
        1.0
    } else if t < up + hold + down {
        1.0 - smooth((t - up - hold) / down)
    } else {
        0.0
    }
}

fn towards(v: f32, goal: f32, rate: f32) -> f32 {
    v + (goal - v) * rate.max(0.0).min(1.0)
}

fn about_x(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), a)
}

fn about_y(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), a)
}

fn about_z(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), a)
}

fn clamp_reach(sh: Vec3, target: Vec3, min_d: f32, max_d: f32) -> Vec3 {
    let d = target - sh;
    let len = d.length();
    if len < 1.0e-4 {
        return sh + Vec3::new(0.0, -min_d, 0.0);
    }
    let clamped = len.max(min_d).min(max_d);
    sh + d * (clamped / len)
}

fn is_vaultable_kind(kind: u8) -> bool {
    kind == KIND_FENCE || kind == KIND_CAMP || kind == KIND_BLOCK || kind == KIND_LOG || kind == KIND_ROCK || kind == KIND_BOAT || kind == KIND_BOX
}

// Finds the nearest valid fence, camp prop, block, log, boat, low box/rock, or ground-floor open window ahead of `ch`.
pub fn find_vault(world: &World, ch: &Character, scratch: &mut Vec<Obstacle>) -> Option<VaultTarget> {
    let reach = VAULT_REACH + (ch.speed as f64) * 0.08;
    world.standing_near(ch.x, ch.y, reach + 44.0, scratch);
    if world.logs.any() {
        world.logs.obstacles(world, ch.x, ch.y, reach + 44.0, scratch);
    }
    let mut cands: Vec<Obstacle> = Vec::new();
    for k in 0..scratch.len() {
        let o = scratch[k];
        if is_vaultable_kind(o.kind) {
            cands.push(o);
        }
    }

    let fx = -(sin(ch.yaw) as f64);
    let fy = -(cos(ch.yaw) as f64);
    let mut best_dist = 1.0e12f64;
    let mut best: Option<VaultTarget> = None;

    for i in 0..cands.len() {
        let o = cands[i];
        let h = o.top - ch.z;
        if h < VAULT_MIN_H || h > VAULT_MAX_H {
            continue;
        }
        let dist: f64;
        let hand_at: [f64; 3];
        let edge_u: [f64; 2];
        let nx: f64;
        let ny: f64;
        let half_thick: f64;

        if o.is_box() {
            let dx = ch.x - o.x;
            let dy = ch.y - o.y;
            let lu = dx * o.ux + dy * o.uy;
            let lv = -dx * o.uy + dy * o.ux;
            let fu = fx * o.ux + fy * o.uy;
            let fv = -fx * o.uy + fy * o.ux;
            let (ht, half_width, along, across, f_across, edge, n_base) = if fv.abs() >= fu.abs() {
                (o.hv, o.hu, lu, lv, fv, (o.ux, o.uy), (-o.uy, o.ux))
            } else {
                (o.hu, o.hv, lv, lu, fu, (-o.uy, o.ux), (o.ux, o.uy))
            };
            half_thick = ht;
            if 2.0 * half_thick > VAULT_MAX_THICK || along.abs() > half_width + 6.0 {
                continue;
            }
            let sign = if across < 0.0 { 1.0 } else { -1.0 };
            if f_across * sign < 0.35 {
                continue;
            }
            dist = across.abs() - half_thick - BODY_RADIUS;
            if dist < -BODY_RADIUS || dist > reach {
                continue;
            }
            let limit = (half_width - 4.0).max(0.0);
            let clamped = along.max(-limit).min(limit);
            nx = n_base.0 * sign;
            ny = n_base.1 * sign;
            hand_at = [o.x + edge.0 * clamped, o.y + edge.1 * clamped, o.top];
            edge_u = [edge.0, edge.1];
        } else {
            half_thick = o.hu;
            if 2.0 * half_thick > VAULT_MAX_THICK {
                continue;
            }
            let vx = o.x - ch.x;
            let vy = o.y - ch.y;
            let center_d = (vx * vx + vy * vy).sqrt();
            if center_d < 1.0e-4 || center_d > reach + half_thick + BODY_RADIUS {
                continue;
            }
            if (vx * fx + vy * fy) / center_d < 0.45 {
                continue;
            }
            dist = center_d - half_thick - BODY_RADIUS;
            if dist < -BODY_RADIUS || dist > reach {
                continue;
            }
            hand_at = [o.x, o.y, o.top];
            edge_u = [-fy, fx];
            nx = fx;
            ny = fy;
        }

        if dist >= best_dist {
            continue;
        }
        let probes = [half_thick + BODY_RADIUS + 8.0, half_thick + BODY_RADIUS + 18.0, half_thick + BODY_RADIUS + 30.0];
        let mut land: Option<(f64, f64, f64)> = None;
        for step in probes {
            let to_x = hand_at[0] + nx * step;
            let to_y = hand_at[1] + ny * step;
            let to_z = world.house_surface(to_x, to_y, ch.z + 24.0).unwrap_or_else(|| world.footing(to_x, to_y));
            if to_z > ch.z + 32.0 {
                continue;
            }
            if world.sea && world.water(to_x, to_y) - to_z > SWIM_IN {
                continue;
            }
            let (mut tx, mut ty) = (to_x, to_y);
            if world.collide_solid(&mut tx, &mut ty, BODY_RADIUS - 1.0, to_z, scratch) {
                continue;
            }
            if world.sight_blocked([ch.x, ch.y, o.top + 18.0], [to_x, to_y, o.top + 46.0], scratch).is_some() {
                continue;
            }
            land = Some((to_x, to_y, to_z));
            break;
        }
        let (to_x, to_y, to_z) = match land {
            Some(l) => l,
            None => continue,
        };
        let kind = if h <= HURDLE_MAX_H || ch.speed > 170.0 {
            VaultKind::Hurdle
        } else {
            VaultKind::High
        };
        let duration = if kind == VaultKind::Hurdle { HURDLE_TIME } else { HIGH_TIME };
        let yaw = atan2(-(to_x - ch.x) as f32, -(to_y - ch.y) as f32);
        best_dist = dist;
        best = Some(VaultTarget {
            kind: kind,
            from: [ch.x, ch.y, ch.z],
            to: [to_x, to_y, to_z],
            obs_top: o.top,
            hand_at: hand_at,
            edge_u: edge_u,
            yaw: yaw,
            duration: duration,
        });
    }

    // Outside-to-inside ground-floor open window vault
    if world.houses && !world.indoors(ch.x, ch.y, ch.z + 30.0) {
        let ccx = (ch.x / 1000.0).floor() as i32;
        let ccy = (ch.y / 1000.0).floor() as i32;
        let win_reach = 52.0 + (ch.speed as f64) * 0.06;
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let open_len = world.slots[slot].open.len();
                for hi in 0..open_len {
                    let h = &world.slots[slot].open[hi];
                    if (h.cx - ch.x).abs() > h.reach || (h.cy - ch.y).abs() > h.reach || h.spec.civic == civic::POLICE {
                        continue;
                    }
                    let (a, f) = housewalk::to_local(&h.spec, ch.x, ch.y);
                    let fz = h.floor_z(0);
                    if (fz - ch.z).abs() > 36.0 {
                        continue;
                    }
                    for c in h.cuts.iter() {
                        if c.door || c.side < 0 || c.floor != 0 || world.boarded(&h.spec, c) {
                            continue;
                        }
                        let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                        if u < c.lo - 10.0 || u > c.hi + 10.0 {
                            continue;
                        }
                        let out = if c.side == 0 || c.side == 2 { -1.0 } else { 1.0 };
                        let face = if out < 0.0 { c.t0 } else { c.t1 };
                        let d = (v - face) * out;
                        if d < 0.0 || d > win_reach || d >= best_dist {
                            continue;
                        }
                        let mid = u.max(c.lo + BODY_RADIUS).min((c.hi - BODY_RADIUS).max(c.lo + BODY_RADIUS));
                        let sill_v = 0.5 * (c.t0 + c.t1);
                        let (ha, hf) = if c.along_i { (mid, sill_v) } else { (sill_v, mid) };
                        let (hx, hy) = housewalk::to_world(&h.spec, ha, hf);
                        let (vx, vy) = (hx - ch.x, hy - ch.y);
                        let vd = (vx * vx + vy * vy).sqrt().max(1.0e-4);
                        if (vx * fx + vy * fy) / vd < 0.35 {
                            continue;
                        }
                        let mut land: Option<(f64, f64)> = None;
                        for depth in [28.0, 42.0] {
                            let w = face - out * depth;
                            let (la, lf) = if c.along_i { (mid, w) } else { (w, mid) };
                            let (tx, ty) = housewalk::to_world(&h.spec, la, lf);
                            let (mut cx, mut cy) = (tx, ty);
                            if !world.collide_solid(&mut cx, &mut cy, BODY_RADIUS - 1.0, fz, scratch) {
                                land = Some((tx, ty));
                                break;
                            }
                        }
                        let (to_x, to_y) = match land {
                            Some(l) => l,
                            None => continue,
                        };
                        let (ea, ef) = if c.along_i { (1.0, 0.0) } else { (0.0, 1.0) };
                        let (ex0, ey0) = housewalk::to_world(&h.spec, 0.0, 0.0);
                        let (ex1, ey1) = housewalk::to_world(&h.spec, ea, ef);
                        let el = ((ex1 - ex0).powi(2) + (ey1 - ey0).powi(2)).sqrt().max(1.0e-4);
                        let yaw = atan2(-(to_x - ch.x) as f32, -(to_y - ch.y) as f32);
                        best_dist = d;
                        best = Some(VaultTarget {
                            kind: VaultKind::Window,
                            from: [ch.x, ch.y, ch.z],
                            to: [to_x, to_y, fz],
                            obs_top: fz + 24.0,
                            hand_at: [hx, hy, fz + 24.0],
                            edge_u: [(ex1 - ex0) / el, (ey1 - ey0) / el],
                            yaw: yaw,
                            duration: WINDOW_TIME,
                        });
                    }
                }
            }
        }
    }
    best
}

impl Character {
    pub fn airborne(&self) -> bool {
        self.vault.air
    }

    pub fn vaulting(&self) -> bool {
        self.vault.active.is_some()
    }

    pub fn queue_jump(&mut self) {
        self.vault.jump_buf = JUMP_BUF;
    }

    pub fn consume_jump_buf(&mut self, dt: f32) -> bool {
        if self.vault.jump_buf > 0.0 {
            self.vault.jump_buf = 0.0;
            return true;
        }
        let _ = dt;
        false
    }

    pub fn clear_jump_vault(&mut self) {
        self.vault.air = false;
        self.vault.vz = 0.0;
        self.vault.air_t = 0.0;
        self.vault.air_w = 0.0;
        self.vault.active = None;
        self.vault.vault_t = 0.0;
        self.vault.vault_p = 0.0;
        self.vault.window_driven = false;
        self.vault.jump_buf = 0.0;
        self.vault.land_t = 0.0;
        self.vault.land_strength = 0.0;
        self.vault.prompt = None;
    }

    pub fn vault_advance(&mut self, dt: f32) {
        if self.vault.air {
            self.vault.air_t += dt;
            self.vault.air_w = towards(self.vault.air_w, 1.0, 16.0 * dt);
            self.vault.jump_buf = (self.vault.jump_buf - dt).max(0.0);
        } else {
            self.vault.air_w = towards(self.vault.air_w, 0.0, 14.0 * dt);
            if self.vault.active.is_some() {
                self.vault.jump_buf = (self.vault.jump_buf - dt).max(0.0);
            }
        }
        if self.vault.land_t > 0.0 {
            self.vault.land_t += dt;
            if self.vault.land_t >= LAND_DURATION {
                self.vault.land_t = 0.0;
                self.vault.land_strength = 0.0;
            }
        }
    }

    pub fn start_jump(&mut self, sprint: bool, dir: Option<(f32, f32)>) {
        if self.speed > 35.0 {
            let course = self.yaw + self.aside;
            let boost = if sprint { 1.12 } else { 1.10 };
            let carry = ((self.speed as f64) * boost).min(325.0);
            self.vault.vx = -(sin(course) as f64) * carry;
            self.vault.vy = -(cos(course) as f64) * carry;
            self.speed = carry as f32;
        } else if let Some((dx, dy)) = dir {
            let carry = 75.0f64;
            self.vault.vx = (dx as f64) * carry;
            self.vault.vy = (dy as f64) * carry;
            self.yaw = atan2(-dx, -dy);
            self.speed = carry as f32;
        } else {
            self.vault.vx = 0.0;
            self.vault.vy = 0.0;
        }
        self.vault.vz = if sprint { JUMP_VEL_SPRINT } else { JUMP_VEL };
        self.vault.air = true;
        self.vault.air_t = 0.0;
        self.vault.peak_z = self.z;
        self.vault.land_t = 0.0;
        self.vault.land_strength = 0.0;
        self.vault.lead_side = if self.anim.phase() < 0.5 { 1.0 } else { -1.0 };
        self.sneaking = false;
        self.crouch = 0.0;
        self.invalidate_pose();
    }

    pub fn step_air(&mut self, dt: f32, dir: Option<(f32, f32)>, face: Option<f32>) {
        self.invalidate_pose();
        let old_vx = self.vault.vx;
        let old_vy = self.vault.vy;
        let old_speed = (old_vx * old_vx + old_vy * old_vy).sqrt();
        if let Some((dx, dy)) = dir {
            let cap = old_speed.max(165.0);
            let steer = (180.0 * AIR_STEER * dt) as f64;
            let mut nvx = old_vx + (dx as f64) * steer;
            let mut nvy = old_vy + (dy as f64) * steer;
            let nsp = (nvx * nvx + nvy * nvy).sqrt();
            if nsp > cap && nsp > 1.0e-6 {
                nvx = nvx / nsp * cap;
                nvy = nvy / nsp * cap;
            }
            self.vault.vx = nvx;
            self.vault.vy = nvy;
            let want_yaw = match face {
                Some(f) => f,
                None => atan2(-dx, -dy),
            };
            let diff = wrap_angle(want_yaw - self.yaw);
            let max_turn = 5.0 * dt;
            self.yaw = wrap_angle(self.yaw + (diff * (10.0 * dt).min(1.0)).max(-max_turn).min(max_turn));
        } else if let Some(f) = face {
            let diff = wrap_angle(f - self.yaw);
            let max_turn = 5.0 * dt;
            self.yaw = wrap_angle(self.yaw + (diff * (10.0 * dt).min(1.0)).max(-max_turn).min(max_turn));
        }
        self.x += self.vault.vx * (dt as f64);
        self.y += self.vault.vy * (dt as f64);
        self.speed = (self.vault.vx * self.vault.vx + self.vault.vy * self.vault.vy).sqrt() as f32;
    }

    pub fn step_jump_vertical(&mut self, dt: f32, world: &World, scratch: &mut Vec<Obstacle>) -> Option<f64> {
        let prev_z = self.z;
        let g_mul = if self.vault.vz.abs() < 48.0 {
            0.84
        } else if self.vault.vz < 0.0 {
            1.24
        } else {
            1.0
        };
        let next_vz = self.vault.vz - JUMP_GRAV * g_mul * (dt as f64);
        let mut next_z = prev_z + (self.vault.vz + next_vz) * 0.5 * (dt as f64);
        if self.vault.vz > 0.0
            && world.sight_blocked([self.x, self.y, prev_z + 50.0], [self.x, self.y, next_z + 54.0], scratch).is_some()
        {
            next_z = prev_z;
            self.vault.vz = 0.0;
        } else {
            self.vault.vz = next_vz;
        }
        if next_z > self.vault.peak_z {
            self.vault.peak_z = next_z;
        }
        let (g, lift) = world.base(self.x, self.y);
        let water = world.water(self.x, self.y);
        let house = world.house_surface(self.x, self.y, prev_z).or(if world.under(self.x, self.y, prev_z) { Some(prev_z) } else { None });
        let mut gz = (g + lift).max(water - if world.sea { SWIM_DEPTH } else { 25.0 });
        if let Some(h) = house {
            gz = h;
        }
        if next_z <= gz && self.vault.vz <= 0.0 {
            self.z = gz;
            self.ground(world);
            let fall_h = (self.vault.peak_z - self.z).max(0.0);
            self.speed = (self.vault.vx * self.vault.vx + self.vault.vy * self.vault.vy).sqrt() as f32;
            self.vault.air = false;
            self.vault.vz = 0.0;
            if !self.swimming {
                self.vault.land_t = 0.001;
                self.vault.land_strength = (0.35 + (fall_h as f32) / 110.0).min(1.0);
            }
            return Some(fall_h);
        }
        self.z = next_z;
        None
    }

    pub fn start_vault(&mut self, target: VaultTarget) {
        self.vault.active = Some(target);
        self.vault.vault_t = 0.0;
        self.vault.vault_p = 0.0;
        self.vault.window_driven = false;
        self.vault.exit_speed = self.speed.max(if target.kind == VaultKind::Hurdle { 145.0 } else { 75.0 });
        self.vault.air = false;
        self.vault.vz = 0.0;
        self.vault.land_t = 0.0;
        self.vault.land_strength = 0.0;
        self.sneaking = false;
        self.crouch = 0.0;
        self.aside = 0.0;
        self.legs = 0.0;
        self.invalidate_pose();
    }

    pub fn step_vault(&mut self, dt: f32, world: &World) -> Option<f32> {
        let v = match self.vault.active {
            Some(v) => v,
            None => return None,
        };
        self.vault.vault_t += dt;
        let p = (self.vault.vault_t / v.duration).min(1.0);
        self.vault.vault_p = p;
        let sm = smooth(p);
        let s = if v.kind == VaultKind::Hurdle { 0.30 * p + 0.70 * sm } else { sm };
        self.x = v.from[0] + (v.to[0] - v.from[0]) * (s as f64);
        self.y = v.from[1] + (v.to[1] - v.from[1]) * (s as f64);
        let peak = match v.kind {
            VaultKind::Hurdle => (v.obs_top - 10.0).max(v.from[2] + 8.0),
            VaultKind::High => (v.obs_top - 12.0).max(v.from[2] + 10.0),
            VaultKind::Window => (v.obs_top - 8.0).max(v.from[2] + 8.0),
        };
        let z = if p < 0.46 {
            let u = (p / 0.46) as f64;
            let e = 1.0 - (1.0 - u) * (1.0 - u);
            v.from[2] + (peak - v.from[2]) * e
        } else {
            let u = ((p - 0.46) / 0.54) as f64;
            let e = u * u;
            peak + (v.to[2] - peak) * e
        };
        self.z = z;
        let diff = wrap_angle(v.yaw - self.yaw);
        self.yaw = wrap_angle(self.yaw + diff * (12.0 * dt).min(1.0));
        self.speed = self.vault.exit_speed;
        self.invalidate_pose();

        if p >= 1.0 {
            self.vault.active = None;
            self.vault.vault_p = 0.0;
            self.vault.vault_t = 0.0;
            self.x = v.to[0];
            self.y = v.to[1];
            let was = v.to[2];
            self.ground(world);
            if was - self.z > 24.0 {
                self.z = was;
                self.drop = 40.0;
                return None;
            }
            let strength = if v.kind == VaultKind::Hurdle { 0.50 } else { 0.72 };
            if !self.swimming {
                self.vault.land_t = 0.001;
                self.vault.land_strength = strength;
            }
            return Some(strength);
        }
        None
    }

    // `sill`: where the hand goes, if that is known.
    pub fn begin_window_vault(&mut self, from: [f64; 3], to: [f64; 3], sill: Option<[f64; 3]>) {
        let dx = to[0] - from[0];
        let dy = to[1] - from[1];
        let d = (dx * dx + dy * dy).sqrt().max(1.0);
        let (ux, uy) = (dx / d, dy / d);
        let edge_u = [-uy, ux];
        let hand_at = sill.unwrap_or([from[0] + dx * 0.34, from[1] + dy * 0.34, from[2] + 24.0]);
        let yaw = atan2(-dx as f32, -dy as f32);
        self.vault.active = Some(VaultTarget {
            kind: VaultKind::Window,
            from: from,
            to: to,
            obs_top: hand_at[2],
            hand_at: hand_at,
            edge_u: edge_u,
            yaw: yaw,
            duration: WINDOW_TIME,
        });
        self.vault.vault_t = 0.0;
        self.vault.vault_p = 0.0;
        self.vault.window_driven = true;
        self.vault.exit_speed = self.speed.max(90.0);
        self.vault.air = false;
        self.vault.vz = 0.0;
        self.vault.land_t = 0.0;
        self.vault.land_strength = 0.0;
        self.sneaking = false;
        self.crouch = 0.0;
        self.aside = 0.0;
        self.legs = 0.0;
        self.yaw = yaw;
        self.invalidate_pose();
    }

    pub fn sync_window_vault(&mut self, p: f32) {
        if let Some(v) = self.vault.active {
            let pc = p.max(0.0).min(1.0);
            self.vault.vault_p = pc;
            self.vault.vault_t = pc * v.duration;
            self.yaw = v.yaw;
            self.invalidate_pose();
        }
    }

    pub fn finish_window_vault(&mut self, strength: f32) {
        self.vault.active = None;
        self.vault.vault_t = 0.0;
        self.vault.vault_p = 0.0;
        self.vault.window_driven = false;
        if !self.swimming {
            self.vault.land_t = 0.001;
            self.vault.land_strength = strength.max(0.0).min(1.0);
        }
        self.invalidate_pose();
    }

    pub(crate) fn land_envelope(&self) -> f32 {
        if self.vault.land_t <= 0.0 {
            return 0.0;
        }
        let u = (self.vault.land_t / LAND_DURATION).max(0.0).min(1.0);
        sin(u * PI) * (1.0 - 0.45 * u) * self.vault.land_strength
    }

    // Brief squat and forward absorb after landing (runs before ground-foot IK so knees bend naturally).
    pub(crate) fn apply_land_compression(&self, p: &mut Pose) {
        if self.airborne() || self.vaulting() || self.vault.land_t <= 0.0 || self.motion.dead {
            return;
        }
        let e = self.land_envelope();
        if e <= 0.001 {
            return;
        }
        let skel = &self.skel;
        let horiz_w = smooth(self.speed / 200.0);
        p.root.y -= (0.20 + 0.06 * horiz_w) * e;
        p.root.z += 0.08 * e * horiz_w;
        reach::turn(skel, p, SPINE0, about_x((0.18 + 0.10 * horiz_w) * e));
        reach::turn(skel, p, SPINE1, about_x(0.09 * e));
        reach::turn(skel, p, NECK, about_x((-0.20 - 0.08 * horiz_w) * e));
        let unarmed = if self.arms.on { (1.0 - self.arms.weight).max(0.0) } else { 1.0 };
        if unarmed > 0.01 {
            let aw = e * unarmed;
            reach::turn(skel, p, ARM_L[0], about_z(0.28 * aw).mul(about_x(0.16 * aw)));
            reach::turn(skel, p, ARM_R[0], about_z(-0.28 * aw).mul(about_x(0.16 * aw)));
            reach::turn(skel, p, ARM_L[1], about_x(-0.32 * aw));
            reach::turn(skel, p, ARM_R[1], about_x(-0.32 * aw));
        }
    }

    // Momentum-driven jump body pose (runs BEFORE reach::pose_arms so held weapons stay glued to both hands).
    pub(crate) fn apply_jump_body(&self, p: &mut Pose) {
        if self.motion.dead || self.vaulting() || self.vault.air_w <= 0.001 {
            return;
        }
        let skel = &self.skel;
        let unarmed = if self.arms.on { (1.0 - self.arms.weight).max(0.0) } else { 1.0 };
        let w = self.vault.air_w;
        let mut idle = Pose::new(rigdata::BONES);
        self.clips[rigdata::CLIP_IDLE].sample_once(0.0, &mut idle);
        let mut blended = Pose::new(rigdata::BONES);
        Pose::blend(p, &idle, w, &mut blended);
        p.copy_from(&blended);

        let horiz_w = smooth(self.speed / 200.0);
        let rise = (self.vault.vz as f32 / 210.0).max(-1.0).min(1.0);
        let up = rise.max(0.0);
        let down = (-rise).max(0.0);
        let apex = 1.0 - rise.abs();
        let ls = self.vault.lead_side;
        let (lead, trail) = if ls >= 0.0 { (0usize, 1usize) } else { (1usize, 0usize) };

        // Forward & vertical root impulse plus momentum-scaled pelvis/spine lean
        p.root.y += (0.06 * up + 0.04 * apex) * w;
        p.root.z += (0.07 * up + 0.10 * apex + 0.05 * down) * horiz_w * w;
        reach::turn(skel, p, 0, about_x((0.12 * up + 0.18 * apex + 0.10 * down) * horiz_w * w).mul(about_y(0.16 * ls * up * w)));
        reach::turn(skel, p, SPINE0, about_x((0.10 * up + 0.18 * apex + 0.18 * down) * (0.5 + 0.5 * horiz_w) * w));
        reach::turn(skel, p, SPINE2, about_y(-0.18 * ls * up * w).mul(about_x((-0.06 * up + 0.08 * apex) * w)));
        reach::turn(skel, p, NECK, about_x((-0.12 * up - 0.16 * apex - 0.14 * down) * w));

        // Explosive stride-through legs (lead drives high, trail trails behind & sweeps through)
        reach::turn(skel, p, LEGS[lead][0], about_x(((-0.88 - 0.26 * horiz_w) * up - 0.78 * apex - (0.48 + 0.16 * horiz_w) * down) * w));
        reach::turn(skel, p, LEGS[lead][1], about_x(((1.25 + 0.15 * horiz_w) * up + 1.28 * apex + 0.62 * down) * w));
        reach::turn(skel, p, LEGS[lead][2], about_x((0.24 * up + 0.16 * apex - 0.22 * down) * w));

        reach::turn(skel, p, LEGS[trail][0], about_x(((0.30 + 0.34 * horiz_w) * up - 0.24 * apex + 0.12 * horiz_w * down) * w));
        reach::turn(skel, p, LEGS[trail][1], about_x(((0.38 + 0.35 * horiz_w) * up + 1.12 * apex + 0.48 * down) * w));
        reach::turn(skel, p, LEGS[trail][2], about_x((0.48 * up + 0.24 * apex - 0.16 * down) * w));

        // Unarmed arms only (held weapon IK runs right after in reach::pose_arms)
        if unarmed > 0.01 {
            let wu = w * unarmed;
            if up > 0.01 {
                let (fwd_arm, back_arm, bside) = if ls > 0.0 { (ARM_R, ARM_L, 1.0) } else { (ARM_L, ARM_R, -1.0) };
                reach::turn(skel, p, fwd_arm[0], about_x((-0.88 - 0.18 * horiz_w) * up * wu));
                reach::turn(skel, p, fwd_arm[1], about_x(-0.84 * up * wu));
                reach::turn(skel, p, back_arm[0], about_x((0.46 + 0.16 * horiz_w) * up * wu).mul(about_z(0.28 * bside * up * wu)));
                reach::turn(skel, p, back_arm[1], about_x(-0.36 * up * wu));
            }
            let flare = apex + down;
            if flare > 0.01 {
                let out_z = (0.34 * apex + 0.46 * down) * wu;
                let fwd_x = -0.30 * flare * wu;
                let elbow = -0.56 * flare * wu;
                reach::turn(skel, p, ARM_L[0], about_z(out_z).mul(about_x(fwd_x)));
                reach::turn(skel, p, ARM_R[0], about_z(-out_z).mul(about_x(fwd_x)));
                reach::turn(skel, p, ARM_L[1], about_x(elbow));
                reach::turn(skel, p, ARM_R[1], about_x(elbow));
            }
        }
    }

    // Bold 3-beat procedural vault poses (runs AFTER reach::pose_arms; preserves right arm on 1-handed Hurdle/Window).
    pub(crate) fn apply_vault_pose(&self, p: &mut Pose) {
        if self.motion.dead {
            return;
        }
        let v = match self.vault.active {
            Some(v) => v,
            None => return,
        };
        let skel = &self.skel;
        let p_norm = self.vault.vault_p.max(0.0).min(1.0);
        let vw = smooth(self.vault.vault_t / 0.07) * (1.0 - smooth((p_norm - 0.90) / 0.10));
        if vw <= 0.001 {
            return;
        }
        let keep_right = self.arms.on && !self.arms.two && (v.kind == VaultKind::Hurdle || v.kind == VaultKind::Window);
        let saved_r = [p.rot[10], p.rot[11], p.rot[12], p.rot[13]];

        let mut idle = Pose::new(rigdata::BONES);
        self.clips[rigdata::CLIP_IDLE].sample_once(0.0, &mut idle);
        let mut blended = Pose::new(rigdata::BONES);
        Pose::blend(p, &idle, vw, &mut blended);
        p.copy_from(&blended);
        if keep_right {
            for k in 0..4 {
                p.rot[10 + k] = saved_r[k];
            }
        }

        let mid = sin(p_norm * PI) * vw;
        let hand_world = v.hand_at;
        let hand_m = self.to_model(hand_world[0], hand_world[1], hand_world[2]);
        let edge_world_m = {
            let b = self.to_model(hand_world[0] + v.edge_u[0] * 10.0, hand_world[1] + v.edge_u[1] * 10.0, hand_world[2]);
            let d = b - hand_m;
            let flat = Vec3::new(d.x, 0.0, d.z);
            if flat.length_sq() > 1.0e-6 { flat.normalized() } else { Vec3::new(1.0, 0.0, 0.0) }
        };

        match v.kind {
            VaultKind::Hurdle => {
                p.root.y += 0.16 * mid;
                reach::turn(skel, p, 0, about_x(0.42 * mid).mul(about_z(0.76 * mid)).mul(about_y(-0.34 * mid)));
                reach::turn(skel, p, SPINE0, about_x(0.32 * mid).mul(about_z(-0.32 * mid)));
                reach::turn(skel, p, SPINE2, about_x(0.16 * mid).mul(about_y(0.30 * mid)));
                reach::turn(skel, p, NECK, about_x(-0.46 * mid));
                // Strong lateral side-sweep hurdle legs
                reach::turn(skel, p, LEGS[0][0], about_x(-1.35 * mid).mul(about_z(-0.28 * mid)));
                reach::turn(skel, p, LEGS[0][1], about_x(1.55 * mid));
                reach::turn(skel, p, LEGS[0][2], about_x(0.26 * mid));
                reach::turn(skel, p, LEGS[1][0], about_x(-0.65 * mid).mul(about_z(-0.38 * mid)));
                reach::turn(skel, p, LEGS[1][1], about_x(1.18 * mid));
                reach::turn(skel, p, LEGS[1][2], about_x(0.38 * mid));

                // Left palm locked firmly onto rail
                let plant_w = pulse(p_norm, 0.08, 0.54, 0.22) * vw;
                if plant_w > 0.01 {
                    let sh_l = reach::bone_frame(skel, p, ARM_L[0]).0;
                    let target_l = clamp_reach(sh_l, hand_m, 0.18, 0.72);
                    let middle = reach::shoulders(skel, p);
                    reach::arm(
                        skel,
                        p,
                        ARM_L,
                        middle,
                        Reach {
                            grip: target_l - middle,
                            hand: Vec3::new(0.0, -0.35, 1.0),
                            pole: Vec3::new(0.45, 0.30, -1.0),
                            palm: Vec3::new(0.0, -1.0, 0.0),
                        },
                        plant_w,
                    );
                }
                if !keep_right {
                    reach::turn(skel, p, ARM_R[0], about_z(-0.85 * mid).mul(about_x(0.24 * mid)));
                    reach::turn(skel, p, ARM_R[1], about_x(-0.62 * mid));
                }
            }
            VaultKind::High => {
                p.root.y += 0.22 * mid;
                reach::turn(skel, p, 0, about_x(0.78 * mid));
                reach::turn(skel, p, SPINE0, about_x(0.44 * mid));
                reach::turn(skel, p, SPINE1, about_x(0.22 * mid));
                reach::turn(skel, p, SPINE2, about_x(0.14 * mid));
                reach::turn(skel, p, NECK, about_x(-0.68 * mid));
                reach::turn(skel, p, HEAD, about_x(-0.30 * mid));
                // Deep staggered kong knee tuck clearing between locked arms
                reach::turn(skel, p, LEGS[0][0], about_x(-1.55 * mid));
                reach::turn(skel, p, LEGS[0][1], about_x(1.85 * mid));
                reach::turn(skel, p, LEGS[0][2], about_x(0.32 * mid));
                reach::turn(skel, p, LEGS[1][0], about_x(-1.32 * mid));
                reach::turn(skel, p, LEGS[1][1], about_x(1.68 * mid));
                reach::turn(skel, p, LEGS[1][2], about_x(0.36 * mid));

                let plant_w = pulse(p_norm, 0.08, 0.56, 0.20) * vw;
                if plant_w > 0.01 {
                    let e = if edge_world_m.x >= 0.0 { edge_world_m } else { edge_world_m * -1.0 };
                    let sh_l = reach::bone_frame(skel, p, ARM_L[0]).0;
                    let sh_r = reach::bone_frame(skel, p, ARM_R[0]).0;
                    let tgt_l = clamp_reach(sh_l, hand_m + e * 0.22, 0.18, 0.72);
                    let tgt_r = clamp_reach(sh_r, hand_m - e * 0.22, 0.18, 0.72);
                    let middle = reach::shoulders(skel, p);
                    reach::arm(
                        skel,
                        p,
                        ARM_L,
                        middle,
                        Reach {
                            grip: tgt_l - middle,
                            hand: Vec3::new(0.0, -0.30, 1.0),
                            pole: Vec3::new(0.45, 0.35, -1.0),
                            palm: Vec3::new(0.0, -1.0, 0.0),
                        },
                        plant_w,
                    );
                    reach::arm(
                        skel,
                        p,
                        ARM_R,
                        middle,
                        Reach {
                            grip: tgt_r - middle,
                            hand: Vec3::new(0.0, -0.30, 1.0),
                            pole: Vec3::new(-0.45, 0.35, -1.0),
                            palm: Vec3::new(0.0, -1.0, 0.0),
                        },
                        plant_w,
                    );
                }
            }
            VaultKind::Window => {
                let drop_w = smooth((p_norm - 0.65) / 0.30) * vw;
                p.root.y += 0.12 * mid;
                reach::turn(skel, p, 0, about_x(0.40 * mid).mul(about_y(0.44 * mid)).mul(about_z(0.48 * mid)));
                reach::turn(skel, p, SPINE0, about_x(0.48 * mid));
                reach::turn(skel, p, SPINE2, about_x(0.34 * mid));
                reach::turn(skel, p, NECK, about_x(-0.50 * mid));
                reach::turn(skel, p, LEGS[0][0], about_x(-1.38 * mid - 0.22 * drop_w));
                reach::turn(skel, p, LEGS[0][1], about_x(1.66 * mid + 0.42 * drop_w));
                reach::turn(skel, p, LEGS[0][2], about_x(0.25 * mid));
                reach::turn(skel, p, LEGS[1][0], about_x(-0.72 * mid - 0.12 * drop_w).mul(about_z(-0.26 * mid)));
                reach::turn(skel, p, LEGS[1][1], about_x(1.30 * mid + 0.32 * drop_w));
                reach::turn(skel, p, LEGS[1][2], about_x(0.30 * mid));

                let plant_w = pulse(p_norm, 0.08, 0.48, 0.20) * vw;
                if plant_w > 0.01 {
                    let sh_l = reach::bone_frame(skel, p, ARM_L[0]).0;
                    let tgt_l = clamp_reach(sh_l, hand_m, 0.18, 0.72);
                    let middle = reach::shoulders(skel, p);
                    reach::arm(
                        skel,
                        p,
                        ARM_L,
                        middle,
                        Reach {
                            grip: tgt_l - middle,
                            hand: Vec3::new(0.0, -0.35, 1.0),
                            pole: Vec3::new(0.45, 0.30, -1.0),
                            palm: Vec3::new(0.0, -1.0, 0.0),
                        },
                        plant_w,
                    );
                }
                if !keep_right {
                    reach::turn(skel, p, ARM_R[0], about_z(-0.62 * (mid * 0.5 + drop_w * 0.8)));
                    reach::turn(skel, p, ARM_R[1], about_x(-0.48 * (mid * 0.5 + drop_w * 0.6)));
                }
            }
        }
    }
}

// Helper for pose sheets: drives a synthetic jump/vault moment with deterministic timing.
pub fn pose_sheet_state(ch: &mut Character, kind: &str, p_norm: f32) {
    ch.clear_jump_vault();
    ch.x = 0.0;
    ch.y = 0.0;
    ch.z = 0.0;
    ch.yaw = 0.0;
    ch.speed = 185.0;
    ch.motion.survival = true;
    let p = p_norm.max(0.0).min(1.0);
    if kind == "jump" {
        if p < 0.85 {
            let u = p / 0.85;
            let uf = u as f64;
            ch.vault.air = true;
            ch.vault.air_w = 1.0;
            ch.vault.air_t = u * 0.67;
            ch.vault.vz = (1.0 - 2.0 * uf) * 190.0;
            ch.vault.lead_side = 1.0;
            ch.z = 4.0 * uf * (1.0 - uf) * 35.0;
        } else {
            let u = (p - 0.85) / 0.15;
            ch.vault.land_t = 0.001 + u * (LAND_DURATION * 0.65);
            ch.vault.land_strength = 0.80;
        }
        return;
    }
    let (vk, obs_h, dur) = if kind == "hurdle" {
        (VaultKind::Hurdle, 30.0, HURDLE_TIME)
    } else if kind == "window" {
        (VaultKind::Window, 24.0, WINDOW_TIME)
    } else {
        (VaultKind::High, 42.0, HIGH_TIME)
    };
    let from = [0.0, 26.0, 0.0];
    let to = [0.0, -26.0, 0.0];
    let hand_at = [0.0, 0.0, obs_h];
    ch.vault.active = Some(VaultTarget {
        kind: vk,
        from: from,
        to: to,
        obs_top: obs_h,
        hand_at: hand_at,
        edge_u: [1.0, 0.0],
        yaw: 0.0,
        duration: dur,
    });
    ch.vault.vault_p = p;
    ch.vault.vault_t = p * dur;
    let s = smooth(p);
    let hs = if vk == VaultKind::Hurdle { 0.30 * p + 0.70 * s } else { s };
    ch.x = from[0] + (to[0] - from[0]) * (hs as f64);
    ch.y = from[1] + (to[1] - from[1]) * (hs as f64);
    let peak = match vk {
        VaultKind::Hurdle => obs_h - 10.0,
        VaultKind::High => obs_h - 12.0,
        VaultKind::Window => obs_h - 8.0,
    };
    ch.z = if p < 0.46 {
        let u = (p / 0.46) as f64;
        peak * (1.0 - (1.0 - u) * (1.0 - u))
    } else {
        let u = ((p - 0.46) / 0.54) as f64;
        peak * (1.0 - u * u)
    };
}
