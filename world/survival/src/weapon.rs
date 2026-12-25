// weapon - fists, clubs, blades and guns: their numbers and the pure rules of swinging, shooting and loading. Ported from
// ZombieGame's public/weapons.js, attack-rules.js, recoil.js, vertical-aim.js and the bullet of sim/weapons.js (stepBullet);
// compared with them by tools/golden/survival-fight.mjs. Owner: the fight slice.

use fang::math::cos;

use crate::item::{self, ItemId};

pub const FISTS: u8 = 0;
pub const BAT: u8 = 1;
pub const KNIFE: u8 = 2;
pub const HATCHET: u8 = 3;
pub const PISTOL: u8 = 4;
pub const SHOTGUN: u8 = 5;
pub const RIFLE: u8 = 6;
pub const MOSIN: u8 = 7;
pub const GARAND: u8 = 8;
pub const WINCHESTER: u8 = 9;
pub const SMG: u8 = 10;
pub const NAIL_BAT: u8 = 11;
pub const SPEAR: u8 = 12;
pub const AK: u8 = 13;
pub const CARBINE: u8 = 14;
pub const REVOLVER: u8 = 15;
pub const SAWN_OFF: u8 = 16;
pub const CROSSBOW: u8 = 17;
pub const MACHETE: u8 = 18;
pub const FIRE_AXE: u8 = 19;
pub const CROWBAR: u8 = 20;
pub const SLEDGE: u8 = 21;
pub const COUNT: usize = 22;

pub fn classic(w: u8) -> bool {
    w == MOSIN || w == GARAND || w == WINCHESTER
}

// One pull of the trigger is one shot, however long it is held (docs/design/arms.md).
pub fn one_pull(w: u8) -> bool {
    classic(w) || w == REVOLVER || w == SAWN_OFF || w == CROSSBOW
}

pub const BULLET_SPEED: f64 = 1100.0; // a gun's range is BULLET_SPEED * its life
pub const BULLET_TICK: f64 = 1.0 / 30.0; // a bullet is followed in the original's server ticks
pub const DRY_WAIT: f64 = 0.4; // between two clicks of an empty gun

// what a shot meets, by height (vertical-aim.js)
pub const FIGURE_HEIGHT: f64 = 60.0; // times the kind's scale
pub const HEAD_BAND: f64 = 8.8; // the top of it that is head, times the scale
pub const HEADSHOT_MULT: f64 = 2.5; // and a vest does not count against it
pub const EYE_HEIGHT: f64 = 54.0;
pub const AIM_FROM_REACH: f64 = 48.0; // a shot starts on the cross-hair ray beside the shooter, no farther than this ...
pub const AIM_FROM_TOP: f64 = 120.0; // ... and no higher above its feet; else at the eye

pub const ZONE_UNDER: u8 = 0;
pub const ZONE_OVER: u8 = 1;
pub const ZONE_HEAD: u8 = 2;
pub const ZONE_BODY: u8 = 3;

pub const HIT_SLACK: f64 = 3.0; // a bullet's own radius
pub const POINT_BLANK_REACH: f64 = 12.0; // beyond the two radii: a zombie touching the shooter takes the bullet ...
pub const POINT_BLANK_COS: f64 = 0.7071067811865476; // ... within 45 degrees of its way
pub const PLAYER_RADIUS: f64 = 17.0; // the original's, for the point-blank rule only

pub const KNOCK: f64 = 9.0; // game units a bullet pushes a zombie back, ...
pub const KNOCK_BRUTE: f64 = 3.0; // ... and a brute

// recoil.js: the spread blooms with each shot and comes back
pub const BLOOM_BASE: f64 = 0.02;
pub const BLOOM_STEP: f64 = 0.015;
pub const BLOOM_MAX: f64 = 0.18;
pub const BLOOM_RECOVER: f64 = 0.4; // seconds from the most to the base
pub const BLOOM_GRACE: f64 = 0.15; // nothing comes back this soon after a shot

// Ours, not the original's, which spreads only the rifle from the hip and the automatic weapons in a burst: how much wider a
// gun shoots from the hip, walking and sprinting, and what aiming takes off the last two and the bloom. Aimed, standing and
// rested, every gun is exactly the original's.
pub const HIP_SPREAD: f64 = 0.02; // a gun with no hip spread of its own
pub const MOVE_SPREAD: f64 = 0.04;
pub const SPRINT_SPREAD: f64 = 0.10;
pub const AIM_STEADY: f64 = 0.5;

