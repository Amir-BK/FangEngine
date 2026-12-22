// weapon - fists, clubs, blades and guns: their numbers and the pure rules of swinging, shooting and loading. Ported from
// ZombieGame's public/weapons.js, attack-rules.js, reload.js and recoil.js. Owner: the fight slice.

use fang::math::cos;

use crate::item::{self, ItemId};

pub const FISTS: u8 = 0;
pub const BAT: u8 = 1;
pub const KNIFE: u8 = 2;
pub const HATCHET: u8 = 3;
pub const PISTOL: u8 = 4;
pub const SHOTGUN: u8 = 5;
pub const RIFLE: u8 = 6;
pub const COUNT: usize = 7;

pub const BULLET_SPEED: f64 = 1100.0; // a gun's range is BULLET_SPEED * its life

#[derive(Clone, Copy)]
pub struct WeaponDef {
    pub name: &'static str,
    pub gun: bool,
    pub damage: f64,   // per blow or pellet
    pub reach: f64,    // melee reach, or the bullet's range
    pub arc: f64,      // melee: half the angle of the blow, radians
    pub cooldown: f64, // between two blows or shots
    pub stamina: f64,  // melee: times needs::SWING_COST
    pub stagger: f64,  // seconds a hit stops the zombie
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
    WeaponDef { name: name, gun: true, damage: damage, reach: BULLET_SPEED * life, arc: 0.0, cooldown: cooldown, stamina: 0.0, stagger: 0.2, push: 8.0, magazine: magazine, reload: reload, pellets: pellets, spread: spread, hip_spread: hip_spread, noise: noise, ammo: ammo }
}

const PI: f64 = 3.141592653589793;

// The numbers of a weapon (anything that is not one of the constants above: the rifle).
pub fn def(w: u8) -> WeaponDef {
    match w {
        FISTS => melee("fists", 0.7, 75.0, PI / 3.0, 0.65, 1.0, 0.35, 20.0),
        BAT => melee("bat", 1.1, 93.75, PI * 5.0 / 12.0, 0.8, 1.3, 0.35, 20.0),
        KNIFE => melee("knife", 1.0, 62.0, PI / 3.0, 0.5, 0.8, 0.2, 8.0),
        HATCHET => melee("hatchet", 0.9, 80.0, PI / 3.0, 0.6, 1.0, 0.3, 14.0),
        PISTOL => gun("pistol", 1.05, 0.85, 0.23, 12, 1.5, 1, 0.0, 0.0, 1.0, item::AMMO_9),
        SHOTGUN => gun("shotgun", 1.05, 0.38, 0.8, 6, 3.0, 5, 0.30, 0.0, 1.6, item::SHELLS),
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

// Does a blow of weapon `w` reach a zombie (dx, dy) away, the player facing the unit vector (fx, fy)? Walls are the caller's.
pub fn blow_reaches(w: u8, dx: f64, dy: f64, fx: f64, fy: f64) -> bool {
    let d = def(w);
    let dist = (dx * dx + dy * dy).sqrt();
    dist <= d.reach && dx * fx + dy * fy >= dist * (cos(d.arc as f32) as f64)
}
