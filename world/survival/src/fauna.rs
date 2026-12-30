// fauna - pure deterministic rules of the island ecosystem (docs/design/ecosystem.md): species stats,
// daily and weather activity rhythms, posture/rain detection scaling, predation and fear matrix,
// campfire deterrence, local depletion, dressing/cooking timings, and snare odds.
// No world, no drawing, no clock, no hidden random numbers.

pub const DEER: u8 = 0;
pub const FOX: u8 = 1;
pub const RABBIT: u8 = 2;
pub const WOLF: u8 = 3;
pub const BOAR: u8 = 4;
pub const CROW: u8 = 5;
pub const COUNT: usize = 6;

// Posture scaling from survival::senses (SIGHT_LYING / SIGHT).
const LYING_SCALE: f64 = 0.25;
const SNEAK_SCALE: f64 = 0.44;
const SPRINT_SCALE: f64 = 1.65;

#[derive(Clone, Copy)]
pub struct FaunaDef {
    pub name: &'static str,
    pub hp: f64,
    pub walk: f32,
    pub run: f32,
    pub radius: f64,
    pub height: f64,
    pub sight: f64,
    pub damage: f64,
    pub bleed: f64,
    pub attack_range: f64,
    pub attack_cooldown: f64,
    pub meat: u16,
    pub pelt: u16,
    pub carcass_life: f64,
}

pub fn def(kind: u8) -> FaunaDef {
    match kind {
        DEER => FaunaDef {
            name: "deer",
            hp: 65.0,
            walk: 33.0,
            run: 219.0,
            radius: 21.0,
            height: 42.0,
            sight: 430.0,
            damage: 0.0,
            bleed: 0.0,
            attack_range: 0.0,
            attack_cooldown: 0.0,
            meat: 3,
            pelt: 2,
            carcass_life: 420.0,
        },
        FOX => FaunaDef {
            name: "fox",
            hp: 28.0,
            walk: 22.0,
            run: 149.0,
            radius: 12.0,
            height: 18.0,
            sight: 300.0,
            damage: 12.0,
            bleed: 0.0,
            attack_range: 32.0,
            attack_cooldown: 1.0,
            meat: 1,
            pelt: 1,
            carcass_life: 240.0,
        },
        RABBIT => FaunaDef {
            name: "rabbit",
            hp: 10.0,
            walk: 26.0,
            run: 172.0,
            radius: 7.0,
            height: 10.0,
            sight: 260.0,
            damage: 0.0,
            bleed: 0.0,
            attack_range: 0.0,
            attack_cooldown: 0.0,
            meat: 1,
            pelt: 1,
            carcass_life: 240.0,
        },
        WOLF => FaunaDef {
            name: "wolf",
            hp: 55.0,
            walk: 36.0,
            run: 205.0,
            radius: 15.0,
            height: 28.0,
            sight: 540.0,
            damage: 14.0,
            bleed: 0.35,
            attack_range: 48.0,
            attack_cooldown: 1.35,
            meat: 2,
            pelt: 1,
            carcass_life: 420.0,
        },
        BOAR => FaunaDef {
            name: "boar",
            hp: 80.0,
            walk: 28.0,
            run: 168.0,
            radius: 17.0,
            height: 26.0,
            sight: 340.0,
            damage: 18.0,
            bleed: 0.45,
            attack_range: 52.0,
            attack_cooldown: 1.6,
            meat: 3,
            pelt: 1,
            carcass_life: 420.0,
        },
        CROW => FaunaDef {
            name: "crow",
            hp: 6.0,
            walk: 18.0,
            run: 240.0,
            radius: 6.0,
            height: 10.0,
            sight: 480.0,
            damage: 0.0,
            bleed: 0.0,
            attack_range: 0.0,
            attack_cooldown: 0.0,
            meat: 0,
            pelt: 0,
            carcass_life: 240.0,
        },
        _ => def(RABBIT),
    }
}

fn wrap_hour(hour: f64) -> f64 {
    let mut h = hour % 24.0;
    if h < 0.0 {
        h += 24.0;
    }
    h
}

fn clamp01(v: f64) -> f64 {
    if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v }
}

// 0.2..1.0 activity factor by time of day and rain intensity (0..1).
pub fn activity(kind: u8, hour: f64, rain: f64) -> f64 {
    let h = wrap_hour(hour);
    let r = clamp01(rain);
    let dawn = h >= 5.0 && h < 9.0;
    let dusk = h >= 17.0 && h < 21.0;
    let day = h >= 6.0 && h < 19.0;
    let night = h >= 18.0 || h < 6.0;
    let (base, rain_drop) = match kind {
        DEER => (if dawn || dusk { 1.0 } else if day { 0.62 } else { 0.28 }, 0.45),
        FOX => (if dusk || night { 0.96 } else if dawn { 0.68 } else { 0.34 }, 0.22),
        RABBIT => (if dawn || dusk { 0.95 } else if day { 0.72 } else { 0.25 }, 0.55),
        WOLF => (if dusk || night { 1.0 } else if dawn { 0.7 } else { 0.32 }, 0.15),
        BOAR => (if dawn || dusk || night { 0.92 } else { 0.48 }, 0.08),
        CROW => (if h >= 5.0 && h < 20.0 { 0.95 } else { 0.22 }, 0.35),
        _ => (0.6, 0.3),
    };
    let v = base * (1.0 - rain_drop * r);
    if v < 0.2 { 0.2 } else if v > 1.0 { 1.0 } else { v }
}

// Detection range against a player given posture and rain dampening.
// Preserves legacy deer/fox/rabbit values when rain == 0.0.
pub fn flee_range(kind: u8, sneaking: bool, lying: bool, sprinting: bool, on_foot: bool, rain: f64) -> f64 {
    let mut range = match kind {
        DEER => 430.0,
        FOX | RABBIT => 260.0,
        _ => def(kind).sight,
    };
    if lying {
        range *= LYING_SCALE;
    } else if sneaking {
        range *= SNEAK_SCALE;
    } else if sprinting || !on_foot {
        range *= SPRINT_SCALE;
    }
    range * (1.0 - 0.25 * clamp01(rain))
}

pub fn can_hunt(predator: u8, prey: u8) -> bool {
    match predator {
        WOLF => prey == DEER || prey == RABBIT || prey == FOX,
        FOX => prey == RABBIT,
        _ => false,
    }
}

pub fn fears(prey: u8, threat: u8) -> bool {
    can_hunt(threat, prey) || (prey == BOAR && threat == WOLF) || (prey == DEER && threat == WOLF)
}

pub fn campfire_fear_range(kind: u8) -> f64 {
    match kind {
        WOLF => 460.0,
        FOX => 260.0,
        BOAR => 240.0,
        DEER => 280.0,
        _ => 180.0,
    }
}

// Seconds a chunk remains depleted after a kill of this species.
pub fn depletes_for(kind: u8) -> f64 {
    match kind {
        DEER | WOLF | BOAR => 1200.0,
        FOX | RABBIT => 600.0,
        _ => 300.0,
    }
}

pub fn dress_seconds(has_blade: bool) -> f64 {
    if has_blade { 2.0 } else { 4.5 }
}

pub fn cook_seconds() -> f64 {
    3.0
}

pub fn snare_catch_chance(near_warren: bool, hour: f64, rain: f64) -> f64 {
    let base = if near_warren { 0.42 } else { 0.14 };
    let act = activity(RABBIT, hour, rain);
    let c = base * (0.45 + 0.75 * act);
    clamp01(c)
}