#[derive(Clone, Copy)]
pub struct WeaponDef {
    pub name: &'static str,
    pub gun: bool,
    pub damage: f64,   // per blow or pellet
    pub reach: f64,    // melee reach, or the bullet's range
    pub arc: f64,      // melee: half the angle of the blow, radians
    pub cooldown: f64, // between two blows or shots
    pub stamina: f64,  // melee: times needs::SWING_COST
    pub stagger: f64,  // seconds a hit stops the zombie (a bullet: none)
    pub push: f64,     // game units a hit pushes it back
    pub magazine: u16, // 0 for melee
    pub reload: f64,   // seconds
    pub pellets: u8,
    pub spread: f64,     // radians each side, the pellets fanned over it
    pub hip_spread: f64, // random spread when not aiming
    pub noise: f64,      // times senses::NOISE_SHOT
    pub ammo: ItemId,    // item::COUNT as ItemId for melee (no ammunition)
}

const NO_AMMO: ItemId = item::COUNT as ItemId;

fn melee(name: &'static str, damage: f64, reach: f64, arc: f64, cooldown: f64, stamina: f64, stagger: f64, push: f64) -> WeaponDef {
    WeaponDef { name: name, gun: false, damage: damage, reach: reach, arc: arc, cooldown: cooldown, stamina: stamina, stagger: stagger, push: push, magazine: 0, reload: 0.0, pellets: 0, spread: 0.0, hip_spread: 0.0, noise: 0.0, ammo: NO_AMMO }
}

fn gun(name: &'static str, damage: f64, life: f64, cooldown: f64, magazine: u16, reload: f64, pellets: u8, spread: f64, hip_spread: f64, noise: f64, ammo: ItemId) -> WeaponDef {
    WeaponDef { name: name, gun: true, damage: damage, reach: BULLET_SPEED * life, arc: 0.0, cooldown: cooldown, stamina: 0.0, stagger: 0.0, push: KNOCK, magazine: magazine, reload: reload, pellets: pellets, spread: spread, hip_spread: hip_spread, noise: noise, ammo: ammo }
}

const PI: f64 = 3.141592653589793;

// The numbers of a weapon (anything that is not one of the constants above: the rifle).
pub fn def(w: u8) -> WeaponDef {
    match w {
        FISTS => melee("fists", 0.7, 75.0, PI / 3.0, 0.65, 1.0, 0.35, 20.0),
        BAT => melee("bat", 1.1, 93.75, PI * 5.0 / 12.0, 0.8, 1.3, 0.35, 20.0),
        KNIFE => melee("knife", 1.0, 62.0, PI / 3.0, 0.5, 0.8, 0.2, 8.0),
        HATCHET => melee("hatchet", 0.9, 80.0, PI / 3.0, 0.6, 1.0, 0.3, 14.0),
        NAIL_BAT => melee("nail bat", 1.55, 96.0, PI * 5.0 / 12.0, 0.85, 1.4, 0.45, 24.0),
        SPEAR => melee("wooden spear", 1.15, 125.0, PI / 4.5, 0.72, 1.05, 0.30, 26.0),
        PISTOL => gun("pistol", 1.05, 0.85, 0.23, 12, 1.5, 1, 0.0, 0.0, 1.0, item::AMMO_9),
        SHOTGUN => gun("shotgun", 1.05, 0.38, 0.8, 6, 3.0, 5, 0.30, 0.0, 1.6, item::SHELLS),
        MOSIN => gun("Mosin-Nagant", 4.6, 2.5, 1.35, 5, 2.8, 1, 0.0, 0.11, 2.5, item::AMMO_308),
        GARAND => gun("M1 Garand", 2.4, 1.9, 0.35, 8, 2.2, 1, 0.0, 0.08, 2.3, item::AMMO_308),
        WINCHESTER => gun("Winchester", 3.0, 1.55, 0.85, 7, 3.2, 1, 0.0, 0.055, 2.0, item::AMMO_308),
        // ours: more in a second than the pistol, less with each of the same rounds, and not as far
        SMG => gun("submachine gun", 0.75, 0.6, 0.09, 30, 2.2, 1, 0.0, 0.05, 1.1, item::AMMO_9),
        // the AK and the service rifle are the original's, the others ours (docs/design/arms.md)
        AK => gun("AK-47", 1.4, 1.2, 0.1, 30, 2.5, 1, 0.0, 0.07, 2.0, item::AMMO_762),
        CARBINE => gun("service rifle", 1.3, 1.2, 0.09, 30, 2.2, 1, 0.0, 0.06, 2.0, item::AMMO_556),
        REVOLVER => gun("revolver", 2.2, 1.0, 0.45, 6, 3.0, 1, 0.0, 0.03, 1.7, item::AMMO_44),
        SAWN_OFF => gun("sawn-off shotgun", 1.05, 0.24, 0.22, 2, 2.2, 7, 0.42, 0.0, 1.7, item::SHELLS),
        CROSSBOW => gun("crossbow", 3.4, 0.9, 0.35, 1, 2.6, 1, 0.0, 0.05, 0.06, item::BOLTS),
        MACHETE => melee("machete", 1.35, 84.0, PI * 0.4, 0.58, 1.0, 0.3, 12.0),
        FIRE_AXE => melee("fire axe", 2.3, 98.0, PI * 5.0 / 12.0, 1.05, 1.7, 0.5, 26.0),
        CROWBAR => melee("crowbar", 1.15, 84.0, PI / 3.0, 0.65, 1.05, 0.35, 18.0),
        SLEDGE => melee("sledgehammer", 2.9, 96.0, PI * 0.45, 1.35, 2.2, 0.8, 40.0),
        _ => gun("rifle", 4.2, 2.4, 1.25, 5, 2.5, 1, 0.0, 0.10, 2.5, item::AMMO_308),
    }
}

// The weapon that what is in the hand makes (nothing, or something that is no weapon: the fists).
pub fn of_item(held: Option<ItemId>) -> u8 {
    match held {
        Some(id) => item::def(id).weapon,
        None => FISTS,
    }
}

// How much a reload puts into the magazine, with `loaded` in it and `reserve` rounds in the bag.
pub fn reload_amount(w: u8, loaded: u16, reserve: u32) -> u16 {
    let magazine = def(w).magazine;
    let room = if loaded < magazine { (magazine - loaded) as u32 } else { 0 };
    room.min(reserve) as u16
}

// Ours, not the original's, whose blows all land with the click: seconds from the click until a heavy weapon has come round. The
// cooldown counts from the click, so the rate is the original's.
pub fn wind_up(w: u8) -> f64 {
    if w == BAT || w == HATCHET || w == NAIL_BAT || w == CROWBAR {
        0.1
    } else if w == FIRE_AXE {
        0.18
    } else if w == SLEDGE {
        0.25
    } else {
        0.0
    }
}

// Ours: one that has hold of the player is struck wherever it stands but behind the back, this near and this far round.
const GRAPPLE: f64 = 48.0;
const GRAPPLE_COS: f64 = -0.25;

// Does a blow of weapon `w` reach a zombie (dx, dy) away, the player facing the unit vector (fx, fy)? Walls are the caller's.
pub fn blow_reaches(w: u8, dx: f64, dy: f64, fx: f64, fy: f64) -> bool {
    let d = def(w);
    let dist = (dx * dx + dy * dy).sqrt();
    let least = if dist <= GRAPPLE { GRAPPLE_COS } else { cos(d.arc as f32) as f64 };
    dist <= d.reach && dx * fx + dy * fy >= dist * least
}

// The angle of pellet `k` from the aim (weapons.js pelletAngles).
pub fn pellet_offset(w: u8, k: u8) -> f64 {
    let d = def(w);
    if d.pellets <= 1 {
        return 0.0;
    }
    -d.spread + (2.0 * d.spread * (k as f64)) / ((d.pellets - 1) as f64)
}

pub fn bloom_after_shot(bloom: f64) -> f64 {
    (bloom + BLOOM_STEP).min(BLOOM_MAX)
}

// The same for weapon `w`: the service rifle's grows 0.7 times as fast (as in the original).
pub fn bloom_after(w: u8, bloom: f64) -> f64 {
    if w == CARBINE {
        (bloom + BLOOM_STEP * 0.7).min(BLOOM_MAX)
    } else {
        bloom_after_shot(bloom)
    }
}

// The bloom left `idle` seconds after a shot.
pub fn bloom_recovered(bloom: f64, idle: f64) -> f64 {
    let rate = (BLOOM_MAX - BLOOM_BASE) / BLOOM_RECOVER;
    BLOOM_BASE.max(bloom - rate * (idle - BLOOM_GRACE).max(0.0))
}

// How far off the aim a shot may go: the half angle of a cone round it, radians (the shotgun's fan of pellets is beside this).
pub fn cone(w: u8, aiming: bool, moving: bool, sprinting: bool, bloom: f64) -> f64 {
    let d = def(w);
    if !d.gun {
        return 0.0;
    }
    let walk = if sprinting { SPRINT_SPREAD } else if moving { MOVE_SPREAD } else { 0.0 };
    let shaken = (bloom - BLOOM_BASE).max(0.0) + walk;
    if aiming {
        shaken * AIM_STEADY
    } else {
        shaken + if d.hip_spread > 0.0 { d.hip_spread } else { HIP_SPREAD }
    }
}

// Where a bullet at height `h` above a zombie's feet meets one of this size.
pub fn hit_zone(scale: f64, h: f64) -> u8 {
    let top = FIGURE_HEIGHT * scale;
    if h < 0.0 {
        ZONE_UNDER
    } else if h > top {
        ZONE_OVER
    } else if h >= top - HEAD_BAND * scale {
        ZONE_HEAD
    } else {
        ZONE_BODY
    }
}

pub fn segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx * dx + dy * dy;
    let t = (((px - ax) * dx + (py - ay) * dy) / (if len > 0.0 { len } else { 1.0 })).max(0.0).min(1.0);
    let ex = px - ax - dx * t;
    let ey = py - ay - dy * t;
    (ex * ex + ey * ey).sqrt()
}

// Is a zombie (dx, dy) from the shooter pressed against it and in front of a bullet going along the unit vector (ux, uy)?
pub fn point_blank(dx: f64, dy: f64, ux: f64, uy: f64, radius: f64) -> bool {
    let d = (dx * dx + dy * dy).sqrt();
    d <= PLAYER_RADIUS + radius + POINT_BLANK_REACH && dx * ux + dy * uy >= d * POINT_BLANK_COS - 1.0e-6
}

// Something a bullet can meet.
#[derive(Clone, Copy)]
pub struct Target {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub radius: f64,
    pub scale: f64,
}

// One bullet, or pellet.
#[derive(Clone, Copy)]
pub struct Bullet {
    pub px: f64, // the shooter
    pub py: f64,
    pub x: f64, // where it starts
    pub y: f64,
    pub z: f64,
    pub ux: f64, // its way over the ground, a unit vector
    pub uy: f64,
    pub slope: f64, // height gained for each unit over the ground
}

// The distance over the ground a bullet of weapon `w` flies: whole ticks, as the original steps it.
pub fn flight(w: u8) -> f64 {
    let mut life = def(w).reach / BULLET_SPEED;
    let mut far = 0.0;
    while life > 0.0 {
        life -= BULLET_TICK;
        far += BULLET_SPEED * BULLET_TICK;
    }
    far
}

// Which of the targets bullet `b` of weapon `w` hits first, and where: (index, zone, distance over the ground from its start).
// `stop` is how far over the ground it gets before a wall or the ground; a zombie beyond that is not hit. Walls between the
// shooter and a zombie pressed against it are the caller's to ask about (leave that one out).
pub fn shot_hit(targets: &[Target], b: Bullet, w: u8, stop: f64) -> Option<(usize, u8, f64)> {
    let step = BULLET_SPEED * BULLET_TICK;
    let mut life = def(w).reach / BULLET_SPEED;
    let mut ox = b.x;
    let mut oy = b.y;
    let mut flown = 0.0;
    let mut first = true;
    while life > 0.0 && flown < stop + step {
        let nx = ox + b.ux * step;
        let ny = oy + b.uy * step;
        life -= BULLET_TICK;
        let mut best: Option<(usize, u8, f64)> = None;
        let mut near = 1.0e18;
        if first {
            for i in 0..targets.len() {
                let t = targets[i];
                let dx = t.x - b.px;
                let dy = t.y - b.py;
                let d = (dx * dx + dy * dy).sqrt();
                if point_blank(dx, dy, b.ux, b.uy, t.radius) && d < near {
                    let zone = zone_on_way(t, b, nx, ny);
                    best = Some((i, if zone == ZONE_HEAD { ZONE_HEAD } else { ZONE_BODY }, ((t.x - b.x) * b.ux + (t.y - b.y) * b.uy).max(0.0)));
                    near = d;
                }
            }
        }
        if best.is_none() {
            for i in 0..targets.len() {
                let t = targets[i];
                if segment_distance(t.x, t.y, ox, oy, nx, ny) > t.radius + HIT_SLACK {
                    continue;
                }
                let along = ((t.x - b.x) * b.ux + (t.y - b.y) * b.uy).max(0.0);
                if along - t.radius * 0.6 > stop {
                    continue;
                }
                let dx = t.x - ox;
                let dy = t.y - oy;
                let d = (dx * dx + dy * dy).sqrt();
                let zone = zone_on_way(t, b, nx, ny);
                if d < near && zone != ZONE_OVER && zone != ZONE_UNDER {
                    best = Some((i, zone, along));
                    near = d;
                }
            }
        }
        if best.is_some() {
            return best;
        }
        ox = nx;
        oy = ny;
        flown += step;
        first = false;
    }
    None
}

// The zone at the target's distance, or where the bullet is by now if that is nearer (stepBullet's zoneAt).
fn zone_on_way(t: Target, b: Bullet, nx: f64, ny: f64) -> u8 {
    let ax = t.x - b.x;
    let ay = t.y - b.y;
    let bx = nx - b.x;
    let by = ny - b.y;
    let d = (ax * ax + ay * ay).sqrt().min((bx * bx + by * by).sqrt());
    hit_zone(t.scale, b.z + b.slope * d - t.z)
}
